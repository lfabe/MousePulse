use super::canvas::*;
use crate::layout::{Action, Control, Item, Layout, Page, View};

impl Canvas {
    fn header(&self, title: &str) {
        let p = self.p;
        self.line(26., 28., 40., 28., 1.8, p.fg);
        self.strip(&[(33., 21.), (26., 28.), (33., 35.)], 1.8, p.fg);
        self.logo(76., 28.);
        self.text(title, 102, 28, 305, 22, BOLD, p.fg, LEFT);
        self.line(432., 21., 446., 35., 1.8, p.fg);
        self.line(432., 35., 446., 21., 1.8, p.fg);
        self.line(16., 55., 454., 55., 0.75, p.rule);
    }

    pub(super) fn settings(&self, v: &View, l: &Layout) {
        let p = self.p;
        self.header(v.label("Настройки MousePulse", "MousePulse settings"));
        self.text(v.label("Тема", "Theme"), 20, 90, 98, 18, SEMI, p.fg, LEFT);
        let rail = [123., 71., 330., 38.];
        self.fill(rail, 10., p.field);
        self.outline(rail, 10., 1., p.rule);
        let themes = if v.ru {
            ["Тёмная", "Светлая", "Авто"]
        } else {
            ["Dark", "Light", "Auto"]
        };
        for (i, theme) in themes.iter().enumerate() {
            let (x, w) = [(123, 111), (234, 114), (348, 105)][i];
            let selected = i == v.theme;
            if selected {
                self.fill([(x + 3) as f32, 74., (w - 6) as f32, 32.], 7., p.accent);
            } else if v.hot == Some(Action::Theme(i)) {
                self.fill([(x + 3) as f32, 74., (w - 6) as f32, 32.], 7., p.active);
            } else if i > 0 && i - 1 != v.theme {
                self.line(x as f32, 78., x as f32, 102., 0.8, p.rule);
            }
            let fg = if selected { p.ink } else { p.fg };
            let bg = if selected {
                p.accent
            } else if v.hot == Some(Action::Theme(i)) {
                p.active
            } else {
                p.field
            };
            let offset = if i == 1 { 28 } else { 32 };
            self.theme_icon(i, (x + offset - 6) as f32, 90., fg, bg);
            self.text(
                theme,
                x + offset + 13,
                90,
                w - offset - 18,
                15,
                if selected { SEMI } else { 510 },
                fg,
                LEFT,
            );
        }
        let dy = l.top - 254;
        let count = if v.ru {
            format!("Выбрано {}", v.selected)
        } else {
            format!("{} selected", v.selected)
        };
        if dy == 0 {
            self.line(18., 122., 452., 122., 0.8, p.rule);
            self.text(
                v.label("Метрики", "Metrics"),
                20,
                144,
                233,
                21,
                BOLD,
                p.fg,
                LEFT,
            );
            self.text(&count, 257, 145, 193, 15, NORMAL, p.sub, RIGHT);
        } else {
            self.text(&count, 228, l.height - 35, 106, 13, NORMAL, p.sub, CENTER);
        }
        self.line(22., (197 + dy) as f32, 450., (197 + dy) as f32, 0.8, p.rule);
        for (hover, x, w, label) in [
            (false, 23, 121, v.label("По щелчку", "On click")),
            (true, 151, 158, v.label("При наведении", "On hover")),
        ] {
            let active = v.hover == hover;
            self.text(
                label,
                x,
                177 + dy,
                w,
                17,
                if active { BOLD } else { SEMI },
                if active { p.fg } else { p.sub },
                CENTER,
            );
            if active {
                self.fill([x as f32, (195 + dy) as f32, w as f32, 3.], 1.5, p.accent);
            }
        }
        let mid = (177 + dy) as f32;
        for (y, offset) in [(mid - 4., 5.), (mid + 4., 11.)] {
            self.line(364., y, 380., y, 1.5, p.sub);
            self.dot(364. + offset, y, 3., p.sub);
            self.dot(364. + offset, y, 1.4, p.bg);
        }
        self.text(
            v.label("Общие", "General"),
            386,
            177 + dy,
            61,
            15,
            SEMI,
            p.sub,
            CENTER,
        );
        let y = (226 + dy) as f32;
        let search = v.focus == Some(Action::Search);
        let field = [19., y - 15., 432., 31.];
        self.fill(field, 8., p.field);
        self.outline(
            field,
            8.,
            if search { 1.6 } else { 1. },
            if search { p.accent } else { p.border },
        );
        self.arc((41., y - 0.7), 6., 0., 360., 1.7, p.sub);
        self.line(45., y + 3., 50., y + 8., 1.7, p.sub);
        if search {
            self.edit_text(&v.query, [62, 226 + dy, 376], 15, v.replace_text);
        } else if v.query.is_empty() {
            self.text(
                v.label("Найти метрику", "Find a metric"),
                62,
                226 + dy,
                376,
                15,
                NORMAL,
                p.sub,
                LEFT,
            );
        } else {
            self.text(&v.query, 62, 226 + dy, 376, 15, NORMAL, p.fg, LEFT);
        }

        self.clip(l);
        let mut top = l.top - l.scroll;
        if v.items.is_empty() {
            self.text(
                v.label("Ничего не найдено", "No results"),
                22,
                l.top + 20,
                420,
                15,
                NORMAL,
                p.sub,
                LEFT,
            );
        }
        for (i, item) in v.items.iter().enumerate() {
            let height = item.height(i);
            if top < l.bottom && top + height > l.top {
                match item {
                    Item::Group(s) => {
                        if i != 0 {
                            self.line(20., (top + 6) as f32, 449., (top + 6) as f32, 0.7, p.rule)
                        }
                        self.text(s, 21, top + height - 12, 425, 14, BOLD, p.sub, LEFT);
                    }
                    Item::Metric {
                        index,
                        name,
                        checked,
                        disabled,
                    } => {
                        let y = top + 15;
                        let color = if disabled.is_some() { p.sub } else { p.fg };
                        let b = [25., (y - 10) as f32, 20., 20.];
                        if *checked {
                            self.fill(b, 5., p.accent);
                            self.strip(
                                &[
                                    (30., y as f32),
                                    (33., (y + 3) as f32),
                                    (40., (y - 4) as f32),
                                ],
                                2.4,
                                p.ink,
                            );
                            let ink = if v.hot == Some(Action::Drag(*index)) {
                                p.accent
                            } else {
                                p.sub
                            };
                            for dx in [428., 435.] {
                                for dy in [-6., 0., 6.] {
                                    self.dot(dx, y as f32 + dy, 1.5, ink);
                                }
                            }
                        } else {
                            self.outline(
                                [26., (y - 9) as f32, 18., 18.],
                                4.3,
                                1.8,
                                if disabled.is_some() { p.rule } else { p.sub },
                            );
                        }
                        self.text(
                            name,
                            62,
                            y,
                            if *checked { 347 } else { 380 },
                            16,
                            NORMAL,
                            color,
                            LEFT,
                        );
                        if let Some(reason) = disabled {
                            self.text(reason, 62, y + 18, 355, 12, NORMAL, p.sub, LEFT);
                        }
                    }
                }
            }
            top += height;
        }
        self.unclip();
        let y = l.height - 35;
        self.line(
            19.,
            (if dy == 0 { l.bottom + 18 } else { l.bottom + 6 }) as f32,
            451.,
            (if dy == 0 { l.bottom + 18 } else { l.bottom + 6 }) as f32,
            0.8,
            p.rule,
        );
        self.arc((34., y as f32), 7.5, 225., 315., 1.9, p.accent);
        self.strip(
            &[
                (29., (y - 9) as f32),
                (28., (y - 4) as f32),
                (33., (y - 3) as f32),
            ],
            1.8,
            p.accent,
        );
        self.text(
            v.label("Сбросить выбор", "Reset selection"),
            54,
            y,
            174,
            16,
            SEMI,
            p.accent,
            LEFT,
        );
        self.fill([339., (y - 20) as f32, 114., 39.], 8., p.accent);
        self.text(
            v.label("Готово", "Done"),
            339,
            y,
            114,
            18,
            BOLD,
            p.ink,
            CENTER,
        );
    }

