use super::*;
use windows_sys::Win32::UI::Shell::*;

pub const CALLBACK: u32 = WM_APP + 1;
pub const KEY_SELECT: u32 = NIN_SELECT | 1;

fn info(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        ..Default::default()
    }
}
fn caption<const N: usize>(text: &str) -> [u16; N] {
    let mut out = [0; N];
    for (v, c) in out.iter_mut().take(N - 1).zip(text.encode_utf16()) {
        *v = c
    }
    out
}
pub fn anchor(hwnd: HWND) -> RECT {
    let id = NOTIFYICONIDENTIFIER {
        cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
        hWnd: hwnd,
        uID: 1,
        ..Default::default()
    };
    let mut r = RECT::default();
    unsafe {
        if Shell_NotifyIconGetRect(&id, &mut r) < 0 {
            let p = cursor();
            r = RECT {
                left: p.x - 12,
                right: p.x + 12,
                top: p.y - 12,
                bottom: p.y + 12,
            }
        }
    }
    r
}
pub fn remove(hwnd: HWND) {
    unsafe {
        Shell_NotifyIconW(NIM_DELETE, &info(hwnd));
    }
}
pub fn alert(hwnd: HWND, text: &str) {
    let data = NOTIFYICONDATAW {
        uFlags: NIF_INFO,
        szInfoTitle: caption("MousePulse"),
        szInfo: caption(text),
        dwInfoFlags: NIIF_WARNING | NIIF_RESPECT_QUIET_TIME,
        ..info(hwnd)
    };
    unsafe {
        Shell_NotifyIconW(NIM_MODIFY, &data);
    }
}
pub fn update(hwnd: HWND, add: bool, device: Option<&Device>, paused: bool) -> bool {
    let level = device.and_then(|d| d.level);
    let connected = device.is_some_and(|d| d.connected);
    let light = system_light("SystemUsesLightTheme");
    let icon = unsafe {
        let monitor = MonitorFromRect(&anchor(hwnd), MONITOR_DEFAULTTONEAREST);
        let mut dpi = 96;
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut 96);
        make_icon(
            level,
            connected,
            light,
            paused,
            GetSystemMetricsForDpi(SM_CXSMICON, dpi).clamp(16, 64),
        )
    };
    if icon.is_null() {
        return false;
    }
    let mut data = NOTIFYICONDATAW {
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: CALLBACK,
        hIcon: icon,
        szTip: caption("MousePulse"),
        ..info(hwnd)
    };
    unsafe {
        let ok = Shell_NotifyIconW(if add { NIM_ADD } else { NIM_MODIFY }, &data) != 0;
        if add && ok {
            data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            Shell_NotifyIconW(NIM_SETVERSION, &data);
        }
        DestroyIcon(icon);
        ok
    }
}
fn color(level: Option<u8>, light: bool) -> u32 {
    match (level, light) {
        (None, true) => 0x48515c,
        (None, false) => 0xc8ced9,
        (Some(0..=10), true) => 0xb10e2c,
        (Some(0..=10), false) => 0xff625e,
        (Some(11..=30), true) => 0x8d4a02,
        (Some(11..=30), false) => 0xffbd46,
        (_, true) => 0x006948,
        (_, false) => 0x66efb6,
    }
}

// Render a grayscale coverage mask and convert it to premultiplied BGRA.
// The one-pixel contrasting halo keeps the numbers legible over wallpaper.
unsafe fn make_icon(
    level: Option<u8>,
    connected: bool,
    light: bool,
    paused: bool,
    n: i32,
) -> HICON {
    let dc = CreateCompatibleDC(null_mut());
    let mut bits = null_mut();
    let bi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: n,
            biHeight: -n,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if bits.is_null() {
        DeleteDC(dc);
        return null_mut();
    }
    let old = SelectObject(dc, bmp);
    let len = (n * n) as usize;
    std::ptr::write_bytes(bits.cast::<u32>(), 0, len);
    if let Some(v) = level {
        let s = wide(&v.to_string());
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, 0xffffff);
        for h in (n / 2..=n).rev() {
            let font = CreateFontW(
                -h,
                0,
                0,
                0,
                FW_BOLD as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                ANTIALIASED_QUALITY as u32,
                0,
                w!("Segoe UI"),
            );
            let saved = SelectObject(dc, font);
            let mut rect = RECT::default();
            DrawTextW(dc, s.as_ptr(), -1, &mut rect, DT_CALCRECT | DT_SINGLELINE);
            let fits = rect.right <= n || h == n / 2;
            if fits {
                rect = RECT {
                    left: 0,
                    top: -n / 5,
                    right: n,
                    bottom: n,
                };
                DrawTextW(
                    dc,
                    s.as_ptr(),
                    -1,
                    &mut rect,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOCLIP,
                );
            }
            SelectObject(dc, saved);
            DeleteObject(font);
            if fits {
                break;
            }
        }
    }
    GdiFlush();
    let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), len);
    let mut coverage: Vec<u8> = pixels.iter().map(|v| *v as u8).collect();
    let idx = |x: i32, y: i32| (y * n + x) as usize;
    for y in 0..n {
        for x in 0..n {
            let a = &mut coverage[idx(x, y)];
            if level.is_none() {
                let u = (x as f32 + 0.5) / n as f32 - 0.5;
                let v = (y as f32 + 0.5) / n as f32 - 0.5;
                let r = u.hypot((v.abs() - 0.14).max(0.));
                if (r - 0.286).abs() < 0.06 || (u.abs() < 0.056 && (-0.31..0.).contains(&v)) {
                    *a = 255
                }
            } else if y >= n - (n / 10).max(1)
                && x >= 1
                && x < n - 1
                && (!paused || (x - n / 2).abs() > n / 8)
            {
                *a = 255
            }
        }
    }
    let hue = if contrast() {
        let bgr = GetSysColor(COLOR_WINDOWTEXT);
        ((bgr & 255) << 16) | (bgr & 0xff00) | (bgr >> 16)
    } else {
        color(level, light)
    };
    for y in 0..n {
        for x in 0..n {
            let i = idx(x, y);
            let alpha = u32::from(coverage[i]);
            let halo = if alpha == 0
                && [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]
                    .iter()
                    .any(|&(a, b)| {
                        (0..n).contains(&a) && (0..n).contains(&b) && coverage[idx(a, b)] > 128
                    }) {
                110
            } else {
                0
            };
            let channel = |shift: u32| {
                (((hue >> shift) & 255) * alpha / 255 + if light { halo } else { 0 }) << shift
            };
            pixels[i] = if !connected && (x + y - n).abs() <= n / 14 && x > 0 && y > 0 {
                0xfff54c52
            } else {
                ((alpha + halo) << 24) | channel(16) | channel(8) | channel(0)
            };
        }
    }
    SelectObject(dc, old);
    let zeros = vec![0u8; len];
    let mask = CreateBitmap(n, n, 1, 1, zeros.as_ptr().cast());
    let icon = CreateIconIndirect(&ICONINFO {
        fIcon: 1,
        hbmColor: bmp,
        hbmMask: mask,
        ..Default::default()
    });
    DeleteObject(mask);
    DeleteObject(bmp);
    DeleteDC(dc);
    icon
}
#[test]
fn boundaries() {
    for light in [true, false] {
        let c = |v| color(Some(v), light);
        assert_eq!(c(0), c(10));
        assert_ne!(c(10), c(11));
        assert_eq!(c(11), c(30));
        assert_ne!(c(30), c(31));
        assert_eq!(c(31), c(100));
        assert_ne!(c(0), color(None, light));
    }
}
