// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/platform/bluetooth_adapter.{h,cc}`.
//!
//! The C++ class makes synchronous mojo calls to `bluetooth::mojom::Adapter`.
//! Those are the [`AdapterSync`] trait here, which the caller supplies. A call
//! returns `None` when it fails, as a call on a closed pipe does in C++.
//!
//! The `Status` of `SetStatus` is the stand-in of
//! [`nearby_connections_conversions::Status`]: the C++ implementation does not
//! use the value.

use chromium_base::metrics::Histograms;
use chromium_mojom::device::bluetooth::public::mojom::adapter::AdapterInfo;

use crate::sharing::nearby::nearby_connections_conversions::Status;

/// `api::BluetoothAdapter::ScanMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScanMode {
    /// `kUnknown`.
    Unknown,
    /// `kNone`.
    None,
    /// `kConnectable`.
    Connectable,
    /// `kConnectableDiscoverable`.
    ConnectableDiscoverable,
}

/// The synchronous calls of `bluetooth::mojom::Adapter` that this file makes.
/// Each returns `None` if the call failed.
pub trait AdapterSync {
    /// `GetInfo(&info)`.
    fn get_info(&self) -> Option<AdapterInfo>;
    /// `SetDiscoverable(discoverable, &success)`. Returns the value of `success`.
    fn set_discoverable(&self, discoverable: bool) -> Option<bool>;
    /// `SetName(name, &success)`. Returns the value of `success`.
    fn set_name(&self, name: &str) -> Option<bool>;
}

/// `nearby::chrome::BluetoothAdapter`.
pub struct BluetoothAdapter {
    /// `adapter_`.
    adapter: Box<dyn AdapterSync>,
    /// The UMA histograms that this file records to.
    histograms: Histograms,
}

/// The name as the mojo call receives it. The C++ passes `name.data()`, which
/// is converted to a `std::string` from a C string, so the name ends at the
/// first NUL.
fn name_up_to_nul(name: &str) -> &str {
    name.split('\0').next().unwrap_or("")
}

impl BluetoothAdapter {
    /// `BluetoothAdapter(adapter)`. The adapter must be bound.
    pub fn new(adapter: Box<dyn AdapterSync>, histograms: Histograms) -> Self {
        Self {
            adapter,
            histograms,
        }
    }

    /// `SetStatus(status)`. Not implemented in C++: it returns true.
    pub fn set_status(&self, status: Status) -> bool {
        let _ = status;
        true
    }

    /// `IsEnabled()`.
    pub fn is_enabled(&self) -> bool {
        match self.adapter.get_info() {
            Some(info) => info.present && info.powered,
            None => false,
        }
    }

    /// `GetScanMode()`.
    pub fn get_scan_mode(&self) -> ScanMode {
        match self.adapter.get_info() {
            Some(info) if info.present => {
                if !info.powered {
                    ScanMode::None
                } else if !info.discoverable {
                    ScanMode::Connectable
                } else {
                    ScanMode::ConnectableDiscoverable
                }
            }
            _ => ScanMode::Unknown,
        }
    }

    /// `SetScanMode(scan_mode)`. Only discoverability is set: every mode other
    /// than `ConnectableDiscoverable` turns it off.
    pub fn set_scan_mode(&self, scan_mode: ScanMode) -> bool {
        let success = self
            .adapter
            .set_discoverable(scan_mode == ScanMode::ConnectableDiscoverable)
            .unwrap_or(false);
        self.histograms.record(
            "Nearby.Connections.Bluetooth.Adapter.SetScanMode.Result",
            i64::from(success),
        );
        success
    }

    /// `GetName()`. Empty if the call fails.
    pub fn get_name(&self) -> String {
        self.adapter
            .get_info()
            .map_or_else(String::new, |info| info.name)
    }

    /// `SetName(name)`, which persists the name.
    pub fn set_name(&self, name: &str) -> bool {
        self.set_name_with_persist(name, true)
    }

    /// `SetName(name, persist)`. ChromeOS always persists, so `persist` is not
    /// used.
    pub fn set_name_with_persist(&self, name: &str, persist: bool) -> bool {
        let _ = persist;
        let success = self.adapter.set_name(name_up_to_nul(name)).unwrap_or(false);
        self.histograms.record(
            "Nearby.Connections.Bluetooth.Adapter.SetName.Result",
            i64::from(success),
        );
        success
    }

    /// `GetMacAddress()`. Empty if the call fails.
    pub fn get_mac_address(&self) -> String {
        self.adapter
            .get_info()
            .map_or_else(String::new, |info| info.address)
    }

    /// `BlePeripheral::GetAddress()`: the same as `GetMacAddress()`.
    pub fn get_address(&self) -> String {
        self.get_mac_address()
    }