    pub(super) fn options(&self, v: &View, l: &Layout) {
        let p = self.p;
        let general = v.page == Page::General;
        if general {
            self.header(if v.title.is_empty() {
                v.label("Общие", "General")
            } else {
                &v.title
            });
        }
        self.clip(l);
        for r in &l.hits {
            let Action::Option(i) = r.action else {
                continue;
            };
            if r.y + r.h <= l.top || r.y >= l.bottom {
                continue;
            }
            let (label, control) = &v.options[i];
            let y = r.y + r.h / 2;
            let cy = y as f32;
            let right = r.x + r.w - 12;
            let end = right as f32;
            if !general {
                if i > 0 && matches!(control, Control::Settings) {
                    self.line(18., r.y as f32, end, r.y as f32, 1., p.rule);
                }
                let chosen = matches!(control, Control::Mouse(true));
                self.menu_icon(control, 27., cy, if chosen { p.accent } else { p.sub });
                if chosen {
                    self.strip(
                        &[(end - 13., cy), (end - 9., cy + 4.), (end - 1., cy - 5.)],
                        2.,
                        p.accent,
                    );
                }
                self.text(
                    label,
                    47,
                    y,
                    right - 47 - if chosen { 21 } else { 0 },
                    15,
                    if chosen { SEMI } else { NORMAL },
                    p.fg,
                    LEFT,
                );
                continue;
            }
            if i != 0 {
                self.line(21., r.y as f32, end, r.y as f32, 1., p.rule);
            }
            let mut w = 32;
            match control {
                Control::Text(value) => {
                    w = if value.is_empty() {
                        0
                    } else {
                        (value.chars().count() as i32 * 9 + 18).clamp(36, r.w / 2)
                    };
                    self.text(value, right - w, y, w, 15, SEMI, p.accent, RIGHT);
                }
                Control::Switch(on) => {
                    w = 56;
                    let b = [end - 38., cy - 10., 38., 20.];
                    if *on {
                        self.fill(b, 10., p.accent);
                        self.dot(end - 10., cy, 6.5, p.ink);
                    } else {
                        self.outline(b, 10., 1.4, p.sub);
                        self.dot(end - 28., cy, 6., p.sub);
                    }
                }
                Control::Navigate | Control::Delete => {
                    self.strip(
                        &[(end - 10., cy - 5.), (end - 5., cy), (end - 10., cy + 5.)],
                        1.7,
                        p.sub,
                    );
                }
                _ => {}
            }
            self.text(
                label,
                r.x + 12,
                y,
                r.w - 24 - w,
                16,
                NORMAL,
                if matches!(control, Control::Delete) {
                    p.critical
                } else {
                    p.fg
                },
                LEFT,
            );
        }
        self.unclip();
    }

