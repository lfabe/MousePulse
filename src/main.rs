#![windows_subsystem = "windows"]

mod controller;
mod logi;
mod runtime;
mod tray;
mod window;
use controller::Ui;
use mousepulse::{
    catalog, draw,
    layout::{self, Action, Layout, Page, View},
    model::{Device, State},
    storage::Store,
};
use std::{
    cell::RefCell,
    fs::OpenOptions,
    mem::size_of,
    os::windows::fs::OpenOptionsExt,
    ptr::{null, null_mut},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{
            LibraryLoader::GetModuleHandleW, Registry::*, RemoteDesktop::*,
            SystemInformation::GetTickCount64, Threading::*,
        },
        UI::{
            Accessibility::*,
            HiDpi::*,
            Input::{KeyboardAndMouse::*, *},
            Shell,
            WindowsAndMessaging::*,
        },
    },
};

const SAVE: usize = 1;
const ICON_RETRY: usize = 5;
const WM_MOUSELEAVE: u32 = 0x02a3;
const RUN: *const u16 = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}
fn tick() -> u64 {
    unsafe { GetTickCount64() }
}
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}
fn cursor() -> POINT {
    let mut p = POINT::default();
    unsafe {
        GetCursorPos(&mut p);
    }
    p
}
fn contrast() -> bool {
    unsafe {
        let size = size_of::<HIGHCONTRASTW>() as u32;
        let mut hc = HIGHCONTRASTW {
            cbSize: size,
            ..Default::default()
        };
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            size,
            (&mut hc as *mut HIGHCONTRASTW).cast(),
            0,
        ) != 0
            && hc.dwFlags & HCF_HIGHCONTRASTON != 0
    }
}
fn system_light(key: &str) -> bool {
    let mut val = 0u32;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            wide(key).as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut val as *mut u32).cast(),
            &mut 4,
        );
    }
    val != 0
}
fn startup_path() -> Vec<u16> {
    std::env::current_exe()
        .ok()
        .map(|p| wide(&format!("\"{}\"", p.display())))
        .unwrap_or_default()
}
fn startup() -> bool {
    let mut data = [0u16; 4096];
    let mut size = 8192;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            w!("MousePulse"),
            RRF_RT_REG_SZ,
            null_mut(),
            data.as_mut_ptr().cast(),
            &mut size,
        ) == 0
            && data[..size as usize / 2] == startup_path()
    }
}
fn set_startup(enable: bool) -> bool {
    unsafe {
        if !enable {
            return RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("MousePulse")) == 0;
        }
        let value = startup_path();
        !value.is_empty()
            && RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN,
                w!("MousePulse"),
                REG_SZ,
                value.as_ptr().cast(),
                value.len() as u32 * 2,
            ) == 0
    }
}

#[derive(Default)]
struct App {
    state: State,
    store: Option<Store>,
    runtime: runtime::Runtime,
    ui: Ui,
    dirty: bool,
    save_failed: bool,
    taskbar: u32,
    last_click: u64,
}
thread_local! {static APP:RefCell<Option<App>>=const{RefCell::new(None)};}

impl App {
    fn message(&mut self, hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        unsafe {
            match msg {
                m if m == self.taskbar => self.icon(hwnd, true),
                tray::CALLBACK => self.shell(hwnd, l as u32 & 0xffff),
                runtime::RECEIVED => self.receive(hwnd),
                WM_TIMER => self.timer(hwnd, w),
                WM_INPUT => {
                    self.input(hwnd, l);
                    return None;
                }
                WM_INPUT_DEVICE_CHANGE => {
                    if w as u32 == GIDC_REMOVAL {
                        self.detach(hwnd, l as usize)
                    }
                    SetTimer(hwnd, runtime::RETRY, 350, None);
                }
                WM_TIMECHANGE => {
                    self.reset(hwnd);
                    if self.ui.visible {
                        self.position(hwnd)
                    }
                }
                WM_POWERBROADCAST => {
                    match w as u32 {
                        PBT_APMSUSPEND => {
                            self.runtime.sleeping = true;
                            self.reset(hwnd)
                        }
                        PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => {
                            self.runtime.sleeping = false;
                            self.reset(hwnd);
                            self.scan(hwnd)
                        }
                        _ => {}
                    }
                    return Some(1);
                }
                WM_WTSSESSION_CHANGE => match w as u32 {
                    WTS_SESSION_LOCK | WTS_CONSOLE_DISCONNECT | WTS_REMOTE_DISCONNECT => {
                        self.runtime.locked = true;
                        self.reset(hwnd);
                        self.hide(hwnd);
                    }
                    WTS_SESSION_UNLOCK | WTS_CONSOLE_CONNECT | WTS_REMOTE_CONNECT => {
                        self.runtime.locked = false;
                        self.reset(hwnd);
                        self.scan(hwnd)
                    }
                    _ => {}
                },
                WM_QUERYENDSESSION => {
                    self.reset(hwnd);
                    return Some(1);
                }
                WM_ENDSESSION if w != 0 => {
                    self.reset(hwnd);
                    PostQuitMessage(0)
                }
                WM_SETTINGCHANGE | WM_THEMECHANGED | WM_DISPLAYCHANGE | WM_DPICHANGED
                | WM_SYSCOLORCHANGE => {
                    self.icon(hwnd, false);
                    if self.ui.visible {
                        self.position(hwnd)
                    }
                }
                WM_PAINT => {
                    let mut ps = PAINTSTRUCT::default();
                    let dc = BeginPaint(hwnd, &mut ps);
                    if self.ui.visible && !dc.is_null() {
                        // Retry once with fresh resources after a target loss.
                        for _ in 0..2 {
                            if self
                                .ui
                                .renderer
                                .paint(dc, self.ui.dpi, &self.ui.v, &self.ui.layout)
                                .is_ok()
                            {
                                break;
                            }
                        }
                    }
                    EndPaint(hwnd, &ps);
                }
                WM_ACTIVATE
                    if w & 0xffff == 0 && self.ui.visible && self.ui.v.page != Page::Tip =>
                {
                    self.hide(hwnd)
                }
                WM_CLOSE => self.hide(hwnd),
                WM_SETCURSOR if self.ui.v.page == Page::Panel && self.ui.v.open_logi_options => {
                    let mut point = cursor();
                    if ScreenToClient(hwnd, &mut point) != 0
                        && self.ui.hit_at_pixel(point.x, point.y) == Some(Action::OpenLogiOptions)
                    {
                        SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                        return Some(1);
                    }
                    return None;
                }
                WM_MOUSEWHEEL => {
                    self.ui.v.scroll -= i32::from((w >> 16) as i16) * 75 / 120;
                    self.position(hwnd);
                }
                WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSEMOVE => self.pointer(hwnd, msg, l),
                WM_MOUSELEAVE => {
                    self.ui.v.hot = None;
                    self.invalidate(hwnd);
                }
                WM_CAPTURECHANGED => {
                    self.ui.drag = None;
                    self.ui.pressed = None;
                }
                WM_KEYDOWN => self.key(hwnd, w as u16),
                WM_CHAR => {
                    if let Some(c) = char::from_u32(w as u32) {
                        self.character(hwnd, c)
                    }
                }
                WM_DESTROY => PostQuitMessage(0),
                _ => return None,
            }
        }
        Some(0)
    }
}

