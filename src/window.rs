use super::*;
pub const LIVE: usize = 2;
pub const HOVER: usize = 3;
pub const LEAVE: usize = 4;

fn place(work: RECT, anchor: RECT, w: i32, h: i32, gap: i32) -> (i32, i32) {
    let center = anchor.left + (anchor.right - anchor.left) / 2;
    let x = (center - w / 2).clamp(work.left + gap, (work.right - w - gap).max(work.left + gap));
    let top = if anchor.top - gap - h < work.top && anchor.bottom + h + gap <= work.bottom {
        anchor.bottom + gap
    } else {
        anchor.top - h - gap
    };
    let y = top.clamp(work.top + gap, (work.bottom - h - gap).max(work.top + gap));
    (x, y)
}
fn contains(r: RECT, p: POINT, pad: i32) -> bool {
    (r.left - pad..r.right + pad).contains(&p.x) && (r.top - pad..r.bottom + pad).contains(&p.y)
}
impl App {
    pub fn icon(&mut self, hwnd: HWND, add: bool) {
        let s = &self.state.settings;
        let ok = tray::update(hwnd, add, self.state.devices.get(&s.primary), s.paused);
        if !ok && !tray::update(hwnd, !add, self.state.devices.get(&s.primary), s.paused) {
            unsafe {
                SetTimer(hwnd, ICON_RETRY, 3000, None);
            }
        } else {
            unsafe {
                KillTimer(hwnd, ICON_RETRY);
            }
        }
    }
    pub fn invalidate(&self, hwnd: HWND) {
        unsafe {
            InvalidateRect(hwnd, null(), 0);
        }
    }
    pub fn position(&mut self, hwnd: HWND) {
        self.refresh_view();
        let anchor = tray::anchor(hwnd);
        unsafe {
            let border = draw::frame_color(&self.ui.v);
            if self.ui.border != Some(border) {
                let corners = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                    (&DWMWCP_ROUND as *const i32).cast(),
                    4,
                );
                let frame = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_BORDER_COLOR as u32,
                    (&border as *const u32).cast(),
                    4,
                );
                // Retry transient compositor failures on the next layout pass.
                self.ui.border = (corners >= 0 && frame >= 0).then_some(border);
            }
            let monitor = MonitorFromRect(&anchor, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(monitor, &mut info) == 0 {
                return;
            }
            let work = info.rcWork;
            let mut dpi = 96;
            GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut 96);
            dpi = dpi.clamp(96, 384);
            let margin = (dpi as i32 * 12 + 95) / 96;
            let max_w = (work.right - work.left - margin).max(100);
            let max_h = (work.bottom - work.top - margin).max(100);
            let provisional = layout::measure(&self.ui.v, 1000);
            dpi = dpi
                .min((max_w * 96 / provisional.width) as u32)
                .min((max_h * 96 / 320) as u32)
                .max(48);
            self.ui.dpi = dpi;
            let scale = |v: i32| (v * dpi as i32 + 48) / 96;
            let layout = layout::measure(&self.ui.v, max_h * 96 / dpi as i32);
            self.ui.v.scroll = layout.scroll;
            let (width, height) = (scale(layout.width), scale(layout.height));
            self.ui.layout = layout;
            let (x, y) = place(work, anchor, width, height, scale(6));
            let mut current = RECT::default();
            GetWindowRect(hwnd, &mut current);
            if current.left != x
                || current.top != y
                || current.right - current.left != width
                || current.bottom - current.top != height
            {
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    x,
                    y,
                    width,
                    height,
                    SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                );
            }
            self.invalidate(hwnd);
        }
    }
    pub fn show(&mut self, hwnd: HWND, page: Page) {
        let tip = page == Page::Tip;
        if (page == Page::Panel && self.state.settings.open_logi_options)
            || (page == Page::General && !self.ui.more)
        {
            self.ui.logi_app = logi::find();
        }
        self.ui.v.page = page;
        self.ui.v.logi_notice.clear();
        self.ui.v.focus = None;
        self.ui.v.hot = None;
        self.ui.v.scroll = 0;
        self.ui.drag = None;
        self.ui.pressed = None;
        self.ui.v.replace_text = false;
        if page != Page::General {
            self.ui.more = false
        }
        if page != Page::Confirm {
            self.ui.v.title.clear();
            self.ui.v.edit = None
        }
        if page != Page::Settings {
            self.ui.v.query.clear()
        }
        self.ui.visible = true;
        self.position(hwnd);
        unsafe {
            KillTimer(hwnd, HOVER);
            KillTimer(hwnd, LEAVE);
            let style = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | if tip { WS_EX_NOACTIVATE } else { 0 };
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style as isize);
            ShowWindow(hwnd, if tip { SW_SHOWNOACTIVATE } else { SW_SHOW });
            if !tip {
                SetForegroundWindow(hwnd);
                SetFocus(hwnd);
            }
            if tip {
                SetTimer(hwnd, LEAVE, 180, None);
            }
            if matches!(page, Page::Tip | Page::Panel) {
                SetTimer(hwnd, LIVE, 1000, None);
            } else {
                KillTimer(hwnd, LIVE);
            }
        }
    }
    pub fn hide(&mut self, hwnd: HWND) {
        if self.ui.visible && self.ui.v.page != Page::Tip {
            self.ui.last_hide = tick()
        }
        self.ui.visible = false;
        self.ui.renderer = draw::Renderer::default();
        self.ui.drag = None;
        self.ui.pressed = None;
        unsafe {
            if GetCapture() == hwnd {
                ReleaseCapture();
            }
            for t in [LIVE, HOVER, LEAVE] {
                KillTimer(hwnd, t);
            }
            ShowWindow(hwnd, SW_HIDE);
        }
    }
    pub fn timer(&mut self, hwnd: HWND, t: usize) {
        unsafe {
            match t {
                SAVE => self.flush(hwnd),
                LIVE if self.ui.visible => {
                    let old = self.ui.v.clone();
                    self.refresh_view();
                    if old != self.ui.v {
                        self.position(hwnd)
                    }
                }
                HOVER => {
                    KillTimer(hwnd, HOVER);
                    if !self.ui.visible && contains(tray::anchor(hwnd), cursor(), 1) {
                        self.show(hwnd, Page::Tip)
                    }
                }
                LEAVE => {
                    let mut r = RECT::default();
                    GetWindowRect(hwnd, &mut r);
                    let p = cursor();
                    if self.ui.v.page == Page::Tip
                        && !contains(tray::anchor(hwnd), p, 5)
                        && !contains(r, p, 12)
                    {
                        self.hide(hwnd)
                    }
                }
                ICON_RETRY => self.icon(hwnd, true),
                runtime::RETRY => self.scan(hwnd),
                _ => {}
            }
        }
    }
    pub fn shell(&mut self, hwnd: HWND, code: u32) {
        match code {
            WM_LBUTTONUP | Shell::NIN_SELECT | tray::KEY_SELECT => {
                let now = tick();
                if now - self.last_click < 180 {
                    return;
                }
                self.last_click = now;
                if self.ui.visible && self.ui.v.page != Page::Tip {
                    self.hide(hwnd)
                } else if now - self.ui.last_hide > 250 {
                    self.show(hwnd, Page::Panel)
                }
            }
            WM_CONTEXTMENU | WM_RBUTTONUP => self.show(hwnd, Page::Menu),
            WM_MOUSEMOVE | Shell::NIN_POPUPOPEN if !self.ui.visible => unsafe {
                SetTimer(
                    hwnd,
                    HOVER,
                    if code == WM_MOUSEMOVE { 270 } else { 30 },
                    None,
                );
            },
            Shell::NIN_POPUPCLOSE => unsafe {
                KillTimer(hwnd, HOVER);
            },
            _ => {}
        }
    }
    pub fn pointer(&mut self, hwnd: HWND, msg: u32, l: LPARAM) {
        let x = i32::from(l as i16);
        let y = i32::from((l >> 16) as i16);
        let over = self.ui.hit_at_pixel(x, y);
        let y = self.ui.logical(y);
        match msg {
            WM_LBUTTONDOWN => {
                self.ui.v.keyboard_focus = false;
                self.ui.pressed = over;
                if matches!(over, Some(Action::Drag(_) | Action::Scroll)) {
                    self.ui.drag = over;
                    self.ui.grab = self
                        .ui
                        .layout
                        .thumb()
                        .map(|(top, h)| {
                            if (top..top + h).contains(&y) {
                                y - top
                            } else {
                                h / 2
                            }
                        })
                        .unwrap_or(0);
                    unsafe {
                        SetCapture(hwnd);
                    }
                    if over == Some(Action::Scroll) {
                        self.pointer(hwnd, WM_MOUSEMOVE, l);
                    }
                }
            }
            WM_LBUTTONUP => {
                let pressed = self.ui.pressed.take();
                let drag = self.ui.drag.take();
                if drag.is_some() {
                    unsafe {
                        ReleaseCapture();
                    }
                }
                if let Some(Action::Drag(i)) = drag {
                    if let (Some(Action::Toggle(to) | Action::Drag(to)), Some(d)) = (
                        over,
                        self.state.devices.get_mut(&self.state.settings.primary),
                    ) {
                        catalog::reorder(d, self.ui.v.hover, i, to);
                        self.changed(hwnd);
                    }
                } else if let Some(a) = over.filter(|_| over == pressed) {
                    self.activate(hwnd, a)
                }
            }
            WM_MOUSEMOVE => {
                if self.ui.drag == Some(Action::Scroll) {
                    let r = &self.ui.layout;
                    if let Some((_, h)) = r.thumb() {
                        self.ui.v.scroll = (y - r.top - self.ui.grab) * r.scroll_max
                            / (r.bottom - r.top - h).max(1);
                        self.position(hwnd);
                    }
                    return;
                }
                if self.ui.hot_changed(over) {
                    self.invalidate(hwnd);
                    let mut event = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    unsafe {
                        TrackMouseEvent(&mut event);
                    }
                }
            }
            _ => {}
        }
    }
}
impl Ui {
    fn logical(&self, pixel: i32) -> i32 {
        pixel * 96 / self.dpi.max(1) as i32
    }
    pub fn hit_at_pixel(&self, x: i32, y: i32) -> Option<Action> {
        self.layout.hit(self.logical(x), self.logical(y))
    }

    fn hot_changed(&mut self, value: Option<Action>) -> bool {
        if self.v.hot == value {
            return false;
        }
        self.v.hot = value;
        true
    }
}

#[test]
fn virtual_desktop() {
    let work = RECT {
        left: -1920,
        top: -200,
        right: 0,
        bottom: 830,
    };
    let a = RECT {
        left: -50,
        top: 840,
        right: -30,
        bottom: 860,
    };
    for dpi in [96, 120, 144, 168, 192] {
        let w = 360 * dpi / 96;
        let h = 360 * dpi / 96;
        let (x, y) = place(work, a, w, h, 6);
        assert!(x >= work.left && x + w <= work.right && y >= work.top && y + h <= work.bottom);
    }
    let upper = RECT {
        top: -240,
        bottom: -220,
        ..a
    };
    assert!(place(work, upper, 470, 644, 6).1 >= work.top);
}
