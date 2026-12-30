//! Raw Input inventory. Group related collections by Windows device container,
//! never by their enumeration order. No input reports are persisted.
use std::{
    collections::HashMap,
    mem::size_of,
    ptr::{null, null_mut},
};
use windows_sys::{
    core::GUID,
    Win32::{
        Devices::{DeviceAndDriverInstallation::*, HumanInterfaceDevice::*, Properties::*},
        Foundation::*,
        Storage::FileSystem::*,
        UI::Input::*,
    },
};
mod ble;
mod bolt;

#[derive(Default, Debug)]
pub struct Reading {
    pub responded: bool,
    pub unsupported: bool,
    pub level: Option<u8>,
    pub grade: Option<&'static str>,
    pub rechargeable: bool,
    pub dpi: Option<u32>,
    pub firmware: Option<String>,
}
#[derive(Clone)]
pub enum Channel {
    Bolt([String; 2], u8),
    Ble(String),
}
impl Channel {
    pub fn side_buttons(&self) -> Option<[[u8; 6]; 2]> {
        let Self::Bolt(paths, slot) = self else {
            return None;
        };
        bolt::Receiver::open(paths)?.side_buttons(*slot)
    }
    pub fn read(&self, metadata: bool) -> Reading {
        match self {
            Self::Bolt(paths, slot) => {
                // Serialize feature lookups on receivers with several slots.
                static POLL: std::sync::Mutex<()> = std::sync::Mutex::new(());
                let _guard = POLL.lock().unwrap_or_else(|e| e.into_inner());
                bolt::Receiver::open(paths)
                    .map(|r| r.sample(*slot, metadata))
                    .unwrap_or_default()
            }
            Self::Ble(path) => ble::read(path),
        }
    }
}
pub struct Source {
    pub handle: usize,
    pub id: String,
    pub name: String,
    pub transport: &'static str,
    pub shared: bool,
    pub channel: Option<Channel>,
    pub group: usize,
    pub incomplete: bool,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn fingerprint(bytes: &[u8]) -> String {
    let mut hash = 0xcbf29ce484222325u64;
    for b in bytes {
        hash = (hash ^ u64::from(*b)).wrapping_mul(0x100000001b3)
    }
    format!("{hash:016x}")
}
struct File(HANDLE);
impl File {
    fn open(path: &str, access: u32, flags: u32) -> Option<Self> {
        let h = unsafe {
            CreateFileW(
                wide(path).as_ptr(),
                access,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                null(),
                OPEN_EXISTING,
                flags,
                null_mut(),
            )
        };
        (h != INVALID_HANDLE_VALUE).then(|| Self(h))
    }
    fn string(&self, serial: bool) -> String {
        let mut s = [0u16; 256];
        let p = s.as_mut_ptr().cast();
        let ok = unsafe {
            if serial {
                HidD_GetSerialNumberString(self.0, p, 512)
            } else {
                HidD_GetProductString(self.0, p, 512)
            }
        };
        if ok {
            from_z(&s)
        } else {
            String::new()
        }
    }
}
impl Drop for File {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
fn from_z(buf: &[u16]) -> String {
    String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(buf.len())])
}
fn interfaces(guid: &GUID) -> Vec<String> {
    unsafe {
        let mut n = 0;
        if CM_Get_Device_Interface_List_SizeW(&mut n, guid, null(), 0) != CR_SUCCESS {
            return vec![];
        }
        let mut names = vec![0u16; n as usize];
        if CM_Get_Device_Interface_ListW(guid, null(), names.as_mut_ptr(), n, 0) != CR_SUCCESS {
            return vec![];
        }
        names
            .split(|&c| c == 0)
            .filter(|s| !s.is_empty())
            .map(String::from_utf16_lossy)
            .collect()
    }
}
fn container(path: &str) -> Option<[u8; 16]> {
    unsafe {
        let mut id = [0u16; 512];
        let mut node = 0;
        let mut buf = [0u8; 16];
        let mut ty = 0;
        if CM_Get_Device_Interface_PropertyW(
            wide(path).as_ptr(),
            &DEVPKEY_Device_InstanceId,
            &mut ty,
            id.as_mut_ptr().cast(),
            &mut 1024,
            0,
        ) != CR_SUCCESS
            || CM_Locate_DevNodeW(&mut node, id.as_ptr(), 0) != CR_SUCCESS
            || CM_Get_DevNode_PropertyW(
                node,
                &DEVPKEY_Device_ContainerId,
                &mut ty,
                buf.as_mut_ptr(),
                &mut 16,
                0,
            ) != CR_SUCCESS
            || buf == [0; 16]
        {
            return None;
        }
        Some(buf)
    }
}
fn mice() -> Option<Vec<(usize, String)>> {
    unsafe {
        let size = size_of::<RAWINPUTDEVICELIST>() as u32;
        let mut n = 0;
        if GetRawInputDeviceList(null_mut(), &mut n, size) == u32::MAX {
            return None;
        }
        let mut buf = vec![RAWINPUTDEVICELIST::default(); n as usize];
        let count = GetRawInputDeviceList(buf.as_mut_ptr(), &mut n, size);
        if count == u32::MAX {
            return None;
        }
        let mut out = vec![];
        for item in buf
            .iter()
            .take(count as usize)
            .filter(|v| v.dwType == RIM_TYPEMOUSE)
        {
            let mut b = [0u16; 1024];
            if GetRawInputDeviceInfoW(
                item.hDevice,
                RIDI_DEVICENAME,
                b.as_mut_ptr().cast(),
                &mut 1024,
            ) != u32::MAX
            {
                out.push((item.hDevice as usize, from_z(&b)));
            } else {
                return None;
            }
        }
        Some(out)
    }
}
fn receivers() -> HashMap<[u8; 16], [String; 2]> {
    let mut groups = HashMap::new();
    for path in interfaces(&GUID_DEVINTERFACE_HID) {
        let p = path.to_ascii_lowercase();
        if !p.contains("vid_046d&pid_c548&mi_02&col0") {
            continue;
        }
        let Some(c) = container(&path) else { continue };
        let paths = groups.entry(c).or_insert_with(<[String; 2]>::default);
        if p.contains("&col01#") {
            paths[0] = path
        } else if p.contains("&col02#") {
            paths[1] = path
        }
    }
    groups
}
pub fn discover() -> Option<Vec<Source>> {
    let mice = mice()?;
    let receivers = receivers();
    let bluetooth =
        interfaces(&windows_sys::Win32::Devices::Bluetooth::GUID_BLUETOOTHLE_DEVICE_INTERFACE);
    let mut out = vec![];
    let mut mice = mice;
    mice.sort_by(|a, b| a.1.cmp(&b.1));
    for (handle, path) in mice {
        let lower = path.to_ascii_lowercase();
        let c = container(&path);
        let hid = File::open(&path, 0, 0);
        let product = hid.as_ref().map(|h| h.string(false)).unwrap_or_default();
        let serial = hid.as_ref().map(|h| h.string(true)).unwrap_or_default();
        let model = lower.split('#').nth(1).unwrap_or("mouse");
        let ident = if serial.trim_matches('0').len() > 1 {
            fingerprint(serial.as_bytes())
        } else if let Some(id) = c {
            fingerprint(&id)
        } else {
            fingerprint(lower.as_bytes())
        };
        let mut id = format!("hid:{model}:{ident}");
        let mut name = if product.is_empty() {
            format!(
                "HID Mouse · {}",
                model.chars().take(17).collect::<String>().to_uppercase()
            )
        } else {
            product
        };
        let mut transport = "USB / HID";
        let mut shared = false;
        let mut channel = None;
        let mut incomplete = false;
        if lower.contains("vid_046d&pid_c548") {
            transport = "Logi Bolt";
            name = "Logi Bolt".into();
            shared = true;
            incomplete = true;
            if let Some(paths) = c.and_then(|g| receivers.get(&g)) {
                if let Some(pairs) = bolt::Receiver::open(paths).and_then(|r| r.pairs()) {
                    incomplete = false;
                    let single = pairs.len() == 1;
                    for mut pair in pairs {
                        if pair.key.ends_with(&fingerprint(&[0; 4]))
                            || pair.key.ends_with(&fingerprint(&[255; 4]))
                            || out.iter().any(|s: &Source| s.id == pair.key)
                        {
                            pair.key.push_str(&format!(":{ident}:{}", pair.number));
                        }
                        let ch = Some(Channel::Bolt(paths.clone(), pair.number));
                        if single {
                            id = pair.key;
                            name = pair.name;
                            shared = false;
                            channel = ch;
                        } else {
                            out.push(Source {
                                handle: 0,
                                id: pair.key,
                                name: pair.name,
                                transport: "Logi Bolt",
                                shared: false,
                                channel: ch,
                                group: handle,
                                incomplete: false,
                            });
                        }
                    }
                }
            }
        } else if let Some(ble) = bluetooth.iter().find(|b| c.is_some() && container(b) == c) {
            transport = "Bluetooth LE";
            channel = Some(Channel::Ble(ble.clone()));
        } else if lower.contains("00001812") {
            transport = "Bluetooth LE"
        }
        if out.iter().any(|s| s.id == id) {
            id.push_str(&fingerprint(lower.as_bytes()))
        }
        out.push(Source {
            handle,
            id,
            name,
            transport,
            shared,
            channel,
            group: handle,
            incomplete,
        });
    }
    out.sort_by_key(|s| s.channel.is_none());
    Some(out)
}
