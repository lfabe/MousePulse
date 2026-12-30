//! Only receiver-info reads, feature lookup and getters. No event subscriptions,
//! pairing, diversion, configuration or DPI writes. Handles are shared with Options+.
use super::*;
use std::time::{Duration, Instant};
use windows_sys::Win32::System::{Threading::*, IO::*};

const CLIENT: u8 = 0x0d;
type Frame = [u8; 20];
#[derive(Clone)]
pub struct Pair {
    pub number: u8,
    pub key: String,
    pub name: String,
}
pub struct Receiver([File; 2]);

// Each operation has its own event. All overlapped buffers live at fixed
// addresses until either completion or cancellation has been acknowledged.
struct Transfer<'a> {
    file: &'a File,
    event: File,
    ov: Box<OVERLAPPED>,
    data: Box<Frame>,
    pending: bool,
}
impl Drop for Transfer<'_> {
    fn drop(&mut self) {
        if self.pending {
            unsafe {
                CancelIoEx(self.file.0, &*self.ov);
                GetOverlappedResult(self.file.0, &*self.ov, &mut 0, 1);
            }
        }
    }
}
impl<'a> Transfer<'a> {
    fn start(file: &'a File, size: u32, data: Option<Frame>) -> Option<Self> {
        unsafe {
            let h = CreateEventW(null(), 1, 0, null());
            if h.is_null() {
                return None;
            }
            let mut tr = Self {
                file,
                event: File(h),
                ov: Box::new(OVERLAPPED {
                    hEvent: h,
                    ..Default::default()
                }),
                data: Box::new(data.unwrap_or_default()),
                pending: false,
            };
            let ok = if data.is_some() {
                WriteFile(file.0, tr.data.as_ptr(), size, null_mut(), &mut *tr.ov)
            } else {
                ReadFile(file.0, tr.data.as_mut_ptr(), size, null_mut(), &mut *tr.ov)
            };
            if ok == 0 && GetLastError() != ERROR_IO_PENDING {
                return None;
            }
            tr.pending = true;
            Some(tr)
        }
    }
    fn finish(&mut self, ms: u32) -> Option<u32> {
        let mut n = 0;
        if unsafe { GetOverlappedResultEx(self.file.0, &*self.ov, &mut n, ms, 0) } == 0 {
            return None;
        }
        self.pending = false;
        Some(n)
    }
}

