//! Logical pixels. The same layout drives rendering, pointer and keyboard interaction.
#[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
pub enum Page {
    #[default]
    Panel,
    Tip,
    Menu,
    Settings,
    General,
    Confirm,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    Settings,
    OpenLogiOptions,
    Panel,
    Done,
    Close,
    General,
    Reset,
    Search,
    Theme(usize),  // dark, light, auto
    Tab(bool),     // true = hover
    Toggle(usize), // fixed catalogue index
    Drag(usize),
    Option(usize), // index into View::options
    Accept,
    Cancel,
    Edit,
    More,
    Scroll,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Icon {
    Calendar,
    Hourglass,
    History,
    Timer,
    Click,
    Battery,
    Scroll,
    Distance,
    Device,
    Clock,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MetricRow {
    pub name: String,
    pub value: String,
    pub icon: Icon,
    pub divider: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Item {
    Group(String),
    Metric {
        index: usize,
        name: String,
        checked: bool,
        disabled: Option<String>,
    },
}

/// Presentation of an option is independent of its translated caption.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Control {
    Text(String),
    Switch(bool),
    Navigate,
    Delete,
    Mouse(bool),
    Settings,
    Pause(bool),
    Quit,
}

#[derive(Default, Clone, Debug, Eq, PartialEq)]
pub struct View {
    pub page: Page,
    pub ru: bool,
    pub light: bool,
    pub high_contrast: bool,
    pub theme: usize,
    pub focus: Option<Action>,
    pub keyboard_focus: bool,
    pub replace_text: bool,
    pub hot: Option<Action>,
    pub scroll: i32,
    // Panel, Tip
    pub model: String,
    pub m650: bool,
    pub open_logi_options: bool,
    pub logi_notice: String,
    pub connected: bool,
    pub connection: String,
    pub level: Option<u8>,
    pub charge: String, // "75%" or qualitative
    pub rows: Vec<MetricRow>,
    pub lines: Vec<String>, // Tip, excluding title; Confirm: description
    // Settings
    pub hover: bool,
    pub query: String,
    pub items: Vec<Item>,
    pub selected: usize,
    // Menu, General
    pub options: Vec<(String, Control)>, // localized (name,value), both clickable
    // Confirm
    pub title: String,
    pub edit: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Hit {
    pub action: Action,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[derive(Default, Clone, Debug)]
pub struct Layout {
    pub width: i32,
    pub height: i32,
    pub scroll_max: i32,
    pub scroll: i32,
    pub top: i32,
    pub bottom: i32,
    pub hits: Vec<Hit>,
}

impl Layout {
    pub fn thumb(&self) -> Option<(i32, i32)> {
        let span = self.bottom - self.top;
        if self.scroll_max == 0 || span < 2 {
            return None;
        }
        let length = (span * span / (span + self.scroll_max)).max(18).min(span);
        Some((
            self.top + self.scroll * (span - length) / self.scroll_max,
            length,
        ))
    }

    /// Offset required to reveal a control while keeping the fixed header and footer still.
    pub fn reveal(&self, action: Action) -> i32 {
        if !matches!(
            action,
            Action::Toggle(_) | Action::Drag(_) | Action::Option(_)
        ) {
            return self.scroll;
        }
        let Some(r) = self.hits.iter().find(|r| r.action == action) else {
            return self.scroll;
        };
        let dy = (r.y - self.top).min(0) + (r.y + r.h - self.bottom).max(0);
        (self.scroll + dy).clamp(0, self.scroll_max)
    }

    fn add(&mut self, action: Action, x: i32, y: i32, w: i32, h: i32) {
        self.hits.push(Hit { action, x, y, w, h });
    }

    fn list(&mut self, v: &View, top: i32, bottom: i32, content: i32) {
        self.top = top;
        self.bottom = bottom.max(top);
        self.scroll_max = (content - (self.bottom - top)).max(0);
        self.scroll = v.scroll.clamp(0, self.scroll_max);
        if self.scroll_max > 0 {
            self.add(Action::Scroll, self.width - 16, top, 13, self.bottom - top);
        }
    }

    pub fn hit(&self, x: i32, y: i32) -> Option<Action> {
        self.hits
            .iter()
            .rev()
            .find(|r| {
                x >= r.x
                    && x < r.x + r.w
                    && y >= r.y
                    && y < r.y + r.h
                    && (!matches!(
                        r.action,
                        Action::Toggle(_) | Action::Drag(_) | Action::Option(_)
                    ) || (y >= self.top && y < self.bottom))
            })
            .map(|r| r.action)
    }
}

impl Item {
    pub(crate) fn height(&self, index: usize) -> i32 {
        match self {
            Self::Metric {
                disabled: Some(_), ..
            } => 45,
            Self::Group(_) if index == 0 => 25,
            Self::Group(_) => 35,
            _ => 30,
        }
    }
}

impl View {
    pub(crate) fn label<'a>(&self, ru: &'a str, en: &'a str) -> &'a str {
        if self.ru {
            ru
        } else {
            en
        }
    }
    pub(crate) fn status_suffix(&self) -> String {
        if self.connection.is_empty() || self.connected {
            format!(" · {}", self.charge)
        } else {
            format!(" · {} · {}", self.charge, self.connection)
        }
    }
}

fn tip_width(text: &str) -> i32 {
    // Estimate at 12 px. Actual glyph widths are checked once more by the paint pass.
    text.chars()
        .map(|c| match c {
            ' ' | '.' | ',' | ':' | 'i' | 'j' | 't' | 'l' | '·' | '!' | '1' => 4,
            'м' | 'ж' | 'ш' | 'щ' | 'ы' | 'ю' | 'M' | 'W' | 'w' | 'm' | '%' => 10,
            '0'..='9' | 'а'..='я' => 7,
            _ => 8,
        })
        .sum::<i32>()
        * 9
        / 10
        + 22
}

pub fn measure(v: &View, max_height: i32) -> Layout {
    use Action::*;
    let mut l = Layout::default();
    match v.page {
        Page::Panel => {
            l.width = 360;
            let items =
                30 * v.rows.len() as i32 + 11 * v.rows.iter().filter(|r| r.divider).count() as i32;
            let notice = if v.logi_notice.is_empty() { 0 } else { 36 };
            l.height = (191 + notice + items + if items > 0 { 10 } else { 0 }).min(max_height);
            l.add(Settings, 311, 6, 39, 40);
            if v.open_logi_options {
                l.add(OpenLogiOptions, 14, 57, 122, 128);
            }
            l.list(v, 186 + notice, l.height - 15, items);
        }
        Page::Tip => {
            l.width = v
                .lines
                .iter()
                .map(|s| tip_width(s))
                .fold(
                    tip_width(&format!("{}{}", v.model, v.status_suffix())),
                    i32::max,
                )
                .clamp(140, 420);
            let n = v.lines.len() as i32;
            let lines = (n + 1).min(((max_height - 10) / 15).max(2));
            l.height = lines * 15 + 10;
            if n + 1 > lines {
                l.add(More, 4, l.height - 22, l.width - 8, 20);
            }
        }
        Page::Settings => {
            l.width = 470;
            l.height = 644.min(max_height);
            l.add(Panel, 13, 9, 40, 39);
            l.add(Close, 421, 9, 36, 39);
            l.add(Theme(0), 123, 71, 111, 38);
            l.add(Theme(1), 234, 71, 114, 38);
            l.add(Theme(2), 348, 71, 105, 38);
            let compact = l.height < 440;
            let dy = if compact { -43 } else { 0 };
            l.add(Tab(false), 22, 158 + dy, 123, 39);
            l.add(Tab(true), 151, 158 + dy, 158, 39);
            l.add(General, 354, 158 + dy, 95, 39);
            l.add(Search, 19, 211 + dy, 432, 31);
            l.list(
                v,
                254 + dy,
                l.height - if compact { 66 } else { 90 },
                v.items
                    .iter()
                    .enumerate()
                    .map(|(i, item)| item.height(i))
                    .sum(),
            );
            let mut y = l.top - l.scroll;
            for (i, item) in v.items.iter().enumerate() {
                if let Item::Metric {
                    index,
                    checked,
                    disabled,
                    ..
                } = item
                {
                    if disabled.is_none() || *checked {
                        l.add(Toggle(*index), 20, y, 430, item.height(i));
                    }
                    if *checked {
                        l.add(Drag(*index), 410, y, 36, item.height(i));
                    }
                }
                y += item.height(i);
            }
            l.add(Reset, 17, l.height - 55, 207, 39);
            l.add(Done, 339, l.height - 55, 114, 39);
        }
        Page::General | Page::Menu => {
            let general = v.page == Page::General;
            l.width = if general { 470 } else { 280 };
            let row = if general { 42 } else { 36 };
            let top = if general { 62 } else { 8 };
            let items = row * v.options.len() as i32;
            l.height =
                (top + items + 10)
                    .min(max_height)
                    .min(if general { 644 } else { max_height });
            if general {
                l.add(Settings, 13, 9, 40, 39);
                l.add(Close, 421, 9, 36, 39);
            }
            l.list(v, top, l.height - 10, items);
            for i in 0..v.options.len() {
                l.add(
                    Option(i),
                    8,
                    top + i as i32 * row - l.scroll,
                    l.width - if l.scroll_max > 0 { 26 } else { 16 },
                    row,
                );
            }
        }
        Page::Confirm => {
            l.width = 400;
            let body = 58 + v.lines.len() as i32 * 22;
            l.height = body + if v.edit.is_some() { 54 } else { 0 } + 76;
            if v.edit.is_some() {
                l.add(Edit, 18, body + 7, l.width - 36, 35);
            }
            l.add(Cancel, 18, l.height - 55, 132, 38);
            l.add(Accept, 211, l.height - 55, 171, 38);
        }
    }
    l
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{catalog, model::State};

    #[test]
    fn panel_adapts_to_selection_and_preserves_fixed_header() {
        let demo = State::demo(1_790_000_000_000);
        let row = catalog::panel(&demo.devices["demo"], true, 1_790_000_000_000)[0].clone();
        for n in [0, 5, 12, 38] {
            let view = View {
                rows: vec![row.clone(); n],
                scroll: i32::MAX,
                ..Default::default()
            };
            let layout = measure(&view, 465);
            assert_eq!(layout.hit(330, 25), Some(Action::Settings));
            assert_eq!(layout.width, 360);
            assert_eq!(layout.top, 186);
            assert_eq!(layout.scroll, layout.scroll_max);
            assert!(layout.height <= 465);
            if n == 0 {
                assert_eq!(layout.height, 191);
            }
            assert_eq!(layout.thumb().is_some(), n > 5);
            if let Some((y, h)) = layout.thumb() {
                assert_eq!(y + h, layout.bottom);
            }
        }
    }

    #[test]
    fn image_action_stays_inside_the_panel_and_can_be_disabled() {
        let mut v = View::default();
        assert_eq!(measure(&v, 640).hit(76, 118), None);
        v.open_logi_options = true;
        let panel = measure(&v, 640);
        assert_eq!(panel.hit(76, 118), Some(Action::OpenLogiOptions));
        assert_eq!(panel.hit(170, 118), None);
        assert_eq!(panel.hit(76, 190), None);
        assert_eq!(panel.hit(76, 42), None);
        assert_eq!(panel.hit(330, 26), Some(Action::Settings));
        v.logi_notice = "Logi Options+ not found".into();
        let notice = measure(&v, 640);
        assert_eq!(notice.height, panel.height + 36);
        assert_eq!(notice.top, panel.top + 36);
        assert_eq!(notice.hit(330, 26), Some(Action::Settings));
        v.page = Page::Tip;
        assert_eq!(measure(&v, 640).hit(76, 118), None);
    }

    #[test]
    fn keyboard_can_reveal_every_enabled_metric_without_hiding_settings() {
        let demo = State::demo(1_790_000_000_000);
        let mut view = View {
            page: Page::Settings,
            items: catalog::list(&demo.devices["demo"], false, true, ""),
            ..Default::default()
        };
        for height in [335, 470, 644] {
            view.scroll = 0;
            let layout = measure(&view, height);
            for h in layout.hits {
                let Action::Toggle(_) = h.action else {
                    continue;
                };
                view.scroll = measure(&view, height).reveal(h.action);
                let at = measure(&view, height);
                let y = h.y - view.scroll;
                assert!(y >= at.top && y + h.h <= at.bottom);
                assert_eq!(at.hit(31, y + 12), Some(h.action));
                assert_eq!(at.hit(140, 90), Some(Action::Theme(0)));
                assert_eq!(at.hit(390, height - 36), Some(Action::Done));
            }
        }
    }

    #[test]
    fn drag_handle_and_disabled_rows_are_not_checkboxes() {
        let mut view = View {
            page: Page::Settings,
            ..Default::default()
        };
        view.items.push(Item::Metric {
            index: 3,
            name: "Selected".into(),
            checked: true,
            disabled: None,
        });
        view.items.push(Item::Metric {
            index: 9,
            name: "Disabled".into(),
            checked: false,
            disabled: Some("Unknown".into()),
        });
        let l = measure(&view, 644);
        assert_eq!(l.hit(31, l.top + 14), Some(Action::Toggle(3)));
        assert_eq!(l.hit(430, l.top + 14), Some(Action::Drag(3)));
        assert_eq!(l.hit(32, l.top + 46), None);
    }

    #[test]
    fn hover_overflow_reserves_an_explicit_action() {
        let mut view = View {
            page: Page::Tip,
            lines: vec!["x".into(); 38],
            ..Default::default()
        };
        let small = measure(&view, 368);
        assert!(small.height <= 368);
        assert_eq!(small.hit(25, small.height - 14), Some(Action::More));
        view.lines.truncate(4);
        let default = measure(&view, 368);
        assert_eq!(default.height, 85);
        assert!(default.hits.is_empty());
    }
}
