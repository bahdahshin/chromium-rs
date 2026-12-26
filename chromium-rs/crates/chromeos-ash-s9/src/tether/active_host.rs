// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/tether/active_host.h` and `.cc`.
//!
//! `ActiveHost` tracks the current connection to a tether host. The data is
//! stored in the user's preferences, so it survives a restart of the session.

use std::rc::Rc;

use chromeos_ash_s4::remote_device_ref::RemoteDeviceRef;
use chromeos_ash_s5::tether::tether_host_fetcher::TetherHostFetcher;
use chromeos_ash_s8::tether::pref_names::{
    ACTIVE_HOST_DEVICE_ID, ACTIVE_HOST_STATUS, TETHER_NETWORK_GUID, WIFI_NETWORK_GUID,
};
use chromium_base::observers::ObserverList;
use chromium_base::value::Value;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_service::PrefService;

/// The state of the connection to a tether host.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ActiveHostStatus {
    #[default]
    Disconnected = 0,
    Connecting = 1,
    Connected = 2,
}

impl ActiveHostStatus {
    /// Reads the number that is stored in the preferences. The C++ casts the
    /// number to the enum without a check; here a number that is not a status
    /// is read as `Disconnected`.
    fn from_pref_value(value: i32) -> ActiveHostStatus {
        match value {
            1 => ActiveHostStatus::Connecting,
            2 => ActiveHostStatus::Connected,
            _ => ActiveHostStatus::Disconnected,
        }
    }
}

/// `ActiveHost::StatusToString()`.
pub fn status_to_string(status: ActiveHostStatus) -> String {
    match status {
        ActiveHostStatus::Disconnected => "DISCONNECTED",
        ActiveHostStatus::Connecting => "CONNECTING",
        ActiveHostStatus::Connected => "CONNECTED",
    }
    .to_string()
}

/// `ActiveHost::ActiveHostChangeInfo`: what changed in the active host.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ActiveHostChangeInfo {
    pub new_status: ActiveHostStatus,
    pub old_status: ActiveHostStatus,
    /// `None` if `new_status` is `Disconnected`.
    pub new_active_host: Option<RemoteDeviceRef>,
    /// Empty if `old_status` is `Disconnected`.
    pub old_active_host_id: String,
    /// Empty if `new_status` is `Disconnected`.
    pub new_tether_network_guid: String,
    /// Empty if `old_status` is `Disconnected`.
    pub old_tether_network_guid: String,
    /// Empty if `new_status` is not `Connected`.
    pub new_wifi_network_guid: String,
    /// Empty if `old_status` is not `Connected`.
    pub old_wifi_network_guid: String,
}

/// `ActiveHost::Observer`.
pub trait Observer {
    fn on_active_host_changed(&self, active_host_change_info: &ActiveHostChangeInfo);
}

/// `ActiveHost::ActiveHostCallback`. It gets the status, the host (if there is
/// one), the tether network GUID and the Wi-Fi network GUID.
pub type ActiveHostCallback<'c> =
    Box<dyn FnOnce(ActiveHostStatus, Option<RemoteDeviceRef>, &str, &str) + 'c>;

/// Tracks the active host. The preferences and the fetcher are borrowed, as
/// the C++ keeps raw pointers to them.
pub struct ActiveHost<'a> {
    tether_host_fetcher: &'a TetherHostFetcher,
    pref_service: &'a PrefService,
    observer_list: ObserverList<dyn Observer>,
}

impl<'a> ActiveHost<'a> {
    pub fn new(tether_host_fetcher: &'a TetherHostFetcher, pref_service: &'a PrefService) -> Self {
        ActiveHost {
            tether_host_fetcher,
            pref_service,
            observer_list: ObserverList::default(),
        }
    }

    /// Registers the preferences that this class uses.
    pub fn register_prefs(registry: &PrefRegistrySimple) {
        registry.register_integer_pref(
            ACTIVE_HOST_STATUS,
            ActiveHostStatus::Disconnected as i32,
            0,
        );
        registry.register_string_pref(ACTIVE_HOST_DEVICE_ID, "", 0);
        registry.register_string_pref(TETHER_NETWORK_GUID, "", 0);
        registry.register_string_pref(WIFI_NETWORK_GUID, "", 0);
    }

