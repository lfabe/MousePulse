use super::*;
use chrono::NaiveDate;
use layout::Control;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Prompt {
    #[default]
    Idle,
    Dpi,
    Warnings,
    Replace,
    Clear,
}

#[derive(Default)]
pub struct Ui {
    pub renderer: draw::Renderer,
    pub logi_app: Option<std::path::PathBuf>,
    pub border: Option<u32>,
    pub v: View,
    pub layout: Layout,
    pub dpi: u32,
    pub visible: bool,
    pub prompt: Prompt,
    pub more: bool,
    pub drag: Option<Action>,
    pub grab: i32,
    pub pressed: Option<Action>,
    pub last_hide: u64,
    pub menu_ids: Vec<String>,
}
fn label(ru: bool, r: &str, e: &str) -> String {
    if ru { r } else { e }.to_string()
}
pub fn light(theme: &str, system: bool) -> bool {
    match theme {
        "dark" => false,
        "light" => true,
        _ => system,
    }
}
fn warnings(value: &str) -> Option<Vec<u8>> {
    if value.trim().is_empty() {
        return Some(vec![]);
    }
    let mut levels = value
        .split([',', ';', ' '])
        .filter(|s| !s.is_empty())
        .map(str::parse::<u8>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    if levels.is_empty() || levels.iter().any(|&x| x > 100) {
        return None;
    }
    levels.sort_unstable_by(|a, b| b.cmp(a));
    levels.dedup();
    Some(levels)
}
impl App {
    fn general(&mut self) {
        let s = &self.state.settings;
        let d = self.state.devices.get(&s.primary);
        let v = &mut self.ui.v;
        let t = |r: &str, e: &str| label(v.ru, r, e);
        let alerts = if s.warnings.is_empty() {
            t("Выкл.", "Off")
        } else {
            s.warnings
                .iter()
                .map(|n| format!("{n}%"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let manual = d
            .and_then(|x| x.manual_dpi)
            .map(|x| x.to_string())
            .unwrap_or(t("Авто", "Auto"));
        v.options = vec![
            (
                t("Основная мышь", "Primary mouse"),
                Control::Text(v.model.clone()),
            ),
            (
                t("Автозапуск", "Start with Windows"),
                if self.store.is_none() {
                    Control::Text("Demo".into())
                } else {
                    Control::Switch(s.autostart)
                },
            ),
            (
                t("Язык", "Language"),
                Control::Text(t("Русский", "English")),
            ),
            (
                t("Порог простоя", "Idle threshold"),
                Control::Text(format!("{} {}", s.idle_secs, t("с", "s"))),
            ),
            (t("Пауза", "Pause"), Control::Switch(s.paused)),
            (
                t("Ручная калибровка DPI", "Manual DPI"),
                Control::Text(manual),
            ),
            (
                t("Предупреждения", "Low battery alerts"),
                Control::Text(alerts),
            ),
        ];
        if self.ui.logi_app.is_some() {
            v.options.push((
                t(
                    "Открывать Logi Options+ по клику на фото",
                    "Open Logi Options+ on image click",
                ),
                Control::Switch(s.open_logi_options),
            ));
        }
        if let Some(d) = d.filter(|d| d.battery_supported && !d.shared) {
            let title = if d.rechargeable {
                t("Зарядил аккумулятор", "Charged battery")
            } else {
                t("Заменил батарейку", "Replaced battery")
            };
            v.options.push((title, Control::Navigate));
        }
        v.options
            .push((t("Очистить историю", "Clear history"), Control::Delete));
    }
    fn menu(&mut self) {
        let v = &mut self.ui.v;
        let t = |r: &str, e: &str| label(v.ru, r, e);
        self.ui.menu_ids.clear();
        v.options.clear();
        for (id, d) in &self.state.devices {
            let mut name = d.name.clone();
            if d.shared {
                name += &t(" · общая статистика", " · shared stats")
            }
            if !d.connected {
                name += &t(" · нет связи", " · offline")
            }
            self.ui.menu_ids.push(id.clone());
            v.options
                .push((name, Control::Mouse(id == &self.state.settings.primary)));
        }
        let pause = if self.state.settings.paused {
            t("Продолжить", "Resume")
        } else {
            t("Пауза", "Pause")
        };
        v.options.extend([
            (t("Настройки", "Settings"), Control::Settings),
            (pause, Control::Pause(self.state.settings.paused)),
            (t("Выход", "Quit"), Control::Quit),
        ]);
    }
    pub fn refresh_view(&mut self) {
        let s = &self.state.settings;
        let v = &mut self.ui.v;
        let ru = s.lang != "en";
        v.ru = ru;
        v.light = light(&s.theme, system_light("AppsUseLightTheme"));
        v.high_contrast = contrast();
        v.theme = match s.theme.as_str() {
            "dark" => 0,
            "light" => 1,
            _ => 2,
        };
        let now = now();
        let fallback = Device::default();
        let d = self.state.devices.get(&s.primary).unwrap_or(&fallback);
        v.model = if d.name.is_empty() {
            label(ru, "Мышь не найдена", "No mouse")
        } else {
            d.name.clone()
        };
        v.m650 = d.name.contains("M650 L");
        v.open_logi_options = v.page == Page::Panel
            && self.ui.logi_app.is_some()
            && s.open_logi_options
            && !d.name.is_empty();
        v.connected = d.connected;
        v.connection = catalog::connection(d, ru, now);
        if s.paused {
            v.connection += &label(ru, " · Пауза", " · Paused")
        }
        v.level = d.level;
        v.charge = catalog::level(d, ru);
        match v.page {
            Page::Panel => v.rows = catalog::panel(d, ru, now),
            Page::Tip => {
                v.lines = catalog::tooltip(d, ru, now);
                if d.connected && (s.paused || d.shared) {
                    v.lines.insert(
                        0,
                        if d.shared {
                            v.connection.clone()
                        } else {
                            label(ru, "Пауза", "Paused")
                        },
                    )
                }
            }
            Page::Settings => {
                v.items = catalog::list(d, v.hover, ru, &v.query);
                v.selected = catalog::selected_count(d, v.hover);
            }
            Page::General if self.ui.more => {
                v.title = label(ru, "При наведении", "On hover");
                v.lines = catalog::tooltip(d, ru, now);
                v.options = v
                    .lines
                    .iter()
                    .map(|s| (s.clone(), Control::Text(String::new())))
                    .collect();
            }
            Page::General => self.general(),
            Page::Menu => self.menu(),
            Page::Confirm => {}
        }
    }
    fn ask(&mut self, hwnd: HWND, p: Prompt) {
        let v = &mut self.ui.v;
        let t = |r: &str, e: &str| label(v.ru, r, e);
        let s = &self.state.settings;
        let d = self.state.devices.get(&s.primary);
        let (title, desc, edit) = match p {
            Prompt::Clear => (
                t("Очистить историю?", "Clear history?"),
                t(
                    "Все мыши и периоды. Это действие необратимо.",
                    "All devices and periods. This cannot be undone.",
                ),
                None,
            ),
            Prompt::Replace => (
                if d.is_some_and(|d| d.rechargeable) {
                    t("Подтвердить зарядку", "Confirm charge")
                } else {
                    t("Подтвердить замену", "Confirm replacement")
                },
                t(
                    "Дата ГГГГ-ММ-ДД или пусто, если неизвестна.",
                    "Date YYYY-MM-DD or leave empty if unknown.",
                ),
                Some(chrono::Local::now().date_naive().to_string()),
            ),
            Prompt::Dpi => (
                "DPI".into(),
                t(
                    "Укажите DPI (1–100000) или очистите для авто.",
                    "Enter DPI (1–100000) or clear for automatic.",
                ),
                Some(
                    d.and_then(|d| d.manual_dpi)
                        .map(|n| n.to_string())
                        .unwrap_or_default(),
                ),
            ),
            Prompt::Idle => (
                t("Порог простоя", "Idle threshold"),
                t(
                    "Интервал от 1 до 3600 секунд.",
                    "Enter a value from 1 to 3600 seconds.",
                ),
                Some(s.idle_secs.to_string()),
            ),
            Prompt::Warnings => (
                t("Предупреждения", "Low battery alerts"),
                t(
                    "Проценты через запятую. Пусто — отключить.",
                    "Comma-separated levels. Leave empty to disable.",
                ),
                Some(
                    s.warnings
                        .iter()
                        .map(u8::to_string)
                        .collect::<Vec<_>>()
                        .join(", "),
                ),
            ),
        };
        self.ui.prompt = p;
        v.lines = vec![desc];
        if p == Prompt::Replace {
            v.lines.push(t(
                "Для прошлой даты учтём записанные события.",
                "Past dates include recorded activity only.",
            ))
        }
        v.title = title;
        v.edit = edit;
        self.show(hwnd, Page::Confirm);
        self.ui.v.replace_text = true;
        self.ui.v.focus = Some(if self.ui.v.edit.is_some() {
            Action::Edit
        } else {
            Action::Cancel
        });
    }
    fn confirm(&mut self) -> bool {
        let text = self.ui.v.edit.as_deref().unwrap_or("").trim();
        let s = &mut self.state.settings;
        match self.ui.prompt {
            Prompt::Idle => {
                let Some(n) = text.parse().ok().filter(|v| (1..=3600).contains(v)) else {
                    return false;
                };
                s.idle_secs = n;
                self.state.reset_series();
            }
            Prompt::Dpi => {
                let Some(d) = self.state.devices.get_mut(&s.primary) else {
                    return false;
                };
                d.manual_dpi = if text.is_empty() {
                    None
                } else {
                    let Some(n) = text.parse().ok().filter(|v| (1..=100000).contains(v)) else {
                        return false;
                    };
                    Some(n)
                };
            }
            Prompt::Warnings => {
                let Some(levels) = warnings(text) else {
                    return false;
                };
                s.warnings = levels;
            }
            Prompt::Clear => {
                self.state.clear(now());
                self.runtime.pending.clear();
                self.invalidate_polls();
            }
            Prompt::Replace => {
                let date = if text.is_empty() {
                    None
                } else {
                    let Ok(day) = NaiveDate::parse_from_str(text, "%Y-%m-%d") else {
                        return false;
                    };
                    if day < NaiveDate::from_ymd_opt(1900, 1, 1).unwrap() {
                        return false;
                    }
                    Some(day)
                };
                if !self
                    .state
                    .devices
                    .get_mut(&s.primary)
                    .is_some_and(|d| d.replace(date, now()))
                {
                    return false;
                }
                self.invalidate_polls();
            }
        }
        true
    }
    fn option(&mut self, hwnd: HWND, i: usize) {
        if self.ui.v.page == Page::Menu {
            let n = self.ui.menu_ids.len();
            if i < n {
                self.state.settings.primary = self.ui.menu_ids[i].clone();
                self.show(hwnd, Page::Panel)
            } else {
                match i - n {
                    0 => self.show(hwnd, Page::Settings),
                    1 => {
                        self.state.pause(!self.state.settings.paused);
                        self.invalidate_polls();
                        self.hide(hwnd)
                    }
                    _ => unsafe { PostQuitMessage(0) },
                }
            }
            return;
        }
        if self.ui.more {
            return;
        }
        let s = &mut self.state.settings;
        match i {
            0 => self.show(hwnd, Page::Menu),
            1 if self.store.is_some() => {
                if set_startup(!s.autostart) {
                    s.autostart = !s.autostart
                } else {
                    tray::alert(
                        hwnd,
                        &label(
                            self.ui.v.ru,
                            "Не удалось изменить автозапуск",
                            "Unable to change startup",
                        ),
                    )
                }
            }
            1 => {}
            2 => s.lang = label(!self.ui.v.ru, "ru", "en"),
            3 => self.ask(hwnd, Prompt::Idle),
            4 => {
                self.state.pause(!self.state.settings.paused);
                self.invalidate_polls();
            }
            5 => self.ask(hwnd, Prompt::Dpi),
            6 => self.ask(hwnd, Prompt::Warnings),
            _ => match self.ui.v.options.get(i).map(|row| &row.1) {
                Some(Control::Switch(_)) if i == 7 && self.ui.logi_app.is_some() => {
                    s.open_logi_options = !s.open_logi_options
                }
                Some(Control::Navigate) => self.ask(hwnd, Prompt::Replace),
                Some(Control::Delete) => self.ask(hwnd, Prompt::Clear),
                _ => {}
            },
        }
    }
    pub fn activate(&mut self, hwnd: HWND, action: Action) {
        use Action::*;
        self.ui.v.focus = Some(action);
        let v = &mut self.ui.v;
        let s = &mut self.state.settings;
        let d = self.state.devices.get_mut(&s.primary);
        match action {
            OpenLogiOptions => {
                let Some(exe) = self.ui.logi_app.as_deref() else {
                    return;
                };
                if v.page == Page::Panel && v.open_logi_options && s.open_logi_options {
                    let ru = v.ru;
                    let demo = self.store.is_none();
                    v.logi_notice = match logi::launch(exe, demo) {
                        Ok(()) if demo => label(
                            ru,
                            "Запуск Logi Options+ отключён в демо",
                            "Logi Options+ is disabled in demo mode",
                        ),
                        Ok(()) => {
                            self.hide(hwnd);
                            return;
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                            self.ui.logi_app = None;
                            v.hot = None;
                            v.focus = None;
                            String::new()
                        }
                        Err(_) => label(
                            ru,
                            "Не удалось открыть Logi Options+",
                            "Could not open Logi Options+",
                        ),
                    };
                    self.position(hwnd);
                }
                return;
            }
            Settings => self.show(hwnd, Page::Settings),
            Panel | Done => self.show(hwnd, Page::Panel),
            Close => self.hide(hwnd),
            General | Cancel => self.show(hwnd, Page::General),
            More => {
                self.ui.more = true;
                self.show(hwnd, Page::General)
            }
            Reset => {
                if let Some(d) = d {
                    if v.hover {
                        d.hover = catalog::defaults()
                    } else {
                        d.panel = catalog::defaults()
                    }
                    v.scroll = 0;
                    v.query.clear();
                }
            }
            Theme(n) => s.theme = ["dark", "light", "auto"][n].to_owned(),
            Tab(hover) => {
                v.hover = hover;
                v.query.clear();
                v.scroll = 0;
            }
            Toggle(i) => {
                if let Some(d) = d {
                    catalog::toggle(d, v.hover, i)
                }
            }
            Option(i) => self.option(hwnd, i),
            Accept => {
                if self.confirm() {
                    self.show(hwnd, Page::General)
                } else {
                    let v = &mut self.ui.v;
                    v.lines.truncate(if self.ui.prompt == Prompt::Replace {
                        2
                    } else {
                        1
                    });
                    v.lines.push(label(
                        v.ru,
                        "Проверьте значение или дату периода.",
                        "Check the value or period date.",
                    ));
                    v.focus = Some(Edit);
                    v.replace_text = true;
                }
            }
            Search | Edit | Drag(_) | Scroll => {
                self.invalidate(hwnd);
                return;
            }
        }
        self.changed(hwnd);
        if matches!(action, Toggle(_)) {
            self.reveal(hwnd, action);
        }
    }
    pub fn changed(&mut self, hwnd: HWND) {
        self.dirty = true;
        self.flush(hwnd);
        self.icon(hwnd, false);
        if self.ui.visible {
            self.position(hwnd)
        }
    }
    pub fn character(&mut self, hwnd: HWND, c: char) {
        let v = &mut self.ui.v;
        let text = match v.focus {
            Some(Action::Search) if v.page == Page::Settings => {
                v.scroll = 0;
                &mut v.query
            }
            Some(Action::Edit) if v.page == Page::Confirm => {
                if let Some(t) = &mut v.edit {
                    t
                } else {
                    return;
                }
            }
            _ => return,
        };
        if c == '\u{1}' {
            v.replace_text = true;
            self.invalidate(hwnd);
            return;
        }
        if c != '\u{8}' && c.is_control() {
            return;
        }
        if v.replace_text {
            text.clear();
            v.replace_text = false
        }
        if c == '\u{8}' {
            text.pop();
        } else if text.chars().count() < 48 {
            text.push(c)
        }
        self.position(hwnd)
    }
    pub fn key(&mut self, hwnd: HWND, key: u16) {
        self.ui.v.keyboard_focus = true;
        let ctrl = unsafe { GetKeyState(VK_CONTROL as i32) < 0 };
        let shift = unsafe { GetKeyState(VK_SHIFT as i32) < 0 };
        let v = &mut self.ui.v;
        match key {
            VK_ESCAPE => match v.page {
                Page::Confirm => self.show(hwnd, Page::General),
                Page::Settings if !v.query.is_empty() => {
                    v.query.clear();
                    self.position(hwnd)
                }
                _ => self.hide(hwnd),
            },
            VK_RETURN | VK_SPACE => {
                if key == VK_SPACE && matches!(v.focus, Some(Action::Search | Action::Edit)) {
                    return;
                }
                if v.focus == Some(Action::Edit) {
                    self.activate(hwnd, Action::Accept)
                } else if let Some(action) = v.focus {
                    self.activate(hwnd, action)
                }
            }
            VK_F if ctrl && v.page == Page::Settings => {
                v.focus = Some(Action::Search);
                self.invalidate(hwnd)
            }
            VK_NEXT | VK_PRIOR | VK_END | VK_HOME => {
                let visible = self.ui.layout.bottom - self.ui.layout.top;
                v.scroll = match key {
                    VK_END => self.ui.layout.scroll_max,
                    VK_HOME => 0,
                    VK_NEXT => v.scroll + visible,
                    _ => v.scroll - visible,
                };
                self.position(hwnd)
            }
            VK_DOWN | VK_UP if ctrl => {
                if let (Some(Action::Toggle(i)), Some(d)) = (
                    v.focus,
                    self.state.devices.get_mut(&self.state.settings.primary),
                ) {
                    catalog::shift(d, v.hover, i, if key == VK_DOWN { 1 } else { -1 });
                    self.changed(hwnd);
                    self.reveal(hwnd, Action::Toggle(i))
                }
            }
            VK_UP | VK_DOWN if v.page == Page::Panel => {
                v.scroll += if key == VK_DOWN { 30 } else { -30 };
                self.position(hwnd)
            }
            VK_UP | VK_DOWN | VK_TAB | VK_LEFT | VK_RIGHT => {
                let choices: Vec<_> = self
                    .ui
                    .layout
                    .hits
                    .iter()
                    .map(|h| h.action)
                    .filter(|a| !matches!(a, Action::Scroll | Action::Drag(_)))
                    .collect();
                if choices.is_empty() {
                    return;
                }
                let back = matches!(key, VK_UP | VK_LEFT) || (shift && key == VK_TAB);
                let n = choices.len();
                let next = match choices.iter().position(|a| Some(*a) == v.focus) {
                    Some(i) if back => (i + n - 1) % n,
                    Some(i) => (i + 1) % n,
                    None if back => n - 1,
                    None => 0,
                };
                v.focus = Some(choices[next]);
                self.reveal(hwnd, choices[next])
            }
            _ => {}
        }
    }
    fn reveal(&mut self, hwnd: HWND, a: Action) {
        self.ui.v.scroll = self.ui.layout.reveal(a);
        self.position(hwnd)
    }
}
#[test]
fn logi_visibility_respects_availability_and_saved_preference() {
    let mut app = App {
        state: State::demo(1_790_000_000_000),
        ..Default::default()
    };
    for (available, enabled) in [
        (false, true),
        (true, true),
        (true, false),
        (false, false),
        (true, false),
    ] {
        app.ui.logi_app = available.then(|| "logioptionsplus.exe".into());
        app.state.settings.open_logi_options = enabled;
        app.ui.v.page = Page::Panel;
        app.refresh_view();
        let panel = layout::measure(&app.ui.v, 640);
        let expected = (available && enabled).then_some(Action::OpenLogiOptions);
        assert_eq!(panel.hit(75, 120), expected);
        assert_eq!(
            panel
                .hits
                .iter()
                .any(|h| h.action == Action::OpenLogiOptions),
            expected.is_some()
        );
        app.ui.v.page = Page::General;
        app.refresh_view();
        let rows = &app.ui.v.options;
        if available {
            assert_eq!(rows[7].1, Control::Switch(enabled));
        } else {
            assert!(!rows
                .iter()
                .any(|(label, _)| label.contains("Logi Options+")));
        }
        let next = 7 + usize::from(available);
        assert_eq!(rows[next].1, Control::Navigate);
        assert_eq!(rows[next + 1].1, Control::Delete);
        assert_eq!(app.state.settings.open_logi_options, enabled);
    }
}

#[test]
fn no_options_or_battery_keeps_clear_history_in_the_last_row() {
    let mut app = App::default();
    app.general();
    assert_eq!(app.ui.v.options.len(), 8);
    assert_eq!(app.ui.v.options[7].1, Control::Delete);
}

#[test]
fn theme_policy() {
    for system in [true, false] {
        assert_eq!(light("auto", system), system);
        assert!(light("light", system));
        assert!(!light("dark", system));
    }
}
#[test]
fn validate_thresholds() {
    assert_eq!(warnings("20, 10, 20"), Some(vec![20, 10]));
    assert_eq!(warnings(""), Some(vec![]));
    assert_eq!(warnings("110"), None);
}
