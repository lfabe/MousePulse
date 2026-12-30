//! Native Win32 rendering. All coordinates are in logical pixels.
mod canvas;
mod icons;
mod settings;

use crate::layout::{Action, Layout, Page, View};
use canvas::*;
use windows_sys::Win32::Graphics::Gdi::HDC;

/// The DWM border and the window clip share a single system-managed radius.
pub fn frame_color(v: &View) -> u32 {
    rgb(Palette::new(v).border)
}

/// A render target is shared between frames only while the popup is visible.
#[derive(Default)]
pub struct Renderer(Option<Canvas>);

impl Renderer {
    /// # Safety
    /// `target` must be a live HDC on the current thread during this call.
    pub unsafe fn paint(
        &mut self,
        target: HDC,
        dpi: u32,
        v: &View,
        l: &Layout,
    ) -> windows::core::Result<()> {
        if self.0.is_none() {
            self.0 = Some(Canvas::new(v)?);
        }
        let result = self.0.as_mut().unwrap().render(target, dpi, v, l, |c| {
            let (w, h) = (l.width as f32, l.height as f32);
            let p = c.p;
            c.gradient([-1., -1., w + 2., h + 2.], 0., p.bg, p.shade);
            c.feedback(v, l, false);
            match v.page {
                Page::Panel => c.panel(v, l),
                Page::Tip => c.tip(v, l),
                Page::Settings => c.settings(v, l),
                Page::Menu | Page::General => c.options(v, l),
                Page::Confirm => c.confirm(v, l),
            }
            if let Some((y, h)) = l.thumb() {
                let x = w - 12.;
                c.fill(
                    [x, l.top as f32, 5., (l.bottom - l.top) as f32],
                    2.5,
                    p.active,
                );
                c.fill(
                    [x, y as f32, 5., h as f32],
                    2.5,
                    if v.hot == Some(Action::Scroll) {
                        p.accent
                    } else {
                        p.border
                    },
                );
            }
            c.feedback(v, l, true);
        });
        if result.is_err() {
            self.0 = None;
        }
        result
    }
}

impl Canvas {
    fn feedback(&self, v: &View, l: &Layout, focus: bool) {
        let Some(action) = (if focus { v.focus } else { v.hot }) else {
            return;
        };
        if matches!(action, Action::Scroll | Action::Edit | Action::Search)
            || (focus && !v.keyboard_focus)
        {
            return;
        }
        let Some(r) = l.hits.iter().find(|h| h.action == action) else {
            return;
        };
        let list = matches!(
            action,
            Action::Toggle(_) | Action::Drag(_) | Action::Option(_)
        );
        if list {
            self.clip(l);
        }
        let bounds = [r.x as f32, r.y as f32 + 1., r.w as f32, r.h as f32 - 2.];
        if focus {
            let inset = if matches!(action, Action::Done | Action::Accept) {
                self.p.ink
            } else {
                self.p.accent
            };
            self.outline(bounds, 7., 1.5, inset);
        } else {
            self.fill(bounds, 7., self.p.active);
        }
        if list {
            self.unclip();
        }
    }