    /// Sets the active host to be no host at all.
    pub fn set_active_host_disconnected(&self) {
        self.set_active_host(ActiveHostStatus::Disconnected, "", "", "");
    }

    /// Sets the active host to the device `active_host_device_id`, with the
    /// tether network GUID `tether_network_guid`. The local device is connecting
    /// to it.
    pub fn set_active_host_connecting(
        &self,
        active_host_device_id: &str,
        tether_network_guid: &str,
    ) {
        debug_assert!(!active_host_device_id.is_empty());
        self.set_active_host(
            ActiveHostStatus::Connecting,
            active_host_device_id,
            tether_network_guid,
            "",
        );
    }

    /// Sets the active host to the device `active_host_device_id`. The local
    /// device is connected to it on the hotspot `tether_network_guid`, with the
    /// Wi-Fi network `wifi_network_guid`.
    pub fn set_active_host_connected(
        &self,
        active_host_device_id: &str,
        tether_network_guid: &str,
        wifi_network_guid: &str,
    ) {
        debug_assert!(!active_host_device_id.is_empty());
        debug_assert!(!tether_network_guid.is_empty());
        debug_assert!(!wifi_network_guid.is_empty());
        self.set_active_host(
            ActiveHostStatus::Connected,
            active_host_device_id,
            tether_network_guid,
            wifi_network_guid,
        );
    }

    /// Gets the active host and its metadata. The callback runs before this
    /// returns, as the C++ fetch of the tether host is synchronous.
    pub fn get_active_host(&self, active_host_callback: ActiveHostCallback<'_>) {
        let status = self.get_active_host_status();
        if status == ActiveHostStatus::Disconnected {
            active_host_callback(status, None, "", "");
            return;
        }

        let active_host_device_id = self.get_active_host_device_id();
        debug_assert!(!active_host_device_id.is_empty());
        let active_host = self.tether_host_fetcher.get_tether_host();

        let Some(active_host) =
            active_host.filter(|_| !self.get_active_host_device_id().is_empty())
        else {
            debug_assert!(self.get_active_host_status() == ActiveHostStatus::Disconnected);
            debug_assert!(self.get_tether_network_guid().is_empty());
            debug_assert!(self.get_wifi_network_guid().is_empty());
            // If the active host became disconnected while the tether host was
            // being fetched, forward this information to the callback.
            active_host_callback(ActiveHostStatus::Disconnected, None, "", "");
            return;
        };

        if self.get_active_host_device_id() != active_host.get_device_id() {
            // If the active host has changed while the tether host was being
            // fetched, perform the fetch again.
            self.get_active_host(active_host_callback);
            return;
        }

        if self.get_active_host_status() == ActiveHostStatus::Connecting {
            debug_assert!(!self.get_tether_network_guid().is_empty());
            debug_assert!(self.get_wifi_network_guid().is_empty());
            let tether_network_guid = self.get_tether_network_guid();
            active_host_callback(
                ActiveHostStatus::Connecting,
                Some(active_host),
                &tether_network_guid,
                "",
            );
            return;
        }

        debug_assert!(self.get_active_host_status() == ActiveHostStatus::Connected);
        debug_assert!(!self.get_tether_network_guid().is_empty());
        debug_assert!(!self.get_wifi_network_guid().is_empty());
        let tether_network_guid = self.get_tether_network_guid();
        let wifi_network_guid = self.get_wifi_network_guid();
        active_host_callback(
            ActiveHostStatus::Connected,
            Some(active_host),
            &tether_network_guid,
            &wifi_network_guid,
        );
    }

    pub fn get_active_host_status(&self) -> ActiveHostStatus {
        ActiveHostStatus::from_pref_value(self.pref_service.get_integer(ACTIVE_HOST_STATUS))
    }

    pub fn get_active_host_device_id(&self) -> String {
        self.pref_service.get_string(ACTIVE_HOST_DEVICE_ID)
    }