    /// `BlePeripheral::GetUniqueId()`. Not implemented in C++: it returns 0.
    pub fn get_unique_id(&self) -> u64 {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    /// The state of `bluetooth::FakeAdapter`, which the tests set and read.
    #[derive(Debug)]
    struct FakeState {
        present: Cell<bool>,
        powered: Cell<bool>,
        discoverable: Cell<bool>,
        name: RefCell<String>,
        address: String,
    }

    /// The mojo adapter, as the adapter sees it: calls go to the shared state.
    struct FakeAdapter(Rc<FakeState>);

    impl AdapterSync for FakeAdapter {
        fn get_info(&self) -> Option<AdapterInfo> {
            Some(AdapterInfo {
                address: self.0.address.clone(),
                name: self.0.name.borrow().clone(),
                present: self.0.present.get(),
                powered: self.0.powered.get(),
                discoverable: self.0.discoverable.get(),
                ..AdapterInfo::default()
            })
        }

        fn set_discoverable(&self, discoverable: bool) -> Option<bool> {
            self.0.discoverable.set(discoverable);
            Some(true)
        }

        fn set_name(&self, name: &str) -> Option<bool> {
            *self.0.name.borrow_mut() = name.to_string();
            Some(true)
        }
    }

    struct Fixture {
        fake: Rc<FakeState>,
        adapter: BluetoothAdapter,
    }

    fn setup() -> Fixture {
        let fake = Rc::new(FakeState {
            present: Cell::new(false),
            powered: Cell::new(false),
            discoverable: Cell::new(false),
            name: RefCell::new("FakeName".to_string()),
            address: "00:11:22:33:44:55".to_string(),
        });
        let adapter =
            BluetoothAdapter::new(Box::new(FakeAdapter(fake.clone())), Histograms::default());
        Fixture { fake, adapter }
    }

    #[test]
    fn test_is_enabled() {
        let f = setup();
        f.fake.present.set(false);
        f.fake.powered.set(false);
        assert!(!f.adapter.is_enabled());
        f.fake.present.set(true);
        f.fake.powered.set(false);
        assert!(!f.adapter.is_enabled());
        f.fake.present.set(false);
        f.fake.powered.set(true);
        assert!(!f.adapter.is_enabled());
        f.fake.present.set(true);
        f.fake.powered.set(true);
        assert!(f.adapter.is_enabled());
    }

    #[test]
    fn test_get_scan_mode() {
        let f = setup();
        f.fake.present.set(false);
        f.fake.powered.set(false);
        f.fake.discoverable.set(false);
        assert_eq!(f.adapter.get_scan_mode(), ScanMode::Unknown);
        f.fake.present.set(true);
        assert_eq!(f.adapter.get_scan_mode(), ScanMode::None);
        f.fake.powered.set(true);
        assert_eq!(f.adapter.get_scan_mode(), ScanMode::Connectable);
        f.fake.discoverable.set(true);
        assert_eq!(f.adapter.get_scan_mode(), ScanMode::ConnectableDiscoverable);
    }

    #[test]
    fn test_set_scan_mode() {
        let f = setup();
        f.fake.discoverable.set(false);
        assert!(f.adapter.set_scan_mode(ScanMode::Unknown));
        assert!(!f.fake.discoverable.get());
        assert!(f.adapter.set_scan_mode(ScanMode::None));
        assert!(!f.fake.discoverable.get());
        assert!(f.adapter.set_scan_mode(ScanMode::Connectable));
        assert!(!f.fake.discoverable.get());
        assert!(f.adapter.set_scan_mode(ScanMode::ConnectableDiscoverable));
        assert!(f.fake.discoverable.get());
        assert!(f.adapter.set_scan_mode(ScanMode::Connectable));
        assert!(!f.fake.discoverable.get());
    }

    #[test]
    fn test_get_name() {
        let f = setup();
        assert_eq!(f.adapter.get_name(), *f.fake.name.borrow());
    }

    #[test]
    fn test_set_name() {
        let f = setup();
        let mut name = "NewName".to_string();
        assert_ne!(name, *f.fake.name.borrow());
        assert!(f.adapter.set_name_with_persist(&name, true));
        assert_eq!(name, *f.fake.name.borrow());
        name = "DifferentName".to_string();
        assert_ne!(name, *f.fake.name.borrow());
        assert!(f.adapter.set_name_with_persist(&name, false));
        assert_eq!(name, *f.fake.name.borrow());
    }

    #[test]
    fn test_get_mac_address() {
        let f = setup();
        assert_eq!(f.adapter.get_mac_address(), f.fake.address);
    }

    #[test]
    fn test_get_address() {
        let f = setup();
        assert_eq!(f.adapter.get_address(), f.fake.address);
    }
}