// Some USER32 calls synchronously send nested window messages. Never alias App
// across them or keep a borrowed state while dispatching the default handler.
unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_NCCALCSIZE => return 0,
        WM_NCHITTEST => return HTCLIENT as isize,
        WM_ERASEBKGND => return 1,
        _ => {}
    }
    let reply = APP.with(|slot| {
        slot.try_borrow_mut()
            .ok()?
            .as_mut()?
            .message(hwnd, msg, w, l)
    });
    reply.unwrap_or_else(|| DefWindowProcW(hwnd, msg, w, l))
}

unsafe fn run() -> Result<(), Box<dyn std::error::Error>> {
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let demo = std::env::args_os().any(|v| v == "--demo");
    let name = if demo {
        w!("Local\\MousePulse.Demo.0.1")
    } else {
        w!("Local\\MousePulse.0.1")
    };
    let mutex = CreateMutexW(null(), 0, name);
    if mutex.is_null() {
        return Err(std::io::Error::last_os_error().into());
    }
    if GetLastError() == ERROR_ALREADY_EXISTS {
        CloseHandle(mutex);
        return Ok(());
    }
    let mut app = App {
        taskbar: RegisterWindowMessageW(w!("TaskbarCreated")),
        ..Default::default()
    };
    let _lock;
    if demo {
        app.state = State::demo(now());
    } else {
        let base =
            std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA")?)
                .join("MousePulse");
        std::fs::create_dir_all(&base)?;
        _lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(base.join("instance.lock"))?;
        let store = Store::open(&base.join("history.sqlite3"))?;
        app.state = store.load()?;
        app.state.settings.autostart = startup();
        app.store = Some(store);
    }
    let class = WNDCLASSW {
        lpfnWndProc: Some(procedure),
        hInstance: GetModuleHandleW(null()),
        lpszClassName: if demo {
            w!("MousePulseDemo")
        } else {
            w!("MousePulse")
        },
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        ..Default::default()
    };
    if RegisterClassW(&class) == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    let hwnd = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
        class.lpszClassName,
        w!("MousePulse"),
        WS_POPUP | WS_THICKFRAME,
        0,
        0,
        1,
        1,
        null_mut(),
        null_mut(),
        class.hInstance,
        null(),
    );
    if hwnd.is_null() {
        return Err(std::io::Error::last_os_error().into());
    }
    if !demo {
        let raw = RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: 2,
            dwFlags: RIDEV_INPUTSINK | RIDEV_DEVNOTIFY,
            hwndTarget: hwnd,
        };
        if RegisterRawInputDevices(&raw, 1, size_of::<RAWINPUTDEVICE>() as u32) == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION);
        SetTimer(hwnd, SAVE, 60000, None);
        app.scan(hwnd);
    }
    app.icon(hwnd, true);
    APP.with(|slot| slot.replace(Some(app)));
    if demo {
        APP.with(|slot| slot.borrow_mut().as_mut().unwrap().show(hwnd, Page::Panel));
    }
    let mut msg = MSG::default();
    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    if let Some(mut app) = APP.with(|slot| slot.take()) {
        app.reset(hwnd)
    }
    if !demo {
        WTSUnRegisterSessionNotification(hwnd);
    }
    tray::remove(hwnd);
    DestroyWindow(hwnd);
    CloseHandle(mutex);
    Ok(())
}
fn main() {
    unsafe {
        if let Err(e) = run() {
            MessageBoxW(
                null_mut(),
                wide(&e.to_string()).as_ptr(),
                w!("MousePulse"),
                MB_OK | MB_ICONERROR,
            );
        }
    }
}
