//! Stable metric IDs are persisted per device. UI indices never go to disk.
use crate::layout::{Icon, Item, MetricRow};
use crate::model::{Counts, Device};
use chrono::{DateTime, Local, NaiveDate};

pub const SLOT_CONNECTION: &str = "Logi Bolt • HID++";

fn tr<'a>(ru: bool, russian: &'a str, english: &'a str) -> &'a str {
    if ru {
        russian
    } else {
        english
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Category {
    Power,
    Activity,
    Buttons,
    Wheel,
    Movement,
    Hardware,
}

impl Category {
    fn title(self, ru: bool) -> &'static str {
        match self {
            Self::Power => tr(ru, "Питание", "Power"),
            Self::Activity => tr(ru, "Активность", "Activity"),
            Self::Buttons => tr(ru, "Кнопки", "Buttons"),
            Self::Wheel => tr(ru, "Колесо", "Wheel"),
            Self::Movement => tr(ru, "Движение", "Movement"),
            Self::Hardware => tr(ru, "Устройство", "Device"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Period {
    Today,
    Yesterday,
    Week,
    Month,
    Cycle,
    Total,
}

/// A measurement encodes its source, period and units. For example, all Travel
/// entries use calibrated metres, never a cursor displacement.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reading {
    Installed,
    Days,
    Remaining,
    Drain(u32),
    Measured,
    Changes,
    Active(Period),
    DailyAverage,
    Idle,
    Clicks(Period),
    Button(usize),
    HourlyAverage,
    WheelUp,
    WheelDown,
    WheelSteps(Period),
    Travel(Period),
    Dpi,
    Firmware,
    Connected,
    Reconnects,
}
use Period::*;
use Reading::*;

struct Metric {
    id: &'static str,
    source: Reading,
    ru: &'static str,
    en: &'static str,
    aliases: &'static str,
}

const fn metric(
    id: &'static str,
    source: Reading,
    ru: &'static str,
    en: &'static str,
    aliases: &'static str,
) -> Metric {
    Metric {
        id,
        source,
        ru,
        en,
        aliases,
    }
}

#[rustfmt::skip]
const METRICS:&[Metric] = &[
    metric("installed", Installed,"Дата замены","Replacement date","установка когда батарейка зарядка installed battery charge"),
    metric("days",Days,"На одной батарейке","On this battery","дни срок батарея зарядка с начала наблюдения days lifetime charge"),
    metric("remaining",Remaining,"Осталось примерно","Estimated time left","срок батарея прогноз заряд разряд сколько хватит battery forecast remaining"),
    metric("drain_week",Drain(7),"Расход за 7 дней","Drain over 7 days","разряд батарея заряд неделя проценты battery week"),
    metric("drain_month",Drain(30),"Расход за 30 дней","Drain over 30 days","разряд батарея заряд месяц проценты battery month"),
    metric("measured",Measured,"Последнее измерение","Last reading","заряд батарея когда измерен дата battery updated"),
    metric("changes",Changes,"Число замен","Replacements","батарейка зарядки battery changes"),
    metric("active_today",Active(Today),"Активность сегодня","Active today","время работа день часы time"),
    metric("active_yesterday",Active(Yesterday),"Активность вчера","Active yesterday","время работа часы time"),
    metric("active_week",Active(Week),"Активность за неделю","Active over 7 days","время часы 7 дней работа time week"),
    metric("active_month",Active(Month),"Активность за 30 дней","Active over 30 days","время часы месяц работа time month"),
    metric("active_cycle",Active(Cycle),"Активность с замены","Active since replacement","наработка батарея время часы зарядка time battery charge"),
    metric("active_total",Active(Total),"Активность за всё время","Total active time","наработка часы вся за период наблюдения lifetime"),
    metric("active_average",DailyAverage,"В среднем за день","Average active time per day","время средняя часы daily"),
    metric("idle",Idle,"Время без действий","Time since last action","простой когда последний ввод пауза idle input"),
    metric("clicks_today",Clicks(Today),"Кликов сегодня","Clicks today","нажатия щелчки день presses"),
    metric("clicks_week",Clicks(Week),"Кликов за 7 дней","Clicks over 7 days","нажатия щелчки неделя presses week"),
    metric("clicks_cycle",Clicks(Cycle),"Кликов с замены","Clicks since replacement","нажатия щелчки батарея зарядка presses charge battery"),
    metric("clicks_total",Clicks(Total),"Кликов за всё время","Total clicks","нажатия щелчки за период наблюдения lifetime presses"),
    metric("clicks_left",Button(0),"Левая сегодня","Left clicks today","лкм левая кнопка клики нажатия щелчки lmb"),
    metric("clicks_right",Button(1),"Правая сегодня","Right clicks today","пкм правая кнопка клики нажатия щелчки rmb"),
    metric("clicks_middle",Button(2),"Средняя сегодня","Middle clicks today","скм колесо средняя кнопка клики нажатия щелчки wheel mmb"),
    metric("clicks_x1",Button(3),"Боковая 1 сегодня","Side 1 clicks today","назад боковые кнопки клики нажатия щелчки back x1 xbutton1"),
    metric("clicks_x2",Button(4),"Боковая 2 сегодня","Side 2 clicks today","вперёд боковые кнопки клики нажатия щелчки forward x2 xbutton2"),
    metric("clicks_hour",HourlyAverage,"Кликов за активный час","Clicks per active hour","среднее темп нажатия щелчки rate average"),
    metric("wheel_up",WheelUp,"Вверх сегодня","Scroll up today","прокрутка скролл шаги"),
    metric("wheel_down",WheelDown,"Вниз сегодня","Scroll down today","прокрутка скролл шаги"),
    metric("wheel_today",WheelSteps(Today),"Прокрутка сегодня","Scroll steps today","скролл всего шаги"),
    metric("wheel_week",WheelSteps(Week),"Прокрутка за 7 дней","Scroll over 7 days","скролл неделя шаги week"),
    metric("wheel_cycle",WheelSteps(Cycle),"Прокрутка с замены","Scroll since replacement","скролл батарея зарядка шаги battery charge"),
    metric("distance_today",Travel(Today),"Пробег сегодня","Distance today","путь расстояние метры километры dpi travel"),
    metric("distance_week",Travel(Week),"Пробег за 7 дней","Distance over 7 days","путь расстояние метры километры неделя dpi week travel"),
    metric("distance_cycle",Travel(Cycle),"Пробег с замены","Distance since replacement","путь расстояние метры километры батарея зарядка dpi battery travel"),
    metric("distance_total",Travel(Total),"Пробег за всё время","Total distance","путь расстояние метры километры dpi travel lifetime"),
    metric("dpi",Dpi,"Чувствительность (DPI)","Sensitivity (DPI)","точность калибровка разрешение дпи cpi calibration"),
    metric("firmware",Firmware,"Версия прошивки","Firmware version","по версия встроенного программного обеспечения software"),
    metric("connected",Connected,"Последнее подключение","Last connection","дата связь время connected paired"),
    metric("reconnects",Reconnects,"Переподключений сегодня","Reconnects today","обрывы связь соединения connection drops"),
];

impl Metric {
    fn category(&self) -> Category {
        match self.source {
            Installed | Days | Remaining | Drain(_) | Measured | Changes => Category::Power,
            Active(_) | DailyAverage | Idle => Category::Activity,
            Clicks(_) | Button(_) | HourlyAverage => Category::Buttons,
            WheelUp | WheelDown | WheelSteps(_) => Category::Wheel,
            Travel(_) => Category::Movement,
            Dpi | Firmware | Connected | Reconnects => Category::Hardware,
        }
    }

    fn icon(&self) -> Icon {
        match self.source {
            Days | Installed => Icon::Calendar,
            Remaining => Icon::Hourglass,
            Drain(_) | Changes | Measured => Icon::Battery,
            Active(Cycle) => Icon::History,
            Active(_) | DailyAverage => Icon::Timer,
            Idle | Connected => Icon::Clock,
            Clicks(_) | HourlyAverage | Button(_) => Icon::Click,
            WheelUp | WheelDown | WheelSteps(_) => Icon::Scroll,
            Travel(_) => Icon::Distance,
            Dpi | Firmware | Reconnects => Icon::Device,
        }
    }

    fn on_cycle(&self) -> bool {
        matches!(
            self.source,
            Active(Cycle) | WheelSteps(Cycle) | Travel(Cycle) | Clicks(Cycle)
        )
    }

    fn name(&self, d: &Device, ru: bool, compact: bool) -> &'static str {
        if d.installed.is_none() {
            match self.source {
                Days => return tr(ru, "С начала наблюдения", "Since tracking began"),
                Active(Cycle) => return tr(ru, "Активность с начала", "Active since start"),
                Clicks(Cycle) => return tr(ru, "Кликов с начала", "Clicks since start"),
                WheelSteps(Cycle) => return tr(ru, "Прокрутка с начала", "Scroll since start"),
                Travel(Cycle) => return tr(ru, "Пробег с начала", "Distance since start"),
                _ => (),
            }
        }
        if d.rechargeable {
            match self.source {
                Installed => return tr(ru, "Дата зарядки", "Last charge date"),
                Days => return tr(ru, "С последней зарядки", "Since charge"),
                Changes => return tr(ru, "Число зарядок", "Confirmed charges"),
                Active(Cycle) => return tr(ru, "Активность с зарядки", "Active since charge"),
                Clicks(Cycle) => return tr(ru, "Кликов с зарядки", "Clicks since charge"),
                WheelSteps(Cycle) => return tr(ru, "Прокрутка с зарядки", "Scroll since charge"),
                Travel(Cycle) => return tr(ru, "Пробег с зарядки", "Distance since charge"),
                _ => (),
            }
        }
        match (compact, self.source) {
            (true, Days) => tr(ru, "На батарейке", "On battery"),
            (true, Remaining) => tr(ru, "Осталось ≈", "Left ≈"),
            _ => tr(ru, self.ru, self.en),
        }
    }

    fn unavailable(&self, d: &Device, ru: bool) -> Option<&'static str> {
        if d.connection == SLOT_CONNECTION
            && !matches!(self.category(), Category::Power | Category::Hardware)
        {
            return Some(tr(ru, "Общий ввод приёмника", "Shared input"));
        }
        if d.shared
            && (self.on_cycle()
                || self.category() == Category::Power
                || self.source == Dpi
                || matches!(self.source, Travel(_)))
        {
            return Some(tr(ru, "Общий приёмник", "Shared receiver"));
        }
        if !d.battery_supported && self.category() == Category::Power && self.source != Days {
            return Some(tr(ru, "Нет данных о питании", "No battery data"));
        }
        if d.grade.is_some() && d.level.is_none() && matches!(self.source, Remaining | Drain(_)) {
            return Some(tr(ru, "Нет процентов", "No percentage"));
        }
        if self.source == Firmware && d.firmware.is_none() && !d.connection.starts_with("Logi Bolt")
        {
            return Some(tr(ru, "Нет версии", "Not reported"));
        }
        None
    }

    fn matches(&self, d: &Device, query: &str) -> bool {
        if query.is_empty() {
            return true;
        }
        let words = normalize(&format!(
            "{} {} {} {} {} {} {} {}",
            self.name(d, true, false),
            self.name(d, false, false),
            self.ru,
            self.en,
            self.category().title(true),
            self.category().title(false),
            self.id,
            self.aliases
        ));
        query.split_whitespace().all(|word| words.contains(word))
    }
}

fn normalize(s: &str) -> String {
    s.to_lowercase().replace('ё', "е")
}

fn selected(d: &Device, hover: bool) -> &[String] {
    if hover {
        &d.hover
    } else {
        &d.panel
    }
}

fn selected_mut(d: &mut Device, hover: bool) -> &mut Vec<String> {
    if hover {
        &mut d.hover
    } else {
        &mut d.panel
    }
}

fn visible(d: &Device, hover: bool) -> impl Iterator<Item = (usize, &'static Metric)> + '_ {
    selected(d, hover).iter().filter_map(|id| {
        METRICS
            .iter()
            .enumerate()
            .find(|(_, m)| m.id == id && m.unavailable(d, false).is_none())
    })
}

pub fn selected_count(d: &Device, hover: bool) -> usize {
    visible(d, hover).count()
}

/// Stable catalogue indices are used for hit targets, even in a filtered list.
pub fn list(d: &Device, hover: bool, ru: bool, query: &str) -> Vec<Item> {
    let mut items = Vec::new();
    let query = normalize(query.trim());
    let mut shown = [false; METRICS.len()];
    let entry = |index: usize, m: &Metric, checked: bool| Item::Metric {
        index,
        name: m.name(d, ru, false).into(),
        checked,
        disabled: m.unavailable(d, ru).map(str::to_owned),
    };
    for (index, m) in visible(d, hover) {
        shown[index] = true;
        if !m.matches(d, &query) {
            continue;
        }
        if items.is_empty() {
            items.push(Item::Group(tr(ru, "Выбранные", "Selected").into()));
        }
        items.push(entry(index, m, true));
    }
    let mut previous = None;
    for (index, m) in METRICS.iter().enumerate() {
        if shown[index] || !m.matches(d, &query) {
            continue;
        }
        let category = m.category();
        if previous != Some(category) {
            items.push(Item::Group(category.title(ru).into()));
            previous = Some(category);
        }
        items.push(entry(index, m, false));
    }
    if items.is_empty() {
        items.push(Item::Group(
            tr(ru, "Ничего не найдено", "No matching metrics").into(),
        ));
    }
    items
}

pub fn toggle(d: &mut Device, hover: bool, index: usize) {
    let Some(m) = METRICS.get(index) else {
        return;
    };
    if m.unavailable(d, false).is_some() {
        return;
    }
    let ids = selected_mut(d, hover);
    if let Some(at) = ids.iter().position(|id| id == m.id) {
        ids.remove(at);
    } else {
        ids.push(m.id.into());
    }
}

pub fn reorder(d: &mut Device, hover: bool, from: usize, to: usize) {
    let position = |index| {
        let (_, m) = visible(d, hover).find(|(i, _)| *i == index)?;
        selected(d, hover).iter().position(|id| id == m.id)
    };
    if let (Some(a), Some(b)) = (position(from), position(to)) {
        let ids = selected_mut(d, hover);
        let moved = ids.remove(a);
        ids.insert(b, moved);
    }
}

pub fn shift(d: &mut Device, hover: bool, index: usize, offset: isize) {
    let target = visible(d, hover)
        .position(|(i, _)| i == index)
        .and_then(|p| p.checked_add_signed(offset))
        .and_then(|p| visible(d, hover).nth(p));
    if let Some((to, _)) = target {
        reorder(d, hover, index, to);
    }
}

pub fn level(d: &Device, ru: bool) -> String {
    if let Some(percent) = d.level {
        return format!("{percent}%");
    }
    match d.grade.as_deref() {
        Some("full") => tr(ru, "Полный", "Full"),
        Some("good") => tr(ru, "Хороший", "Good"),
        Some("low") => tr(ru, "Низкий", "Low"),
        Some("critical") => tr(ru, "Критический", "Critical"),
        _ => "—",
    }
    .into()
}

fn plural(n: u64, one: &'static str, few: &'static str, many: &'static str) -> &'static str {
    match (n % 10, n % 100) {
        (_, 11..=14) => many,
        (1, _) => one,
        (2..=4, _) => few,
        _ => many,
    }
}
fn days(n: u64, ru: bool) -> String {
    let unit = if ru {
        plural(n, "день", "дня", "дней")
    } else if n == 1 {
        "day"
    } else {
        "days"
    };
    format!("{n} {unit}")
}
fn click_unit(n: u64, ru: bool) -> &'static str {
    if ru {
        plural(n, "клик", "клика", "кликов")
    } else if n == 1 {
        "click"
    } else {
        "clicks"
    }
}
fn integer(n: u64, ru: bool) -> String {
    let mut digits = n.to_string();
    for i in (1..digits.len()).rev().skip(2).step_by(3) {
        digits.insert(i, if ru { ' ' } else { ',' });
    }
    digits
}
fn duration(ms: u64, ru: bool) -> String {
    let h = ms / 3_600_000;
    let m = ms / 60_000 % 60;
    let min = tr(ru, "мин", "min");
    if h == 0 {
        format!("{m} {min}")
    } else {
        format!("{} {} {m} {min}", integer(h, ru), tr(ru, "ч", "h"))
    }
}
fn age(ms: i64, ru: bool) -> String {
    let s = ms.max(0) / 1000;
    let (n, unit) = match s {
        0..60 => (s, tr(ru, "с", "s")),
        60..3600 => (s / 60, tr(ru, "мин", "min")),
        3600..86400 => (s / 3600, tr(ru, "ч", "h")),
        _ => (s / 86400, tr(ru, "дн.", "d")),
    };
    format!("{n} {unit}")
}

pub fn connection(d: &Device, ru: bool, now: i64) -> String {
    let mut status = if !d.connected {
        tr(ru, "Нет связи", "Offline")
    } else if d.shared {
        tr(ru, "Общий приёмник", "Shared receiver")
    } else if d.connection == SLOT_CONNECTION {
        "Logi Bolt"
    } else {
        d.connection.as_str()
    }
    .to_owned();
    if let Some(elapsed) = d
        .measured
        .map(|t| now.saturating_sub(t))
        .filter(|&t| !d.connected || t >= 15 * 60 * 1000)
    {
        status.push_str(&format!(
            " · {} {}",
            age(elapsed, ru),
            tr(ru, "назад", "ago")
        ));
    }
    status
}

fn timestamp(t: Option<i64>, ru: bool) -> String {
    t.and_then(DateTime::from_timestamp_millis)
        .map(|t| {
            t.with_timezone(&Local)
                .format(tr(ru, "%d.%m.%Y %H:%M", "%Y-%m-%d %H:%M"))
                .to_string()
        })
        .unwrap_or_else(|| tr(ru, "Нет данных", "No data").to_owned())
}

fn distance(c: Counts, d: &Device, ru: bool) -> String {
    if !c.relative && !d.relative {
        return tr(ru, "Нет относит. данных", "No relative input").into();
    }
    if c.meters <= 0.0 && (d.effective_dpi().is_none() || c.unscaled) {
        return tr(ru, "Нужна калибровка DPI", "Calibrate DPI").into();
    }
    let (value, unit) = if c.meters < 1000.0 {
        (format!("{:.1}", c.meters), tr(ru, "м", "m"))
    } else {
        (format!("{:.2}", c.meters / 1000.0), tr(ru, "км", "km"))
    };
    let value = if ru { value.replace('.', ",") } else { value };
    let approx = if c.unscaled { "≥" } else { "≈" };
    format!("{approx} {value} {unit}")
}

/// Use one wall-clock sample for every row, including on a date boundary.
struct Snapshot<'a> {
    d: &'a Device,
    ru: bool,
    now: i64,
    today: NaiveDate,
    // Long histories are summed at most once per selected period on this view.
    cached: [std::cell::OnceCell<Counts>; Total as usize + 1],
}

impl<'a> Snapshot<'a> {
    fn new(d: &'a Device, ru: bool, now: i64) -> Self {
        let today = DateTime::from_timestamp_millis(now)
            .map(|t| t.with_timezone(&Local).date_naive())
            .unwrap_or(d.since);
        Self {
            d,
            ru,
            now,
            today,
            cached: Default::default(),
        }
    }
    fn counts(&self, period: Period) -> Counts {
        *self.cached[period as usize].get_or_init(|| match period {
            Today => self.d.today(self.today),
            Yesterday => self.d.today(self.today.pred_opt().unwrap_or(self.today)),
            Week => self.d.range(self.today, 7),
            Month => self.d.range(self.today, 30),
            Cycle => self.d.cycle(),
            Total => self.d.total(),
        })
    }
    fn value(&self, m: &Metric) -> String {
        let Self {
            d, ru, now, today, ..
        } = *self;
        let waiting = || tr(ru, "Сбор данных", "Collecting data").to_owned();
        let result = match m.source {
            Installed => d
                .installed
                .map(|date| date.format(tr(ru, "%d.%m.%Y", "%Y-%m-%d")).to_string())
                .unwrap_or_else(|| tr(ru, "Не указана", "Not set").into()),
            Days => days((today - d.cycle_start()).num_days().max(0) as u64, ru),
            Remaining => match d.remaining_days(now) {
                Some(n) if n >= 60 => format!(
                    "{} {}",
                    (f64::from(n) / 30.4375).round() as u32,
                    tr(ru, "мес.", "mo")
                ),
                Some(n) => days(u64::from(n), ru),
                None => waiting(),
            },
            Drain(n) => d
                .drain(n, now)
                .map(|delta| format!("{delta} {}", tr(ru, "п. п.", "pp")))
                .unwrap_or_else(waiting),
            Measured => timestamp(d.measured, ru),
            Changes => integer(d.replacements.into(), ru),
            Active(p) => duration(self.counts(p).active_ms, ru),
            DailyAverage => duration(
                self.counts(Total).active_ms / ((today - d.since).num_days().max(0) as u64 + 1),
                ru,
            ),
            Idle => d
                .last_input
                .map(|t| age(now.saturating_sub(t), ru))
                .unwrap_or_else(|| tr(ru, "Нет действий", "No input").into()),
            Clicks(p) => integer(self.counts(p).clicks(), ru),
            Button(i) => integer(self.counts(Today).clicks[i], ru),
            HourlyAverage => {
                let c = self.counts(Total);
                if c.active_ms == 0 {
                    waiting()
                } else {
                    integer(
                        (c.clicks() as f64 * 3_600_000.0 / c.active_ms as f64).round() as u64,
                        ru,
                    )
                }
            }
            WheelUp => integer(self.counts(Today).up, ru),
            WheelDown => integer(self.counts(Today).down, ru),
            WheelSteps(p) => {
                let c = self.counts(p);
                integer(c.up + c.down, ru)
            }
            Travel(p) => distance(self.counts(p), d, ru),
            Dpi => d
                .effective_dpi()
                .map(|v| {
                    if d.manual_dpi.is_some() {
                        format!("{v} {}", tr(ru, "вручную", "manual"))
                    } else {
                        v.to_string()
                    }
                })
                .unwrap_or_else(|| tr(ru, "Не задан", "Not set").into()),
            Firmware => d
                .firmware
                .clone()
                .unwrap_or_else(|| tr(ru, "Нет данных", "No data").into()),
            Connected => timestamp(d.last_connect, ru),
            Reconnects => integer(self.counts(Today).reconnects.into(), ru),
        };
        if d.incomplete && m.on_cycle() && !matches!(m.source, Travel(_)) {
            format!("≥ {result}")
        } else {
            result
        }
    }
}

pub fn panel(d: &Device, ru: bool, now: i64) -> Vec<MetricRow> {
    let state = Snapshot::new(d, ru, now);
    let mut previous = None;
    visible(d, false)
        .map(|(_, m)| {
            let power = m.category() == Category::Power;
            let divider = previous.replace(power).is_some_and(|prev| prev != power);
            MetricRow {
                name: m.name(d, ru, false).into(),
                value: state.value(m),
                icon: m.icon(),
                divider,
            }
        })
        .collect()
}

/// Coalesce only neighbouring today metrics. Moving either one away keeps
/// every intervening item in the order chosen by the user.
pub fn tooltip(d: &Device, ru: bool, now: i64) -> Vec<String> {
    let state = Snapshot::new(d, ru, now);
    let mut rows = visible(d, true).peekable();
    let mut lines = Vec::new();
    if let Some(elapsed) = d
        .measured
        .map(|t| now.saturating_sub(t))
        .filter(|&t| d.connected && t >= 15 * 60 * 1000)
    {
        lines.push(format!(
            "{} {} {}",
            tr(ru, "Измерено", "Measured"),
            age(elapsed, ru),
            tr(ru, "назад", "ago")
        ));
    }
    while let Some((_, m)) = rows.next() {
        if let Some((_, next)) = rows.peek() {
            if matches!(
                (m.source, next.source),
                (Active(Today), Clicks(Today)) | (Clicks(Today), Active(Today))
            ) {
                let today = state.counts(Today);
                let clicks = today.clicks();
                let time = duration(today.active_ms, ru);
                let number = format!("{} {}", integer(clicks, ru), click_unit(clicks, ru));
                let (a, b) = if m.source == Active(Today) {
                    (time, number)
                } else {
                    (number, time)
                };
                lines.push(format!("{} {a} · {b}", tr(ru, "Сегодня", "Today")));
                rows.next();
                continue;
            }
        }
        lines.push(format!("{} {}", m.name(d, ru, true), state.value(m)));
    }
    lines
}

pub fn defaults() -> Vec<String> {
    [
        "days",
        "remaining",
        "active_cycle",
        "active_today",
        "clicks_today",
    ]
    .map(str::to_owned)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{model::State, storage::Store};
    use std::{collections::HashSet, path::Path};

    const NOW: i64 = 1_790_000_000_000;

    fn demo() -> Device {
        State::demo(NOW).devices.remove("demo").unwrap()
    }

    fn index(source: Reading) -> usize {
        METRICS.iter().position(|m| m.source == source).unwrap()
    }

    #[test]
    fn demo_matches_panel_and_tooltip() {
        let d = demo();
        assert_eq!(level(&d, true), "75%");
        let rows = panel(&d, true, NOW);
        assert_eq!(
            rows.iter().map(|r| r.value.as_str()).collect::<Vec<_>>(),
            ["126 дней", "10 мес.", "384 ч 42 мин", "2 ч 18 мин", "1 842"]
        );
        assert!(rows[2].divider);
        assert_eq!(rows.iter().filter(|r| r.divider).count(), 1);
        assert_eq!(
            tooltip(&d, true, NOW),
            [
                "На батарейке 126 дней",
                "Осталось ≈ 10 мес.",
                "Активность с замены 384 ч 42 мин",
                "Сегодня 2 ч 18 мин · 1 842 клика"
            ]
        );
        assert_eq!(
            tooltip(&d, false, NOW).last().unwrap(),
            "Today 2 h 18 min · 1,842 clicks"
        );
    }

    #[test]
    fn registry_ids_are_unique_and_all_orders_are_preserved() {
        let mut d = demo();
        let ids = METRICS.iter().map(|m| m.id).collect::<HashSet<_>>();
        assert_eq!(ids.len(), 38);
        assert_eq!(METRICS.len(), ids.len());
        for len in [0, 5, 12, 38] {
            d.panel = METRICS
                .iter()
                .rev()
                .take(len)
                .map(|m| m.id.into())
                .collect();
            let items = list(&d, false, false, "");
            let checked = items
                .iter()
                .filter_map(|i| match i {
                    Item::Metric {
                        index,
                        checked: true,
                        ..
                    } => Some(METRICS[*index].id),
                    _ => None,
                })
                .collect::<Vec<_>>();
            assert_eq!(checked, d.panel);
            assert_eq!(selected_count(&d, false), len);
            for ru in [true, false] {
                let rows = panel(&d, ru, NOW);
                assert_eq!(rows.len(), len);
                assert!(rows
                    .iter()
                    .all(|r| !r.name.is_empty() && !r.value.is_empty()));
            }
        }
    }

    #[test]
    fn independent_order_and_hidden_cycle_survive_reload() {
        let mut state = State::demo(NOW);
        let d = state.devices.get_mut("demo").unwrap();
        let cycle = index(Active(Cycle));
        let clicks = index(Clicks(Today));
        toggle(d, false, cycle);
        reorder(d, false, clicks, index(Days));
        assert_eq!(d.panel[0], "clicks_today");
        assert_eq!(d.hover, defaults());
        shift(d, true, clicks, -1);
        assert_eq!(
            tooltip(d, true, NOW).last().unwrap(),
            "Сегодня 1 842 клика · 2 ч 18 мин"
        );
        shift(d, true, clicks, -1);
        let hover = tooltip(d, true, NOW);
        assert_eq!(hover.len(), 5);
        let mut store = Store::open(Path::new(":memory:")).unwrap();
        store.save(&state).unwrap();
        let mut restored = store.load().unwrap().devices.remove("demo").unwrap();
        assert_eq!(restored.panel[0], "clicks_today");
        assert_eq!(restored.panel.len(), 4);
        toggle(&mut restored, false, cycle);
        assert_eq!(
            panel(&restored, true, NOW).last().unwrap().value,
            "384 ч 42 мин"
        );
        restored.panel = defaults();
        assert_eq!(tooltip(&restored, true, NOW), hover);
    }

    #[test]
    fn localized_search_and_availability() {
        let mut d = Device {
            connection: "Bluetooth LE".into(),
            ..Device::default()
        };
        let find = |q| {
            list(&d, false, true, q)
                .into_iter()
                .find(|item| matches!(item, Item::Metric { .. }))
        };
        assert!(matches!(find("ВПЕРЕД"),Some(Item::Metric{index:i,..}) if i==index(Button(4))));
        assert!(matches!(find("ЛКМ"),Some(Item::Metric{index:i,..}) if i==index(Button(0))));
        assert!(matches!(
            find("forecast"),
            Some(Item::Metric {
                disabled: Some(_),
                ..
            })
        ));
        assert_eq!(selected_count(&d, false), 4);
        d.panel = vec!["distance_today".into()];
        d.relative = true;
        assert!(panel(&d, true, NOW)[0].value.contains("DPI"));
        d.connection = SLOT_CONNECTION.into();
        d.battery_supported = true;
        d.panel = defaults();
        assert_eq!(selected_count(&d, false), 2);
        d.connection = "Logi Bolt".into();
        d.shared = true;
        assert_eq!(selected_count(&d, false), 2);
        assert!(visible(&d, false).all(|(_, m)| !m.on_cycle()));
    }

    #[test]
    fn battery_states_and_long_durations() {
        let mut d = demo();
        for n in [0, 100] {
            d.level = Some(n);
            assert_eq!(level(&d, true), format!("{n}%"));
        }
        d.level = None;
        d.grade = Some("low".into());
        d.rechargeable = true;
        assert_eq!(level(&d, true), "Низкий");
        assert_eq!(selected_count(&d, false), 4);
        assert_eq!(panel(&d, true, NOW)[1].name, "Активность с зарядки");
        assert_eq!(
            connection(&d, false, NOW + 3_600_000),
            "Logi Bolt · 1 h ago"
        );
        d.connected = false;
        assert_eq!(
            connection(&d, true, NOW + 3_600_000),
            "Нет связи · 1 ч назад"
        );
        assert_eq!(
            duration(3_600_000 * 1234 + 20 * 60_000, true),
            "1 234 ч 20 мин"
        );
        assert_eq!(days(111, true), "111 дней");
        assert_eq!(days(21, true), "21 день");
        assert_eq!(integer(1_000_000, false), "1,000,000");
    }
}
