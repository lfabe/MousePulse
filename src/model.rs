//! Platform-independent mouse accounting. Wall times are Unix milliseconds,
//! event ticks are milliseconds on a monotonic clock. Never persist a tick
//! or a raw report, including when the process exits cleanly.
use chrono::{Days, Local, NaiveDate, TimeZone};
use serde::{Deserialize, Serialize};
use std::{cell::Cell, collections::BTreeMap};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct State {
    pub settings: Settings,
    pub devices: BTreeMap<String, Device>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub primary: String,
    pub theme: String,
    pub lang: String,
    pub idle_secs: u32,
    pub paused: bool,
    pub autostart: bool,
    pub open_logi_options: bool,
    pub warnings: Vec<u8>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            primary: String::new(),
            theme: "auto".into(),
            lang: "ru".into(),
            idle_secs: 30,
            paused: false,
            autostart: false,
            open_logi_options: true,
            warnings: vec![20, 10],
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    /// Bit order is left, right, middle, X1, X2.
    pub down: u8,
    pub up: u8,
    pub wheel: i32,
    /// Raw counts only, never screen coordinates. None on absolute devices.
    pub relative: Option<(i32, i32)>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Counts {
    pub active_ms: u64,
    pub clicks: [u64; 5],
    pub up: u64,
    pub down: u64,
    pub meters: f64,
    pub relative: bool,
    pub unscaled: bool,
    pub reconnects: u32,
}

impl Counts {
    pub fn clicks(&self) -> u64 {
        self.clicks.iter().sum()
    }

    fn add(&mut self, other: &Self) {
        self.active_ms += other.active_ms;
        for (ours, theirs) in self.clicks.iter_mut().zip(other.clicks) {
            *ours += theirs;
        }
        self.up += other.up;
        self.down += other.down;
        self.meters += other.meters;
        self.relative |= other.relative;
        self.unscaled |= other.unscaled;
        self.reconnects += other.reconnects;
    }
}

/// One segment per battery present on a calendar day. Multiple replacements
/// in one day must not erase that day's totals or mix the individual cycles.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Segment {
    cycle: u32,
    counts: Counts,
    level: Option<u8>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct Day {
    segments: Vec<Segment>,
    #[serde(skip)]
    pub(crate) dirty: Cell<bool>,
}

#[derive(Clone, Copy, Debug)]
struct LocalDay {
    day: NaiveDate,
    start: i64,
    end: i64,
}

fn date(now: i64) -> NaiveDate {
    Local
        .timestamp_millis_opt(now)
        .single()
        .expect("valid system time")
        .date_naive()
}

// A local day need not have 24 hours. Some zones skip midnight itself.
fn midnight(day: NaiveDate) -> i64 {
    let first = day.and_hms_opt(0, 0, 0).unwrap();
    (0..=1440)
        .find_map(|m| {
            Local
                .from_local_datetime(&(first + chrono::Duration::minutes(m)))
                .earliest()
        })
        .expect("local midnight or first valid time")
        .timestamp_millis()
}

#[derive(Clone, Debug, Default)]
struct Session {
    previous: Option<(u64, NaiveDate)>,
    calendar: Option<LocalDay>,
    held: u8,
}

impl Session {
    // At high polling rates avoid asking the OS for local-time conversions
    // per report. Discard this cache on sleep or a system time/zone change.
    fn calendar(&mut self, now: i64) -> LocalDay {
        if let Some(cached) = self.calendar {
            if (cached.start..cached.end).contains(&now) {
                return cached;
            }
        }
        let day = date(now);
        let result = LocalDay {
            day,
            start: midnight(day),
            end: midnight(day.succ_opt().unwrap()),
        };
        self.calendar = Some(result);
        result
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct History {
    #[serde(skip)]
    pub(crate) days: BTreeMap<NaiveDate, Day>,
    #[serde(skip)]
    pub(crate) purge: Cell<bool>,
    #[serde(skip)]
    session: Session,
    /// Each confirmed change, including its observation date when installation is unknown.
    changes: Vec<(Option<NaiveDate>, NaiveDate)>,
    warned: Vec<u8>,
    wheel_remainder: [u8; 2],
    disconnected: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Device {
    pub name: String,
    pub connection: String,
    #[serde(skip)]
    pub connected: bool,
    pub shared: bool,
    pub rechargeable: bool,
    pub battery_supported: bool,
    pub dpi: Option<u32>,
    pub manual_dpi: Option<u32>,
    pub relative: bool,
    pub firmware: Option<String>,
    pub panel: Vec<String>,
    pub hover: Vec<String>,
    pub level: Option<u8>,
    pub grade: Option<String>,
    pub measured: Option<i64>,
    pub installed: Option<NaiveDate>,
    pub since: NaiveDate,
    pub incomplete: bool,
    pub replacements: u32,
    pub last_connect: Option<i64>,
    pub last_input: Option<i64>,
    pub history: History,
}

impl Default for Device {
    fn default() -> Self {
        Self {
            name: String::new(),
            connection: String::new(),
            connected: false,
            shared: false,
            rechargeable: false,
            battery_supported: false,
            dpi: None,
            manual_dpi: None,
            relative: false,
            firmware: None,
            panel: crate::catalog::defaults(),
            hover: crate::catalog::defaults(),
            level: None,
            grade: None,
            measured: None,
            installed: None,
            since: Local::now().date_naive(),
            incomplete: false,
            replacements: 0,
            last_connect: None,
            last_input: None,
            history: History::default(),
        }
    }
}

impl Device {
    /// Absorb per-handle counters collected while Windows was resolving the
    /// persistent device ID. No raw movement or sequence of points is kept.
    pub fn adopt_pending(&mut self, pending: Device) {
        self.relative |= pending.relative;
        self.last_input = pending.last_input;
        self.history.session = pending.history.session;
        for (day, row) in pending.history.days {
            for segment in row.segments {
                self.segment(day).counts.add(&segment.counts);
            }
        }
        if let Some(t) = self.last_input {
            for (i, extra) in pending.history.wheel_remainder.into_iter().enumerate() {
                let value = self.history.wheel_remainder[i] + extra;
                self.history.wheel_remainder[i] = value % 120;
                if value >= 120 {
                    let counts = &mut self.segment(date(t)).counts;
                    if i == 0 {
                        counts.up += 1
                    } else {
                        counts.down += 1
                    }
                }
            }
        }
    }

    pub fn effective_dpi(&self) -> Option<u32> {
        self.manual_dpi.or(self.dpi).filter(|dpi| *dpi > 0)
    }

    pub fn cycle_start(&self) -> NaiveDate {
        self.installed
            .or_else(|| self.history.changes.last().map(|c| c.1))
            .unwrap_or(self.since)
    }

    fn segment(&mut self, day: NaiveDate) -> &mut Segment {
        let row = self.history.days.entry(day).or_default();
        row.dirty.set(true);
        if row.segments.last().map(|s| s.cycle) != Some(self.replacements) {
            row.segments.push(Segment {
                cycle: self.replacements,
                ..Segment::default()
            });
        }
        row.segments.last_mut().unwrap()
    }

    pub fn today(&self, day: NaiveDate) -> Counts {
        self.range(day, 1)
    }

    pub fn range(&self, day: NaiveDate, days: u32) -> Counts {
        if days == 0 {
            return Counts::default();
        }
        let start = day
            .checked_sub_days(Days::new(u64::from(days - 1)))
            .unwrap_or(NaiveDate::MIN);
        self.sum(start..=day, false)
    }

    pub fn cycle(&self) -> Counts {
        self.sum(.., true)
    }

    pub fn total(&self) -> Counts {
        self.sum(.., false)
    }

    fn sum(&self, range: impl std::ops::RangeBounds<NaiveDate>, current: bool) -> Counts {
        let mut result = Counts::default();
        for (_, row) in self.history.days.range(range) {
            for segment in &row.segments {
                if !current || segment.cycle == self.replacements {
                    result.add(&segment.counts);
                }
            }
        }
        result
    }

    pub fn reset_series(&mut self) {
        self.history.session = Session::default();
    }

    /// Call only for physical attach/detach, never for a failed battery poll.
    pub fn connect(&mut self, connected: bool, now: i64) {
        if connected == self.connected {
            return;
        }
        self.connected = connected;
        self.reset_series();
        if connected {
            if self.history.disconnected {
                self.segment(date(now)).counts.reconnects += 1;
            }
            if self.history.disconnected || self.last_connect.is_none() {
                self.last_connect = Some(now);
            }
        }
        self.history.disconnected = !connected;
    }

    /// Caller filters paused or locked sessions. Every accepted mouse action
    /// can close the preceding interval, including button-up and wheel events.
    pub fn input(&mut self, event: Input, tick_ms: u64, now: i64, idle_secs: u32) {
        let session = &mut self.history.session;
        let cal = session.calendar(now);
        let pressed = event.down & !session.held;
        session.held = (session.held | event.down) & !event.up;
        let prev = session.previous.replace((tick_ms, cal.day));
        self.last_input = Some(now);
        let mut elapsed = 0;
        if let Some((tick, day)) = prev {
            if let Some(delta) = tick_ms
                .checked_sub(tick)
                .filter(|&d| d <= u64::from(idle_secs) * 1000)
            {
                elapsed = delta;
                if Some(day) == cal.day.pred_opt() {
                    elapsed = delta.min((now - cal.start) as u64);
                    self.segment(day).counts.active_ms += delta - elapsed;
                }
            }
        }
        // Keep high-resolution wheel residuals independent in each direction.
        let remainder = &mut self.history.wheel_remainder[usize::from(event.wheel < 0)];
        let units = event.wheel.unsigned_abs() + u32::from(*remainder);
        *remainder = (units % 120) as u8;
        let steps = u64::from(units / 120);
        let dpi = self.effective_dpi();
        self.relative |= event.relative.is_some();
        let counts = &mut self.segment(cal.day).counts;
        counts.active_ms += elapsed;
        if pressed != 0 {
            for (bit, value) in counts.clicks.iter_mut().enumerate() {
                *value += u64::from((pressed >> bit) & 1);
            }
        }
        if event.wheel < 0 {
            counts.down += steps;
        } else {
            counts.up += steps;
        }
        if let Some((x, y)) = event.relative {
            counts.relative = true;
            if (x, y) != (0, 0) {
                if let Some(dpi) = dpi {
                    let (x, y) = (f64::from(x), f64::from(y));
                    counts.meters += (x * x + y * y).sqrt() * 0.0254 / f64::from(dpi);
                } else {
                    counts.unscaled = true;
                }
            }
        }
    }

    /// Today's replacement is effective at confirmation, a past installation
    /// starts at local midnight. Never move an already archived cycle forward.
    pub fn replace(&mut self, day: Option<NaiveDate>, now: i64) -> bool {
        let today = date(now);
        if let Some(start) = day {
            if start > today || (self.replacements > 0 && start < self.cycle_start()) {
                return false;
            }
            if start < today {
                for (_, row) in self.history.days.range_mut(start..) {
                    if let Some(segment) = row
                        .segments
                        .last_mut()
                        .filter(|s| s.cycle == self.replacements)
                    {
                        segment.cycle += 1;
                        row.dirty.set(true);
                    }
                }
            }
        }
        self.history.changes.push((day, today));
        self.history.warned.clear();
        self.history.wheel_remainder = [0; 2];
        if day.is_none_or(|d| d == today) || self.measured.is_some_and(|t| Some(date(t)) < day) {
            self.level = None;
            self.grade = None;
            self.measured = None;
        }
        self.installed = day;
        self.incomplete = day.is_some_and(|d| d < today);
        self.replacements += 1;
        self.reset_series();
        true
    }

    pub fn clear(&mut self, now: i64) {
        self.history = History::default();
        self.history.purge.set(true);
        self.installed = None;
        self.since = date(now);
        self.incomplete = false;
        self.replacements = 0;
        self.last_input = None;
        self.last_connect = None;
        self.level = None;
        self.grade = None;
        self.measured = None;
    }
}

impl State {
    pub fn reset_series(&mut self) {
        for device in self.devices.values_mut() {
            device.reset_series();
        }
    }

    pub fn pause(&mut self, paused: bool) {
        self.settings.paused = paused;
        self.reset_series();
    }

    pub fn clear(&mut self, now: i64) {
        for device in self.devices.values_mut() {
            device.clear(now);
        }
    }

    /// Synthetic history, deliberately using the normal aggregation and forecast.
    pub fn demo(now: i64) -> Self {
        let today = date(now);
        let start = today - Days::new(126);
        let mut mouse = Device {
            name: "Logitech M650 L".into(),
            connection: "Logi Bolt".into(),
            since: start,
            relative: true,
            dpi: Some(1000),
            ..Device::default()
        };
        mouse.connect(true, now);
        mouse.replace(Some(start), midnight(start));
        for i in 0..=126 {
            let day = today - Days::new(i);
            let minutes = if i == 0 {
                138
            } else {
                182 + u64::from(i <= 12)
            };
            mouse.segment(day).counts = Counts {
                active_ms: minutes * 60_000,
                clicks: [1470, 302, 30, 25, 15],
                up: 227,
                down: 299,
                relative: true,
                meters: 32.65,
                ..Counts::default()
            };
            if i <= 100 && i % 4 == 0 {
                mouse.segment(day).level = Some(75 + (i / 4) as u8);
            }
        }
        mouse.battery(Some(75), None, now, &[]);
        mouse.last_input = Some(now);
        let mut state = Self::default();
        state.settings.primary = "demo".into();
        state.devices.insert(state.settings.primary.clone(), mouse);
        state
    }
}

const DAY_MS: i64 = 86_400_000;

impl Device {
    /// Ignore missing responses; a grade is never coerced into a percentage.
    /// Return at most one alert, marking all crossed thresholds for this cycle.
    pub fn battery(
        &mut self,
        level: Option<u8>,
        grade: Option<String>,
        now: i64,
        warnings: &[u8],
    ) -> Option<u8> {
        let level = level.filter(|v| *v <= 100);
        if level.is_none() && grade.is_none() {
            return None;
        }
        self.battery_supported = true;
        self.level = level;
        self.grade = grade;
        self.measured = Some(now);
        let current = level?;
        self.segment(date(now)).level = Some(current);
        let mut warning = None;
        for &threshold in warnings {
            if (current..=100).contains(&threshold) && !self.history.warned.contains(&threshold) {
                self.history.warned.push(threshold);
                warning = Some(threshold.min(warning.unwrap_or(100)));
            }
        }
        warning
    }

    fn level_on(&self, day: NaiveDate) -> Option<u8> {
        self.history
            .days
            .get(&day)?
            .segments
            .last()
            .filter(|s| s.cycle == self.replacements)?
            .level
    }

    /// No interpolation when a calendar endpoint is missing.
    pub fn drain(&self, days: u32, now: i64) -> Option<i16> {
        let today = date(now);
        let then = today.checked_sub_days(Days::new(u64::from(days)))?;
        let level = self.level?;
        if self.level_on(today)? != level {
            return None;
        }
        let used = i16::from(self.level_on(then)?) - i16::from(level);
        (used >= 0).then_some(used)
    }

    /// A bounded Theil–Sen estimate over daily endpoints, with plateaus.
    /// A suspicious jump only suppresses the estimate, never changes cycles.
    pub fn remaining_days(&self, now: i64) -> Option<u32> {
        let level = self.level?;
        if !(0..=7 * DAY_MS).contains(&now.saturating_sub(self.measured?)) {
            return None;
        }
        let today = date(now);
        let start = today - Days::new(180);
        let mut samples = Vec::new();
        for (day, row) in self.history.days.range(start..=today) {
            if let Some(value) = row
                .segments
                .last()
                .filter(|s| s.cycle == self.replacements)
                .and_then(|s| s.level)
            {
                samples.push(((*day - start).num_days(), i32::from(value)));
            }
        }
        if samples.len() < 4 || samples.last()?.1 != i32::from(level) {
            return None;
        }
        // Ignore an isolated reading surrounded by two similar readings.
        let mut i = 1;
        while i + 1 < samples.len() {
            let (_, a) = samples[i - 1];
            let (_, b) = samples[i];
            let (_, c) = samples[i + 1];
            if (a - c).abs() <= 3 && (a - b).abs() >= 5 && (c - b).abs() >= 5 {
                samples.remove(i);
            } else {
                i += 1;
            }
        }
        // Discard the old trend after a sustained increase or implausibly fast drop.
        let offset = samples
            .windows(2)
            .rposition(|pair| {
                let [(t0, a), (t1, b)] = [pair[0], pair[1]];
                b - a >= 5 || (a - b >= 10 && t1 - t0 <= 7)
            })
            .map_or(0, |pos| pos + 1);
        let samples = &samples[offset..];
        if samples.last()?.0 - samples.first()?.0 < 14 {
            return None;
        }
        let mut low = samples[0].1;
        let mut drops = 0;
        for &(_, value) in samples {
            if value < low {
                drops += 1;
                low = value;
            }
        }
        if drops < 3 {
            return None;
        }
        // Uniform decimation caps temporary storage below 10 KiB per forecast.
        let n = samples.len().min(48);
        let point = |i: usize| samples[i * (samples.len() - 1) / (n - 1)];
        let mut slopes = Vec::with_capacity(n * (n - 1) / 2);
        for i in 0..n {
            let (t0, a) = point(i);
            for j in i + 1..n {
                let (t1, b) = point(j);
                if t1 - t0 >= 7 {
                    slopes.push(f64::from(a - b) / (t1 - t0) as f64);
                }
            }
        }
        slopes.sort_unstable_by(f64::total_cmp);
        let rate = (slopes[slopes.len() / 2] + slopes[(slopes.len() - 1) / 2]) / 2.0;
        (rate > 0.0).then(|| (f64::from(level) / rate).round() as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn activity_while_resolving_identity() {
        let mut stored = Device::default();
        stored.input(
            Input {
                wheel: 60,
                ..Default::default()
            },
            0,
            at(0),
            30,
        );
        stored.reset_series();
        let mut pending = Device::default();
        pending.input(
            Input {
                down: 1,
                wheel: 60,
                ..Default::default()
            },
            5000,
            at(0) + 5000,
            30,
        );
        pending.input(movement(), 6000, at(0) + 6000, 30);
        stored.adopt_pending(pending);
        stored.input(
            Input {
                down: 1,
                ..Default::default()
            },
            8000,
            at(0) + 8000,
            30,
        );
        let counts = stored.total();
        assert_eq!((counts.active_ms, counts.up, counts.clicks()), (3000, 1, 1));
    }

    fn day() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 1, 20).unwrap()
    }

    fn at(d: i64) -> i64 {
        midnight(day() + chrono::Duration::days(d)) + DAY_MS / 2
    }

    fn movement() -> Input {
        Input {
            relative: Some((3, 4)),
            ..Input::default()
        }
    }

    fn mouse() -> Device {
        Device {
            since: day(),
            ..Device::default()
        }
    }

    #[test]
    fn inclusive_threshold_drops_the_whole_long_gap() {
        let mut d = mouse();
        for second in [0, 10, 40, 71, 76] {
            d.input(
                movement(),
                second * 1000,
                at(0) + (second as i64) * 1000,
                30,
            );
        }
        assert_eq!(d.total().active_ms, 45_000);
        d.input(movement(), 76_123, at(0) - 5000, 30);
        assert_eq!(
            d.total().active_ms,
            45_123,
            "monotonic even if wall time runs backwards"
        );
        d.input(movement(), 77_124, at(0) + 1000, 1);
        assert_eq!(d.total().active_ms, 45_123);
    }

    #[test]
    fn local_midnight_splits_activity_without_splitting_the_battery() {
        let mut d = mouse();
        let boundary = midnight(day());
        d.input(movement(), 0, boundary - 5000, 30);
        d.input(movement(), 10_000, boundary + 5000, 30);
        assert_eq!(d.today(day().pred_opt().unwrap()).active_ms, 5000);
        assert_eq!(d.today(day()).active_ms, 5000);
        assert_eq!(d.cycle().active_ms, 10_000);
        assert_eq!(d.range(day(), 2).active_ms, 10_000);
    }

    #[test]
    fn short_sleep_pause_and_hardware_detach_break_independent_streams() {
        let mut state = State::default();
        for (id, tick) in [("a", 0), ("b", 10), ("a", 11), ("b", 30)] {
            let d = state.devices.entry(id.into()).or_insert_with(mouse);
            d.connect(true, at(0));
            d.input(movement(), tick, at(0) + tick as i64, 30);
        }
        state.reset_series();
        let a = state.devices.get_mut("a").unwrap();
        a.input(movement(), 300, at(0) + 300, 30);
        a.connect(false, at(0) + 350);
        a.connect(true, at(0) + 380);
        a.connect(true, at(0) + 390);
        a.input(movement(), 400, at(0) + 400, 30);
        state.pause(true);
        state.pause(false);
        state
            .devices
            .get_mut("a")
            .unwrap()
            .input(movement(), 500, at(0) + 500, 30);
        assert_eq!(state.devices["a"].total().active_ms, 11);
        assert_eq!(state.devices["a"].total().reconnects, 1);
        assert_eq!(state.devices["b"].total().active_ms, 20);
    }

    #[test]
    fn button_edges_and_high_resolution_scroll_directions() {
        let mut d = mouse();
        for (down, up, wheel) in [(31, 0, 30), (31, 0, -80), (0, 9, 90), (9, 0, -160)] {
            d.input(
                Input {
                    down,
                    up,
                    wheel,
                    relative: None,
                },
                0,
                at(0),
                30,
            );
        }
        let c = d.total();
        assert_eq!(c.clicks, [2, 1, 1, 2, 1]);
        assert_eq!(c.clicks(), 7);
        assert_eq!((c.up, c.down), (1, 2));
    }

    #[test]
    fn physical_distance_needs_relative_counts_and_calibration_at_capture() {
        let mut d = mouse();
        d.input(movement(), 0, at(0), 30);
        d.dpi = Some(500);
        d.input(movement(), 1, at(0), 30);
        d.manual_dpi = Some(1000);
        d.input(movement(), 2, at(0), 30);
        d.input(Input::default(), 3, at(0), 30);
        assert!((d.total().meters - 0.0254 * 0.015).abs() < 1e-12);
        assert!(d.total().unscaled);
        assert!(d.total().relative);
    }

    #[test]
    fn two_replacements_today_preserve_each_day_and_prior_cycles() {
        let mut d = mouse();
        d.input(movement(), 0, at(0), 30);
        d.input(movement(), 2500, at(0) + 2500, 30);
        d.battery(Some(3), None, at(0), &[]);
        assert!(d.replace(Some(day()), at(0) + 3000));
        assert!(d.level.is_none());
        assert_eq!(d.cycle().active_ms, 0);
        d.input(movement(), 3500, at(0) + 3500, 30);
        d.input(movement(), 4000, at(0) + 4000, 30);
        assert_eq!(d.cycle().active_ms, 500);
        assert!(d.replace(None, at(0) + 4200));
        assert_eq!(d.installed, None);
        assert_eq!(d.cycle_start(), day());
        assert_eq!(d.cycle().active_ms, 0);
        assert_eq!(d.today(day()).active_ms, 3000);
        assert_eq!(d.replacements, 2);
        assert_eq!(d.history.days[&day()].segments.len(), 2);
    }

    #[test]
    fn backdating_only_attributes_observed_time() {
        let mut d = mouse();
        for i in [0, 1, 2] {
            d.input(movement(), i as u64 * 100_000, at(i), 30);
            d.input(movement(), i as u64 * 100_000 + 4000, at(i) + 4000, 30);
        }
        assert!(!d.replace(Some(date(at(4))), at(3)));
        assert!(d.replace(Some(date(at(-10))), at(3)));
        assert_eq!(d.cycle().active_ms, 12_000);
        assert!(d.incomplete);
        assert!(d.replace(Some(date(at(1))), at(3)));
        assert_eq!(d.cycle().active_ms, 8000);
        assert_eq!(d.total().active_ms, 12_000);
        assert!(!d.replace(Some(day()), at(3)));
    }

    #[test]
    fn only_real_readings_and_confirmations_change_battery_state() {
        let mut d = mouse();
        d.connect(true, at(0));
        let thresholds = [30, 10];
        assert_eq!(d.battery(Some(0), None, at(0), &thresholds), Some(10));
        assert_eq!(d.battery(None, None, at(1), &thresholds), None);
        assert_eq!(d.battery(Some(101), None, at(1), &thresholds), None);
        assert_eq!(d.measured, Some(at(0)));
        assert_eq!(d.level, Some(0));
        assert!(d.connected);
        d.battery(Some(100), None, at(2), &thresholds);
        assert_eq!(d.replacements, 0);
        assert_eq!(d.battery(Some(30), None, at(3), &thresholds), None);
        assert!(d.replace(Some(date(at(3))), at(3)));
        assert_eq!(d.battery(Some(20), None, at(4), &thresholds), Some(30));
        d.battery(None, Some("low".into()), at(5), &thresholds);
        assert_eq!(d.grade.as_deref(), Some("low"));
        assert_eq!(d.level, None);
    }

    #[test]
    fn stepped_discharge_rejects_outlier_then_stale_and_jump() {
        let mut d = mouse();
        for n in 0..=40 {
            let level = if n == 17 { 1 } else { 100 - n / 4 };
            d.battery(Some(level as u8), None, at(n), &[]);
            if n < 14 {
                assert_eq!(d.remaining_days(at(n)), None);
            }
        }
        assert_eq!(d.drain(7, at(40)), Some(2));
        assert_eq!(d.drain(30, at(40)), Some(8));
        assert_eq!(d.drain(41, at(40)), None);
        assert_eq!(d.remaining_days(at(40)), Some(360));
        assert_eq!(d.remaining_days(at(48)), None);
        d.battery(Some(100), None, at(49), &[]);
        assert_eq!(d.remaining_days(at(49)), None);
        assert_eq!(d.replacements, 0);
    }

    #[test]
    fn demo_uses_the_same_aggregates_and_estimator() {
        let state = State::demo(at(0));
        let d = &state.devices[&state.settings.primary];
        assert_eq!(d.level, Some(75));
        assert_eq!((day() - d.installed.unwrap()).num_days(), 126);
        assert_eq!(d.remaining_days(at(0)), Some(300));
        assert_eq!(d.cycle().active_ms, (384 * 60 + 42) * 60_000);
        assert_eq!(d.today(day()).active_ms, 138 * 60_000);
        assert_eq!(d.today(day()).clicks(), 1842);
    }
}