#[derive(Debug, PartialEq)]
enum Reply {
    Data([u8; 16]),
    Error(u8),
    Other,
}
fn parse(req: &Frame, buf: &Frame, n: u32) -> Reply {
    if !matches!((buf[0], n), (0x10, 7) | (0x11, 20)) || buf[1] != req[1] {
        return Reply::Other;
    }
    if matches!(buf[2], 0x8f | 0xff) && buf[3..5] == req[2..4] {
        return Reply::Error(buf[5]);
    }
    if req[2..4] != buf[2..4] || (req[1] == 255 && (req[4] != buf[4] || n != 20)) {
        return Reply::Other;
    }
    let mut d = [0; 16];
    d[..n as usize - 4].copy_from_slice(&buf[4..n as usize]);
    Reply::Data(d)
}
impl Receiver {
    pub fn open(paths: &[String; 2]) -> Option<Self> {
        let open = |i: usize| {
            let f = File::open(
                &paths[i],
                GENERIC_READ | GENERIC_WRITE,
                FILE_FLAG_OVERLAPPED,
            )?;
            let mut prep = 0;
            let mut caps = HIDP_CAPS::default();
            unsafe {
                if !HidD_GetPreparsedData(f.0, &mut prep) {
                    return None;
                }
                let status = HidP_GetCaps(prep, &mut caps);
                HidD_FreePreparsedData(prep);
                let len = [7, 20][i];
                (status >= 0
                    && caps.UsagePage == 0xff00
                    && caps.Usage == i as u16 + 1
                    && caps.OutputReportByteLength == len
                    && caps.InputReportByteLength == len)
                    .then_some(f)
            }
        };
        Some(Self([open(0)?, open(1)?]))
    }
    fn request(&self, header: [u8; 7]) -> Option<Reply> {
        let mut req = [0; 20];
        req[..7].copy_from_slice(&header);
        let idx = usize::from(header[0] == 0x11);
        let read = |i: usize| Transfer::start(&self.0[i], [7, 20][i], None);
        let mut io = [read(0)?, read(1)?];
        let mut send = Transfer::start(&self.0[idx], [7, 20][idx], Some(req))?;
        if send.finish(200)? != [7, 20][idx] {
            return None;
        }
        let end = Instant::now() + Duration::from_millis(if header[1] == 255 { 350 } else { 1100 });
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            let events = [io[0].event.0, io[1].event.0];
            let i =
                unsafe { WaitForMultipleObjects(2, events.as_ptr(), 0, left.as_millis() as u32) }
                    as usize;
            let tr = io.get_mut(i)?;
            let n = tr.finish(0)?;
            let reply = parse(&req, &tr.data, n);
            if reply != Reply::Other {
                return Some(reply);
            }
            io[i] = read(i)?;
        }
        None
    }
    pub fn pairs(&self) -> Option<Vec<Pair>> {
        let mut pairs = Vec::new();
        for number in 1..=6 {
            let d = match self.request([0x10, 255, 0x83, 0xb5, 0x50 + number, 0, 0])? {
                Reply::Data(d) => d,
                Reply::Error(2 | 3 | 8) => continue,
                _ => return None,
            };
            if !matches!(d[1] & 15, 2 | 8 | 9) {
                continue;
            }
            let wpid = u16::from_le_bytes([d[2], d[3]]);
            let key = format!("bolt:{wpid:04x}:{}", fingerprint(&d[4..8]));
            let name = if wpid == 0xb02a {
                "Logitech M650 L".to_owned()
            } else if let Some(Reply::Data(r)) =
                self.request([0x10, 255, 0x83, 0xb5, 0x60 + number, 1, 0])
            {
                String::from_utf8_lossy(&r[3..3 + usize::from(r[2]).min(13)])
                    .trim_matches(char::is_control)
                    .to_owned()
            } else {
                format!("Logitech {wpid:04X}")
            };
            pairs.push(Pair { number, key, name });
        }
        Some(pairs)
    }
    /// Optional console check. Function 2 reads the reporting flags and
    /// target of the Back and Forward controls. Never used by the tray.
    pub fn side_buttons(&self, slot: u8) -> Option<[[u8; 6]; 2]> {
        let Reply::Data(root) = self.request([0x10, slot, 0, CLIENT, 0x1b, 0x04, 0])? else {
            return None;
        };
        if root[0] == 0 {
            return None;
        }
        let read = |cid| {
            let Reply::Data(d) = self.request([0x10, slot, root[0], 0x20 | CLIENT, 0, cid, 0])?
            else {
                return None;
            };
            if d[..2] != [0, cid] {
                return None;
            }
            d[..6].try_into().ok()
        };
        Some([read(0x53)?, read(0x56)?])
    }
    pub fn sample(&self, slot: u8, metadata: bool) -> Reading {
        let get = |index, func: u8, x, y| {
            let req = [0x10, slot, index, (func << 4) | CLIENT, x, y, 0];
            match self.request(req) {
                Some(Reply::Data(d)) => Some(d),
                _ => None,
            }
        };
        let feature = |id: u16| get(0, 0, (id >> 8) as u8, id as u8).map(|d| d[0]);
        let mut result = Reading::default();
        let Some(index) = feature(0x1004) else {
            return result;
        };
        result.responded = true;
        if index != 0 {
            let caps = get(index, 0, 0, 0);
            if let Some(d) = get(index, 1, 0, 0) {
                result = unified(caps, d)
            }
        } else if let Some(idx) = feature(0x1000) {
            if idx == 0 {
                result.unsupported = true
            } else if let Some(d) = get(idx, 0, 0, 0) {
                result.level = (d[0] <= 100).then_some(d[0]);
                result.rechargeable = matches!(d[2], 1..=4);
            }
        }
        if let Some(idx) = feature(0x2201).filter(|v| *v != 0) {
            if let Some(d) = get(idx, 2, 0, 0) {
                let dpi = u16::from_be_bytes([d[1], d[2]]);
                result.dpi = (dpi != 0).then_some(u32::from(dpi));
            }
        }
        if metadata {
            if let Some(idx) = feature(3).filter(|v| *v != 0) {
                if let Some(info) = get(idx, 0, 0, 0) {
                    for entity in 0..info[0].min(8) {
                        if let Some(d) = get(idx, 1, entity, 0) {
                            if d[0] & 15 == 0 {
                                result.firmware = Some(format!(
                                    "{} {:02X}.{:02X}.{:04X}",
                                    String::from_utf8_lossy(&d[1..4]),
                                    d[4],
                                    d[5],
                                    u16::from_be_bytes([d[6], d[7]])
                                ));
                                break;
                            }
                        }
                    }
                }
            }
        }
        result
    }
}
fn unified(caps: Option<[u8; 16]>, status: [u8; 16]) -> Reading {
    let soc = caps.is_some_and(|c| c[1] & 2 != 0);
    let level = (status[0] <= 100 && (status[0] != 0 || soc)).then_some(status[0]);
    let grade = if level.is_some() {
        None
    } else {
        match status[1] {
            1 => Some("critical"),
            2 => Some("low"),
            4 => Some("good"),
            8 => Some("full"),
            _ => None,
        }
    };
    Reading {
        level,
        grade,
        responded: true,
        rechargeable: caps.is_some_and(|c| c[1] & 1 != 0) || matches!(status[2], 1..=3),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ignore_other_clients_and_slots() {
        let mut a = [0; 20];
        a[..4].copy_from_slice(&[17, 2, 7, 0x1d]);
        let mut b = a;
        b[3] = 0x1a;
        assert_eq!(parse(&a, &b, 20), Reply::Other);
        b[3] = 0x1d;
        b[1] = 3;
        assert_eq!(parse(&a, &b, 20), Reply::Other);
        b[1] = 2;
        assert!(matches!(parse(&a, &b, 20), Reply::Data(_)));
        b[..6].copy_from_slice(&[16, 2, 0x8f, 7, 0x1d, 8]);
        assert_eq!(parse(&a, &b, 7), Reply::Error(8));
        assert_eq!(parse(&a, &b, 6), Reply::Other);
    }
    #[test]
    fn qualitative_vs_empty() {
        let mut caps = [0; 16];
        let mut status = [0; 16];
        status[1] = 1;
        assert_eq!(unified(Some(caps), status).grade, Some("critical"));
        caps[1] = 2;
        assert!(!unified(Some(caps), status).rechargeable);
        assert_eq!(unified(Some(caps), status).level, Some(0));
        status[0] = 100;
        assert_eq!(unified(Some(caps), status).level, Some(100));
    }
}