    fn panel(&self, v: &View, l: &Layout) {
        let p = self.p;
        self.logo(32., 26.);
        self.text("MousePulse", 56, 26, 220, 20, BOLD, p.fg, LEFT);
        self.gear(
            330.,
            26.,
            if v.hot == Some(Action::Settings) {
                p.accent
            } else {
                p.fg
            },
        );
        self.line(12., 51., 347., 51., 0.6, p.rule);
        if v.m650 && !v.high_contrast {
            // Follow the diagonal of the product silhouette, retaining a soft contact edge.
            for (x, y, r) in [(53., 106., 30.), (67., 130., 34.), (86., 149., 31.)] {
                for i in 0..14 {
                    let rr = r + i as f32;
                    self.oval(
                        [x - rr, y - rr, 2. * rr, 2. * rr],
                        0x050716,
                        if v.light { 3 } else { 12 },
                    );
                }
            }
        }
        if !v.m650 || !self.photo() {
            self.neutral();
        }
        if v.open_logi_options
            && (v.hot == Some(Action::OpenLogiOptions)
                || (v.keyboard_focus && v.focus == Some(Action::OpenLogiOptions)))
        {
            // Keep the shortcut indicator clear of the device silhouette.
            self.line(111., 81., 122., 70., 1.8, p.accent);
            self.strip(&[(112., 70.), (122., 70.), (122., 80.)], 1.8, p.accent);
        }
        self.text(&v.model, 148, 75, 197, 19, BOLD, p.fg, LEFT);
        self.dot(
            153.,
            98.,
            3.8,
            if v.connected { p.accent } else { p.critical },
        );
        self.text(&v.connection, 163, 98, 182, 13, NORMAL, p.sub, LEFT);
        self.text(
            &v.charge,
            150,
            130,
            192,
            if v.level.is_some() { 35 } else { 22 },
            BOLD,
            p.fg,
            LEFT,
        );
        self.fill([151., 154., 192., 10.], 5., p.track);
        if let Some(level) = v.level {
            let (a, b) = if v.high_contrast {
                (p.accent, p.accent)
            } else {
                match level {
                    0..=10 => (p.critical, p.critical),
                    11..=30 => (p.warning, p.warning),
                    _ => (p.accent, p.end),
                }
            };
            self.gradient([151., 154., 1.92 * level.min(100) as f32, 10.], 5., a, b);
        }
        if !v.logi_notice.is_empty() {
            self.fill([15., 186., 330., 30.], 8., p.active);
            self.arc((31., 201.), 7., 0., 360., 1.4, p.accent);
            self.dot(31., 198., 1., p.accent);
            self.line(31., 201., 31., 204., 1.5, p.accent);
            self.text(&v.logi_notice, 47, 201, 290, 14, SEMI, p.fg, LEFT);
        }
        self.clip(l);
        let mut top = l.top - l.scroll;
        let edge = if l.scroll_max > 0 { 337 } else { 344 };
        for row in &v.rows {
            if row.divider {
                self.line(
                    17.,
                    (top + 5) as f32,
                    edge as f32,
                    (top + 5) as f32,
                    0.75,
                    p.rule,
                );
                top += 11;
            }
            let y = top + 15;
            top += 30;
            if top <= l.top || y - 15 >= l.bottom {
                continue;
            }
            self.metric(31., y as f32, row.icon);
            let value_width = (self.advance(&row.value, 15, BOLD) + 2).clamp(64, 147);
            self.text(
                &row.name,
                56,
                y,
                edge - 64 - value_width,
                14,
                NORMAL,
                p.fg,
                LEFT,
            );
            self.text(
                &row.value,
                edge - value_width,
                y,
                value_width,
                15,
                BOLD,
                p.fg,
                RIGHT,
            );
        }
        self.unclip();
    }

    fn tip(&self, v: &View, l: &Layout) {
        let w = l.width - 20;
        let suffix = v.status_suffix();
        let reserve = (self.advance(&suffix, 12, SEMI) + 1).min(w - 32);
        let name = self.advance(&v.model, 12, SEMI).min(w - reserve);
        self.text(&v.model, 10, 13, name, 12, SEMI, self.p.fg, LEFT);
        self.text(&suffix, 10 + name, 13, w - name, 12, SEMI, self.p.fg, LEFT);
        let more = l.hits.iter().any(|r| r.action == Action::More);
        let visible = ((l.height - 10) / 15 - 1 - i32::from(more)).max(0) as usize;
        for (i, s) in v.lines.iter().take(visible).enumerate() {
            self.text(s, 10, 28 + i as i32 * 15, w, 12, NORMAL, self.p.fg, LEFT);
        }
        if more {
            let n = v.lines.len() - visible;
            let prompt = if v.ru {
                format!("Ещё {n} · Открыть →")
            } else {
                format!("{n} more · Open →")
            };
            self.text(&prompt, 10, l.height - 14, w, 13, SEMI, self.p.accent, LEFT);
        }
    }
}