    pub(super) fn confirm(&self, v: &View, l: &Layout) {
        let p = self.p;
        self.text(&v.title, 18, 29, l.width - 36, 20, BOLD, p.fg, LEFT);
        self.line(18., 50., 382., 50., 0.7, p.rule);
        for (i, s) in v.lines.iter().enumerate() {
            self.text(
                s,
                18,
                70 + 22 * i as i32,
                l.width - 36,
                14,
                NORMAL,
                p.sub,
                LEFT,
            );
        }
        if let Some(input) = &v.edit {
            let y = l.height - 106;
            let rect = [18., (y - 17) as f32, 364., 35.];
            self.fill(rect, 7., p.field);
            let focused = v.focus == Some(Action::Edit);
            self.outline(
                rect,
                7.,
                if focused { 1.6 } else { 1. },
                if focused { p.accent } else { p.border },
            );
            if focused {
                self.edit_text(input, [27, y, 345], 16, v.replace_text);
            } else {
                self.text(input, 27, y, 345, 16, NORMAL, p.fg, LEFT);
            }
        }
        let y = l.height - 36;
        self.text(
            v.label("Отмена", "Cancel"),
            18,
            y,
            132,
            16,
            SEMI,
            p.sub,
            CENTER,
        );
        self.fill([211., (y - 19) as f32, 171., 38.], 7., p.accent);
        self.text(
            v.label("Подтвердить", "Confirm"),
            211,
            y,
            171,
            16,
            SEMI,
            p.ink,
            CENTER,
        );
    }
}
