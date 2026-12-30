use super::*;
use mousepulse::{
    hardware::{self, Reading, Source},
    model::Input,
};
use std::sync::mpsc::{channel, Receiver, Sender};

pub const RECEIVED: u32 = WM_APP + 2;
pub const RETRY: usize = 8;
enum ResultMessage {
    Inventory(u64, Option<Vec<Source>>),
    Sample(u64, String, Reading),
}
struct Link {
    source: Source,
    next_poll: u64,
}
impl Link {
    fn poll(&mut self, hwnd: HWND, t: u64, epoch: u64, tx: &Sender<ResultMessage>, d: &Device) {
        if t < self.next_poll {
            return;
        }
        self.next_poll = t + 600_000;
        if let Some(ch) = self.source.channel.clone() {
            let id = self.source.id.clone();
            let metadata = d.firmware.is_none();
            let target = hwnd as usize;
            let tx = tx.clone();
            std::thread::spawn(move || {
                let reading = ch.read(metadata);
                if tx.send(ResultMessage::Sample(epoch, id, reading)).is_ok() {
                    unsafe {
                        PostMessageW(target as HWND, RECEIVED, 0, 0);
                    }
                }
            });
        }
    }
}
pub struct Runtime {
    links: Vec<Link>,
    pub pending: std::collections::HashMap<usize, Device>,
    epoch: u64,
    scan: u64,
    rx: Receiver<ResultMessage>,
    tx: Sender<ResultMessage>,
    pub locked: bool,
    pub sleeping: bool,
    next_inventory: u64,
}
impl Default for Runtime {
    fn default() -> Self {
        let (tx, rx) = channel();
        Self {
            links: vec![],
            pending: Default::default(),
            epoch: 0,
            scan: 0,
            rx,
            tx,
            locked: false,
            sleeping: false,
            next_inventory: 0,
        }
    }
}
fn decode(m: RAWMOUSE) -> Option<Input> {
    let buttons = unsafe { m.Anonymous.Anonymous };
    let flags = u32::from(buttons.usButtonFlags);
    if m.lLastX == 0 && m.lLastY == 0 && flags == 0 {
        return None;
    }
    let mut event = Input {
        relative: (m.usFlags & MOUSE_MOVE_ABSOLUTE == 0).then_some((m.lLastX, m.lLastY)),
        ..Default::default()
    };
    for i in 0..5 {
        event.down |= (((flags >> (2 * i)) & 1) << i) as u8;
        event.up |= (((flags >> (2 * i + 1)) & 1) << i) as u8;
    }
    if flags & RI_MOUSE_WHEEL != 0 {
        event.wheel = i32::from(buttons.usButtonData as i16)
    }
    Some(event)
}
impl App {
    pub fn flush(&mut self, hwnd: HWND) {
        if !self.dirty {
            return;
        }
        if let Some(ref mut store) = self.store {
            if store.save(&self.state).is_err() {
                if !self.save_failed {
                    tray::alert(
                        hwnd,
                        if self.state.settings.lang == "en" {
                            "Cannot save history. Will retry."
                        } else {
                            "Не удалось записать историю. Повторим позже."
                        },
                    );
                    self.save_failed = true;
                }
                return;
            }
        }
        self.save_failed = false;
        self.dirty = false
    }
    pub fn invalidate_polls(&mut self) {
        self.runtime.epoch += 1;
        for pending in self.runtime.pending.values_mut() {
            pending.reset_series();
        }
        for l in &mut self.runtime.links {
            l.next_poll = 0
        }
    }
    pub fn reset(&mut self, hwnd: HWND) {
        self.invalidate_polls();
        self.state.reset_series();
        self.flush(hwnd);
    }
    pub fn scan(&mut self, hwnd: HWND) {
        unsafe {
            KillTimer(hwnd, RETRY);
        }
        if self.store.is_none() || self.runtime.sleeping || self.runtime.locked {
            return;
        }
        self.runtime.scan += 1;
        self.runtime.next_inventory = tick() + 600000;
        let scan = self.runtime.scan;
        let tx = self.runtime.tx.clone();
        let target = hwnd as usize;
        std::thread::spawn(move || {
            if tx
                .send(ResultMessage::Inventory(scan, hardware::discover()))
                .is_ok()
            {
                unsafe {
                    PostMessageW(target as HWND, RECEIVED, 0, 0);
                }
            }
        });
    }
    pub fn detach(&mut self, hwnd: HWND, handle: usize) {
        self.runtime.pending.remove(&handle);
        self.runtime.scan += 1;
        self.runtime.links.retain(|l| {
            if l.source.group != handle {
                return true;
            }
            if let Some(d) = self.state.devices.get_mut(&l.source.id) {
                d.connect(false, now());
                self.dirty = true
            }
            false
        });
        self.runtime.epoch += 1;
        self.flush(hwnd);
        self.icon(hwnd, false);
        if self.ui.visible {
            self.position(hwnd)
        }
    }
    fn reconcile(&mut self, hwnd: HWND, new: Vec<Source>) {
        let mut old = std::mem::take(&mut self.runtime.links);
        let recovering = old
            .iter()
            .find(|l| l.source.incomplete && l.source.id == self.state.settings.primary)
            .map(|l| l.source.group);
        let mut links = vec![];
        let now = now();
        let mut retry = false;
        for source in new {
            if source.incomplete {
                retry = true;
                if old
                    .iter()
                    .any(|l| l.source.group == source.group && !l.source.incomplete)
                {
                    for i in (0..old.len()).rev() {
                        if old[i].source.group == source.group {
                            links.push(old.swap_remove(i))
                        }
                    }
                    continue;
                }
            }
            let previous = old
                .iter()
                .position(|l| l.source.id == source.id)
                .map(|i| old.swap_remove(i));
            let d = self.state.devices.entry(source.id.clone()).or_default();
            let is_slot = source.handle == 0;
            let connection = if is_slot {
                catalog::SLOT_CONNECTION
            } else {
                source.transport
            };
            if d.connection != connection {
                d.reset_series()
            }
            d.name.clone_from(&source.name);
            d.connection = connection.into();
            d.shared = source.shared;
            d.battery_supported =
                source.channel.is_some() && (previous.is_none() || d.battery_supported);
            if !is_slot {
                d.connect(true, now)
            }
            let next_poll = previous.map(|p| p.next_poll).unwrap_or(0);
            links.push(Link { source, next_poll });
        }
        for l in old {
            if let Some(d) = self.state.devices.get_mut(&l.source.id) {
                // A changed attribution is not a confirmed physical removal.
                d.reset_series();
                d.connected = false;
            }
        }
        if retry {
            unsafe {
                SetTimer(hwnd, RETRY, 60000, None);
            }
        }
        let s = &mut self.state.settings;
        if let Some(found) = links
            .iter()
            .find(|l| Some(l.source.group) == recovering && !l.source.incomplete)
        {
            s.primary.clone_from(&found.source.id);
        } else if !self.state.devices.contains_key(&s.primary) && !links.is_empty() {
            s.primary.clone_from(&links[0].source.id);
        }
        self.runtime.links = links;
        let rt = &mut self.runtime;
        for l in &mut rt.links {
            let Some(pending) = rt.pending.get(&l.source.group) else {
                continue;
            };
            let Some(d) = self.state.devices.get(&l.source.id) else {
                continue;
            };
            if !s.paused
                && !rt.locked
                && !rt.sleeping
                && pending
                    .last_input
                    .is_some_and(|t| now.saturating_sub(t) < 5000)
            {
                l.poll(hwnd, tick(), rt.epoch, &rt.tx, d);
            }
        }
        for l in &rt.links {
            if let Some(pending) = rt.pending.remove(&l.source.handle) {
                if let Some(d) = self.state.devices.get_mut(&l.source.id) {
                    d.adopt_pending(pending)
                }
            }
        }
        self.dirty = true;
    }
    pub fn receive(&mut self, hwnd: HWND) {
        while let Ok(message) = self.runtime.rx.try_recv() {
            match message {
                ResultMessage::Inventory(scan, new) => {
                    if scan != self.runtime.scan {
                        continue;
                    }
                    if let Some(list) = new {
                        self.reconcile(hwnd, list)
                    } else {
                        unsafe {
                            SetTimer(hwnd, RETRY, 5000, None);
                        }
                    }
                }
                ResultMessage::Sample(epoch, id, r) => {
                    if epoch != self.runtime.epoch
                        || self.state.settings.paused
                        || !self.runtime.links.iter().any(|l| l.source.id == id)
                    {
                        continue;
                    }
                    let Some(d) = self.state.devices.get_mut(&id) else {
                        continue;
                    };
                    if r.unsupported {
                        d.battery_supported = false
                    }
                    if !r.unsupported && r.level.is_none() && r.grade.is_none() {
                        if let Some(l) = self.runtime.links.iter_mut().find(|l| l.source.id == id) {
                            // A partial response (e.g. DPI only) is not a battery reading.
                            l.next_poll = tick() + 60000;
                        }
                    }
                    if !r.responded {
                        continue;
                    }
                    let timestamp = now();
                    d.connect(true, timestamp);
                    if r.dpi.is_some() {
                        d.dpi = r.dpi
                    }
                    if r.firmware.is_some() {
                        d.firmware = r.firmware
                    }
                    d.rechargeable |= r.rechargeable;
                    if d.battery(
                        r.level,
                        r.grade.map(str::to_owned),
                        timestamp,
                        &self.state.settings.warnings,
                    )
                    .is_some()
                    {
                        let text = if self.state.settings.lang == "en" {
                            "Low battery"
                        } else {
                            "Низкий заряд"
                        };
                        tray::alert(
                            hwnd,
                            &format!("{text} · {} · {}%", d.name, d.level.unwrap_or_default()),
                        );
                    }
                    self.dirty = true;
                }
            }
        }
        self.icon(hwnd, false);
        if self.ui.visible {
            self.position(hwnd)
        }
    }
    pub fn input(&mut self, hwnd: HWND, raw: LPARAM) {
        let rt = &mut self.runtime;
        if self.state.settings.paused || rt.locked || rt.sleeping || self.store.is_none() {
            return;
        }
        let mut data = RAWINPUT::default();
        let mut bytes = size_of::<RAWINPUT>() as u32;
        let count = unsafe {
            GetRawInputData(
                raw as HRAWINPUT,
                RID_INPUT,
                (&mut data as *mut RAWINPUT).cast(),
                &mut bytes,
                size_of::<RAWINPUTHEADER>() as u32,
            )
        };
        if count == u32::MAX
            || count < size_of::<RAWINPUT>() as u32
            || data.header.dwType != RIM_TYPEMOUSE
            || data.header.hDevice.is_null()
        {
            return;
        }
        let Some(event) = decode(unsafe { data.data.mouse }) else {
            return;
        };
        let source = data.header.hDevice as usize;
        let t = tick();
        // Use the event's queue timestamp even when a paint or disk flush delayed dispatch.
        let lag = (t as u32).wrapping_sub(unsafe { GetMessageTime() } as u32);
        let lag = if lag > i32::MAX as u32 { 0 } else { lag };
        let time = t.saturating_sub(lag.into());
        let wall = now() - i64::from(lag);
        let mut matched = false;
        for l in rt.links.iter_mut().filter(|l| l.source.group == source) {
            let Some(d) = self.state.devices.get_mut(&l.source.id) else {
                continue;
            };
            if l.source.handle == source {
                matched = true;
                if d.last_input
                    .is_some_and(|last| wall.saturating_sub(last) >= 300_000)
                {
                    l.next_poll = 0;
                }
                d.input(event, time, wall, self.state.settings.idle_secs);
                self.dirty = true;
            }
            l.poll(hwnd, t, rt.epoch, &rt.tx, d);
        }
        if !matched {
            rt.pending.entry(source).or_default().input(
                event,
                time,
                wall,
                self.state.settings.idle_secs,
            );
        }
        if t >= rt.next_inventory {
            self.scan(hwnd)
        }
    }
}
#[test]
fn five_buttons_and_signed_scroll() {
    let mut m = RAWMOUSE::default();
    assert!(decode(m).is_none());
    m.Anonymous.Anonymous = RAWMOUSE_0_0 {
        usButtonFlags: 0x400 | 0x100 | 0x80 | 0x10 | 4 | 1,
        usButtonData: (-60i16) as u16,
    };
    let event = decode(m).unwrap();
    assert_eq!(event.down, 0b10111);
    assert_eq!(event.up, 8);
    assert_eq!(event.wheel, -60);
    m.usFlags = MOUSE_MOVE_ABSOLUTE;
    assert_eq!(decode(m).unwrap().relative, None);
}
