//! Standard Battery Service only. Never pair, prompt or modify descriptors.
use super::*;
use windows_sys::Win32::Devices::Bluetooth::*;
fn matches_uuid(uuid: BTH_LE_UUID, short: u16) -> bool {
    unsafe {
        if uuid.IsShortUuid {
            return uuid.Value.ShortUuid == short;
        }
        let v = uuid.Value.LongUuid;
        v.data1 == u32::from(short)
            && v.data2 == 0
            && v.data3 == 0x1000
            && v.data4 == [0x80, 0, 0, 0x80, 0x5f, 0x9b, 0x34, 0xfb]
    }
}
const BATTERY_SERVICE: u16 = 0x180f;
const BATTERY_LEVEL: u16 = 0x2a19;
const BATTERY_GUID: GUID = GUID::from_u128(0x0000180f_0000_1000_8000_00805f9b34fb);
const BATTERY_UUID: &str = "0000180f-0000-1000-8000-00805f9b34fb";

fn open(path: &str) -> Option<File> {
    File::open(path, GENERIC_READ, 0).or_else(|| File::open(path, 0, 0))
}

// Ask Windows for the exact element count first. An access error or changing
// GATT database isn't evidence that a peripheral lacks the Battery Service.
fn enumerate<T: Default + Clone>(
    mut get: impl FnMut(u16, *mut T, &mut u16) -> i32,
) -> Option<Vec<T>> {
    let mut n = 0;
    let status = get(0, null_mut(), &mut n);
    if status != 0 && status as u32 != (0x8007_0000 | ERROR_MORE_DATA) {
        return None;
    }
    if n == 0 {
        return Some(Vec::new());
    }
    let mut result = vec![T::default(); usize::from(n)];
    if get(n, result.as_mut_ptr(), &mut n) != 0 || usize::from(n) > result.len() {
        return None;
    }
    result.truncate(usize::from(n));
    Some(result)
}

fn unsupported() -> Reading {
    Reading {
        unsupported: true,
        ..Reading::default()
    }
}

fn parse_value(value: BTH_LE_GATT_CHARACTERISTIC_VALUE) -> Reading {
    if value.DataSize != 1 || value.Data[0] > 100 {
        return Reading::default();
    }
    Reading {
        level: Some(value.Data[0]),
        responded: true,
        ..Reading::default()
    }
}

fn level(file: &File, service: Option<&BTH_LE_GATT_SERVICE>) -> Reading {
    let parent = service.map_or(null(), std::ptr::from_ref);
    let Some(chars) = enumerate(|capacity, values, n| unsafe {
        BluetoothGATTGetCharacteristics(
            file.0,
            parent,
            capacity,
            values,
            n,
            BLUETOOTH_GATT_FLAG_NONE,
        )
    }) else {
        return Reading::default();
    };
    let Some(ch) = chars
        .iter()
        .find(|c| c.IsReadable && matches_uuid(c.CharacteristicUuid, BATTERY_LEVEL))
    else {
        return unsupported();
    };
    // 2A19 has exactly one octet. Leave space for a trailing byte even for
    // drivers that include the structure's padding in the required length.
    let mut buffer = [BTH_LE_GATT_CHARACTERISTIC_VALUE::default(); 2];
    let status = unsafe {
        BluetoothGATTGetCharacteristicValue(
            file.0,
            ch,
            size_of_val(&buffer) as u32,
            buffer.as_mut_ptr(),
            null_mut(),
            BLUETOOTH_GATT_FLAG_NONE,
        )
    };
    if status == 0 {
        parse_value(buffer[0])
    } else {
        Reading::default()
    }
}

fn service_of_mouse(
    path: &str,
    target: [u8; 16],
    lookup: impl FnOnce(&str) -> Option<[u8; 16]>,
) -> bool {
    path.to_ascii_lowercase().contains(BATTERY_UUID) && lookup(path) == Some(target)
}

fn battery_service(services: &[BTH_LE_GATT_SERVICE]) -> Option<&BTH_LE_GATT_SERVICE> {
    services
        .iter()
        .find(|s| matches_uuid(s.ServiceUuid, BATTERY_SERVICE))
}

pub(super) fn read(path: &str) -> Reading {
    // A characteristic value normally needs the service handle, not the
    // parent BLE handle. Only touch a service belonging to this HID container.
    // Neither path requests a forced radio read, pairing or descriptor writes.
    if let Some(target) = container(path) {
        let mut dedicated = interfaces(&GUID_BLUETOOTH_GATT_SERVICE_DEVICE_INTERFACE);
        dedicated.extend(interfaces(&BATTERY_GUID));
        dedicated.sort_unstable();
        dedicated.dedup();
        for candidate in dedicated {
            if !service_of_mouse(&candidate, target, container) {
                continue;
            }
            if let Some(service) = open(&candidate) {
                let sample = level(&service, None);
                if sample.responded {
                    return sample;
                }
            }
        }
    }
    // Some stacks expose a parent interface only. Resolve the Battery Service
    // explicitly before requesting its characteristics on that interface.
    let Some(device) = open(path) else {
        return Reading::default();
    };
    let Some(services) = enumerate(|capacity, values, n| unsafe {
        BluetoothGATTGetServices(device.0, capacity, values, n, BLUETOOTH_GATT_FLAG_NONE)
    }) else {
        return Reading::default();
    };
    match battery_service(&services) {
        Some(service) => level(&device, Some(service)),
        None => unsupported(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_service_and_access_failure_are_distinct() {
        let mut hid = BTH_LE_GATT_SERVICE::default();
        hid.ServiceUuid.IsShortUuid = true;
        hid.ServiceUuid.Value.ShortUuid = 0x1812;
        assert!(battery_service(&[hid]).is_none());
        assert!(enumerate::<BTH_LE_GATT_SERVICE>(|_, _, _| -1).is_none());
        let mut battery = hid;
        battery.ServiceUuid.IsShortUuid = false;
        battery.ServiceUuid.Value.LongUuid = BATTERY_GUID;
        assert!(battery_service(&[hid, battery]).is_some());
    }

    #[test]
    fn only_matching_service_and_container_are_eligible() {
        let service = format!("BTHLEDEVICE#{{{}}}", BATTERY_UUID.to_uppercase());
        assert!(service_of_mouse(&service, [1; 16], |_| Some([1; 16])));
        assert!(!service_of_mouse(&service, [1; 16], |_| Some([2; 16])));
        assert!(!service_of_mouse(&service, [1; 16], |_| None));
        assert!(!service_of_mouse("BTHLEDEVICE#HID", [1; 16], |_| Some(
            [1; 16]
        )));
    }

    #[test]
    fn battery_level_is_a_single_valid_percentage_octet() {
        for level in [0, 1, 50, 100, 101, 255] {
            let value = BTH_LE_GATT_CHARACTERISTIC_VALUE {
                DataSize: 1,
                Data: [level],
            };
            assert_eq!(parse_value(value).level, (level <= 100).then_some(level));
        }
        assert!(!parse_value(BTH_LE_GATT_CHARACTERISTIC_VALUE::default()).responded);
    }
}