    pub fn get_wifi_network_guid(&self) -> String {
        self.pref_service.get_string(WIFI_NETWORK_GUID)
    }

    pub fn get_tether_network_guid(&self) -> String {
        self.pref_service.get_string(TETHER_NETWORK_GUID)
    }

    pub fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.observer_list.add(observer);
    }

    pub fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.observer_list.remove(observer);
    }

    /// Stores the new state, and tells the observers if it changed.
    fn set_active_host(
        &self,
        active_host_status: ActiveHostStatus,
        active_host_device_id: &str,
        tether_network_guid: &str,
        wifi_network_guid: &str,
    ) {
        let old_status = self.get_active_host_status();
        let old_device_id = self.get_active_host_device_id();
        let old_tether_network_guid = self.get_tether_network_guid();
        let old_wifi_network_guid = self.get_wifi_network_guid();

        if old_status == active_host_status
            && old_device_id == active_host_device_id
            && old_tether_network_guid == tether_network_guid
            && old_wifi_network_guid == wifi_network_guid
        {
            // If nothing has changed, return early.
            return;
        }

        self.pref_service
            .set(ACTIVE_HOST_STATUS, Value::Int(active_host_status as i32));
        self.pref_service.set(
            ACTIVE_HOST_DEVICE_ID,
            Value::String(active_host_device_id.to_string()),
        );
        self.pref_service.set(
            TETHER_NETWORK_GUID,
            Value::String(tether_network_guid.to_string()),
        );
        self.pref_service.set(
            WIFI_NETWORK_GUID,
            Value::String(wifi_network_guid.to_string()),
        );

        // Now, send an active host changed update. The callback runs now, as
        // GetActiveHost() is synchronous.
        self.get_active_host(Box::new(
            move |new_status, new_active_host, new_tether, new_wifi| {
                self.send_active_host_changed_update(
                    old_status,
                    &old_device_id,
                    &old_tether_network_guid,
                    &old_wifi_network_guid,
                    new_status,
                    new_active_host,
                    new_tether,
                    new_wifi,
                );
            },
        ));
    }

    /// Tells every observer about the change.
    #[allow(clippy::too_many_arguments)]
    fn send_active_host_changed_update(
        &self,
        old_status: ActiveHostStatus,
        old_active_host_id: &str,
        old_tether_network_guid: &str,
        old_wifi_network_guid: &str,
        new_status: ActiveHostStatus,
        new_active_host: Option<RemoteDeviceRef>,
        new_tether_network_guid: &str,
        new_wifi_network_guid: &str,
    ) {
        let info = ActiveHostChangeInfo {
            new_status,
            old_status,
            new_active_host,
            old_active_host_id: old_active_host_id.to_string(),
            new_tether_network_guid: new_tether_network_guid.to_string(),
            old_tether_network_guid: old_tether_network_guid.to_string(),
            new_wifi_network_guid: new_wifi_network_guid.to_string(),
            old_wifi_network_guid: old_wifi_network_guid.to_string(),
        };
        self.observer_list
            .notify(|observer| observer.on_active_host_changed(&info));
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use chromium_base::value::Value;
    use components_prefs_s1::pref_registry::PrefRegistry;

    use super::*;
    use crate::test_util::{create_remote_device_ref_list_for_test, make_service, register};

    /// The registrations of `ActiveHost::RegisterPrefs()`, on the registry of
    /// the test service. `PrefRegistrySimple` does not give its registry away,
    /// so the test service registers the same preferences directly.
    fn register_active_host_prefs(registry: &PrefRegistry) {
        register(registry, ACTIVE_HOST_STATUS, Value::Int(0));
        register(
            registry,
            ACTIVE_HOST_DEVICE_ID,
            Value::String(String::new()),
        );
        register(registry, TETHER_NETWORK_GUID, Value::String(String::new()));
        register(registry, WIFI_NETWORK_GUID, Value::String(String::new()));
    }

    #[derive(Default)]
    struct TestObserver {
        host_changed_updates: RefCell<Vec<ActiveHostChangeInfo>>,
    }

    impl Observer for TestObserver {
        fn on_active_host_changed(&self, change_info: &ActiveHostChangeInfo) {
            self.host_changed_updates
                .borrow_mut()
                .push(change_info.clone());
        }
    }

    struct Fixture {
        devices: Vec<RemoteDeviceRef>,
        pref_service: Rc<PrefService>,
        tether_host_fetcher: TetherHostFetcher,
    }

    impl Fixture {
        fn new() -> Self {
            let devices = create_remote_device_ref_list_for_test(4);
            let pref_service = make_service(register_active_host_prefs);
            let mut tether_host_fetcher = TetherHostFetcher::new();
            tether_host_fetcher.tether_host = Some(devices[0].clone());
            Fixture {
                devices,
                pref_service,
                tether_host_fetcher,
            }
        }
    }

    type FetchResult = (ActiveHostStatus, Option<RemoteDeviceRef>, String, String);

    /// Calls `GetActiveHost` and returns what the callback received.
    fn fetch(active_host: &ActiveHost<'_>) -> FetchResult {
        let result: Rc<RefCell<Option<FetchResult>>> = Rc::new(RefCell::new(None));
        let sink = result.clone();
        active_host.get_active_host(Box::new(move |status, host, tether, wifi| {
            *sink.borrow_mut() = Some((status, host, tether.to_string(), wifi.to_string()));
        }));
        let fetched = result.borrow_mut().take();
        fetched.unwrap_or_else(|| panic!("the callback did not run"))
    }

    fn verify_active_host_disconnected(active_host: &ActiveHost<'_>) {
        assert_eq!(
            ActiveHostStatus::Disconnected,
            active_host.get_active_host_status()
        );
        assert!(active_host.get_active_host_device_id().is_empty());
        assert!(active_host.get_wifi_network_guid().is_empty());
        assert!(active_host.get_tether_network_guid().is_empty());
        assert_eq!(
            (
                ActiveHostStatus::Disconnected,
                None,
                String::new(),
                String::new()
            ),
            fetch(active_host)
        );
    }

    #[test]
    fn test_default_values() {
        let fixture = Fixture::new();
        let active_host = ActiveHost::new(&fixture.tether_host_fetcher, &fixture.pref_service);
        verify_active_host_disconnected(&active_host);
    }

    #[test]
    fn test_disconnected() {
        let fixture = Fixture::new();
        let active_host = ActiveHost::new(&fixture.tether_host_fetcher, &fixture.pref_service);
        active_host.set_active_host_disconnected();
        verify_active_host_disconnected(&active_host);
    }

    #[test]
    fn test_connecting() {
        let fixture = Fixture::new();
        let active_host = ActiveHost::new(&fixture.tether_host_fetcher, &fixture.pref_service);
        let device_id = fixture.devices[0].get_device_id();
        active_host.set_active_host_connecting(&device_id, "tetherNetworkGuid");
        assert_eq!(
            ActiveHostStatus::Connecting,
            active_host.get_active_host_status()
        );
        assert_eq!(device_id, active_host.get_active_host_device_id());
        assert_eq!("tetherNetworkGuid", active_host.get_tether_network_guid());
        assert!(active_host.get_wifi_network_guid().is_empty());
        assert_eq!(
            (
                ActiveHostStatus::Connecting,
                Some(fixture.devices[0].clone()),
                "tetherNetworkGuid".to_string(),
                String::new()
            ),
            fetch(&active_host)
        );
    }

    #[test]
    fn test_connected() {
        let fixture = Fixture::new();
        let active_host = ActiveHost::new(&fixture.tether_host_fetcher, &fixture.pref_service);
        let device_id = fixture.devices[0].get_device_id();
        active_host.set_active_host_connected(&device_id, "tetherNetworkGuid", "wifiNetworkGuid");
        assert_eq!(
            ActiveHostStatus::Connected,
            active_host.get_active_host_status()
        );
        assert_eq!(device_id, active_host.get_active_host_device_id());
        assert_eq!("tetherNetworkGuid", active_host.get_tether_network_guid());
        assert_eq!("wifiNetworkGuid", active_host.get_wifi_network_guid());
        assert_eq!(
            (
                ActiveHostStatus::Connected,
                Some(fixture.devices[0].clone()),
                "tetherNetworkGuid".to_string(),
                "wifiNetworkGuid".to_string()
            ),
            fetch(&active_host)
        );
    }

    #[test]
    fn test_observer_calls() {
        let fixture = Fixture::new();
        let active_host = ActiveHost::new(&fixture.tether_host_fetcher, &fixture.pref_service);
        let test_observer = Rc::new(TestObserver::default());
        let observer: Rc<dyn Observer> = test_observer.clone();
        active_host.add_observer(&observer);
        let device_id = fixture.devices[0].get_device_id();

        // Start as DISCONNECTED.
        assert!(test_observer.host_changed_updates.borrow().is_empty());

        // Go to DISCONNECTED again. This should not cause an observer callback.
        active_host.set_active_host_disconnected();
        assert!(test_observer.host_changed_updates.borrow().is_empty());

        // Transition to CONNECTING.
        active_host.set_active_host_connecting(&device_id, "tetherNetworkGuid");
        assert_eq!(1, test_observer.host_changed_updates.borrow().len());
        assert_eq!(
            ActiveHostChangeInfo {
                new_status: ActiveHostStatus::Connecting,
                old_status: ActiveHostStatus::Disconnected,
                new_active_host: Some(fixture.devices[0].clone()),
                old_active_host_id: String::new(),
                new_tether_network_guid: "tetherNetworkGuid".to_string(),
                old_tether_network_guid: String::new(),
                new_wifi_network_guid: String::new(),
                old_wifi_network_guid: String::new(),
            },
            test_observer.host_changed_updates.borrow()[0]
        );

        // Transition to CONNECTED.
        active_host.set_active_host_connected(&device_id, "tetherNetworkGuid", "wifiNetworkGuid");
        assert_eq!(2, test_observer.host_changed_updates.borrow().len());
        assert_eq!(
            ActiveHostChangeInfo {
                new_status: ActiveHostStatus::Connected,
                old_status: ActiveHostStatus::Connecting,
                new_active_host: Some(fixture.devices[0].clone()),
                old_active_host_id: device_id.clone(),
                new_tether_network_guid: "tetherNetworkGuid".to_string(),
                old_tether_network_guid: "tetherNetworkGuid".to_string(),
                new_wifi_network_guid: "wifiNetworkGuid".to_string(),
                old_wifi_network_guid: String::new(),
            },
            test_observer.host_changed_updates.borrow()[1]
        );

        // Transition to DISCONNECTED.
        active_host.set_active_host_disconnected();
        assert_eq!(3, test_observer.host_changed_updates.borrow().len());
        assert_eq!(
            ActiveHostChangeInfo {
                new_status: ActiveHostStatus::Disconnected,
                old_status: ActiveHostStatus::Connected,
                new_active_host: None,
                old_active_host_id: device_id,
                new_tether_network_guid: String::new(),
                old_tether_network_guid: "tetherNetworkGuid".to_string(),
                new_wifi_network_guid: String::new(),
                old_wifi_network_guid: "wifiNetworkGuid".to_string(),
            },
            test_observer.host_changed_updates.borrow()[2]
        );
    }

    #[test]
    fn test_status_to_string() {
        assert_eq!(
            "DISCONNECTED",
            status_to_string(ActiveHostStatus::Disconnected)
        );
        assert_eq!("CONNECTING", status_to_string(ActiveHostStatus::Connecting));
        assert_eq!("CONNECTED", status_to_string(ActiveHostStatus::Connected));
    }

    #[test]
    fn test_register_prefs_accepts_a_registry() {
        let registry = PrefRegistrySimple::new();
        ActiveHost::register_prefs(&registry);
        assert!(registry
            .registry()
            .get_registered_pref_type(ACTIVE_HOST_STATUS)
            .is_some());
    }
}
