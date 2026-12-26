// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/platform/ble_v2_remote_peripheral.{h,cc}`.

use chromium_mojom::device::bluetooth::public::mojom::device::DeviceInfo;
use device_bluetooth_s1::bluetooth_address::parse_bluetooth_address;

/// `BleV2RemotePeripheral::UniqueId`. The address is packed into the low six
/// bytes.
pub type UniqueId = u64;

/// `GenerateUniqueId`: the six bytes of the address, copied into a `uint64_t`
/// as `memcpy` does, so the layout is the native byte order. An address that
/// does not parse gives 0.
fn generate_unique_id(device_address: &str) -> UniqueId {
    let mut address_bytes = [0u8; 6];
    if !parse_bluetooth_address(device_address.as_bytes(), &mut address_bytes) {
        // The C++ logs a warning here.
        return 0;
    }
    let mut bytes = [0u8; 8];
    bytes[..6].copy_from_slice(&address_bytes);
    UniqueId::from_ne_bytes(bytes)
}

/// `BleV2RemotePeripheral`: a peripheral found by a Bluetooth device scan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BleV2RemotePeripheral {
    /// `address_`.
    address: String,
    /// `unique_id_`: computed once from `address_`.
    unique_id: UniqueId,
}

impl BleV2RemotePeripheral {
    /// `BleV2RemotePeripheral(device_info)`. The C++ takes the `DeviceInfoPtr`,
    /// which is never null here.
    pub fn new(device_info: DeviceInfo) -> Self {
        let address = device_info.address;
        let unique_id = generate_unique_id(&address);
        Self { address, unique_id }
    }

    /// `GetAddress()`.
    pub fn get_address(&self) -> String {
        self.address.clone()
    }

    /// `GetUniqueId()`.
    pub fn get_unique_id(&self) -> UniqueId {
        self.unique_id
    }

    /// `UpdateDeviceInfo(device_info)`. Only the address can be checked: the
    /// address must not change, which is a DCHECK in the C++.
    pub fn update_device_info(&self, device_info: &DeviceInfo) {
        debug_assert_eq!(self.address, device_info.address);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ADDRESS: &str = "11:12:13:14:15:16";
    const UNIQUE_ID: UniqueId = 24_279_786_918_417;

    fn device_info(address: &str) -> DeviceInfo {
        DeviceInfo {
            address: address.to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn get_address() {
        let peripheral = BleV2RemotePeripheral::new(device_info(ADDRESS));
        assert_eq!(peripheral.get_address(), ADDRESS);
    }

    #[test]
    fn get_unique_id() {
        let peripheral = BleV2RemotePeripheral::new(device_info(ADDRESS));
        assert_eq!(UNIQUE_ID, peripheral.get_unique_id());
    }

    #[test]
    fn can_update_with_same_address() {
        let peripheral = BleV2RemotePeripheral::new(device_info(ADDRESS));
        assert_eq!(peripheral.get_address(), ADDRESS);
        peripheral.update_device_info(&device_info(ADDRESS));
        assert_eq!(peripheral.get_address(), ADDRESS);
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic]
    fn can_not_update_with_different_address() {
        let peripheral = BleV2RemotePeripheral::new(device_info(ADDRESS));
        peripheral.update_device_info(&device_info("different address"));
    }

    #[test]
    fn unparsable_address_has_unique_id_zero() {
        let peripheral = BleV2RemotePeripheral::new(device_info("not an address"));
        assert_eq!(peripheral.get_unique_id(), 0);
    }

    #[test]
    fn concurrent_get_address_and_update_device_info() {
        let peripheral = BleV2RemotePeripheral::new(device_info(ADDRESS));
        let stop = std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                        assert_eq!(peripheral.get_address(), ADDRESS);
                        assert_eq!(peripheral.get_unique_id(), UNIQUE_ID);
                    }
                });
            }
            for _ in 0..5000 {
                peripheral.update_device_info(&device_info(ADDRESS));
            }
            stop.store(true, std::sync::atomic::Ordering::Relaxed);
        });
    }
}
