// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/tether/gms_core_notifications_state_tracker_impl.{h,cc}`.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromeos_ash_s1::pa_log;
use chromeos_ash_s11::tether::scanned_device_info::ScannedDeviceInfo;
use chromeos_ash_s11::tether::tether_availability_operation_orchestrator::Observer as OrchestratorObserver;
use chromeos_ash_s4::remote_device_ref::RemoteDeviceRef;
use chromium_base::observers::ObserverList;
use components_safe_browsing_s10::gms_core_notifications_state_tracker::{
    GmsCoreNotificationsStateObserver, GmsCoreNotificationsStateTracker,
};

/// Whether `device_info_list` has a device with `device_id`.
fn contains_device_with_id(device_id: &str, device_info_list: &[ScannedDeviceInfo]) -> bool {
    device_info_list
        .iter()
        .any(|device_info| device_info.device_id == device_id)
}

/// `GetGmsCoreNotificationsDisabledDeviceNames`: the names of the map, in ID
/// order.
fn device_names(device_id_to_name_map: &BTreeMap<String, String>) -> Vec<String> {
    device_id_to_name_map.values().cloned().collect()
}

/// `ash::tether::GmsCoreNotificationsStateTrackerImpl`: keeps the names of the
/// hosts whose "Google Play Services" notifications are disabled, as the most
/// recent scans found them.
#[derive(Default)]
pub struct GmsCoreNotificationsStateTrackerImpl {
    observers: ObserverList<dyn GmsCoreNotificationsStateObserver>,
    /// `device_id_to_name_map_`: device ID to device name, in ID order. It is
    /// shared, so that an observer can read it when it is told of a change.
    device_id_to_name_map: Rc<RefCell<BTreeMap<String, String>>>,
}

impl GmsCoreNotificationsStateTrackerImpl {
    /// The constructor.
    pub fn new() -> Self {
        Self::default()
    }

    /// `SendDeviceNamesChangeEvent`: logs the list and tells the observers.
    fn send_device_names_change_event(&self) {
        let entries: Vec<String> = self
            .device_id_to_name_map
            .borrow()
            .iter()
            .map(|(device_id, name)| {
                format!(
                    "{{name: \"{name}\", id: \"{}\"}}",
                    RemoteDeviceRef::truncate_device_id_for_logs(device_id)
                )
            })
            .collect();
        pa_log!(
            Verbose,
            "GmsCore notifications disabled device list changed. Current list: [{}]",
            entries.join(",")
        );
        self.notify_gms_core_notification_state_changed();
    }
}

impl Drop for GmsCoreNotificationsStateTrackerImpl {
    /// The destructor clears the list, and tells the observers when it was not
    /// empty.
    fn drop(&mut self) {
        let was_empty = self.device_id_to_name_map.borrow().is_empty();
        self.device_id_to_name_map.borrow_mut().clear();
        if !was_empty {
            self.send_device_names_change_event();
        }
    }
}

impl GmsCoreNotificationsStateTracker for GmsCoreNotificationsStateTrackerImpl {
    fn observers(&self) -> &ObserverList<dyn GmsCoreNotificationsStateObserver> {
        &self.observers
    }

    /// `GetGmsCoreNotificationsDisabledDeviceNames`: the names, in ID order.
    fn get_gms_core_notifications_disabled_device_names(&self) -> Vec<String> {
        device_names(&self.device_id_to_name_map.borrow())
    }
}

impl OrchestratorObserver for GmsCoreNotificationsStateTrackerImpl {
    /// `OnTetherAvailabilityResponse`: adds the names found by this scan, and
    /// removes the entries that are no longer valid. The list is sent to the
    /// observers when it changed.
    fn on_tether_availability_response(
        &self,
        scanned_device_list_so_far: &[ScannedDeviceInfo],
        gms_core_notifications_disabled_devices: &[ScannedDeviceInfo],
        is_final_scan_result: bool,
    ) {
        let names_changed = {
            let mut map = self.device_id_to_name_map.borrow_mut();
            let old_size = map.len();
            // Insert all names gathered by this scan to `device_id_to_name_map`.
            for remote_device in gms_core_notifications_disabled_devices {
                map.insert(
                    remote_device.device_id.clone(),
                    remote_device.device_name.clone(),
                );
            }
            let mut names_changed = old_size < map.len();
            // Remove the entries that are no longer valid given the newest scan
            // results.
            map.retain(|device_id, _| {
                // A device has enabled notifications if it is included in the
                // list of scanned devices (only valid tether hosts are present in
                // the list).
                let device_enabled_notifications =
                    contains_device_with_id(device_id, scanned_device_list_so_far);
                // If this is the final scan result for this scan session and
                // `gms_core_notifications_disabled_devices` does not contain a
                // given device, the device was not found in the scan, and there is
                // no way of knowing whether that device has its notifications
                // enabled or not.
                let device_no_longer_found = is_final_scan_result
                    && !contains_device_with_id(device_id, gms_core_notifications_disabled_devices);
                if device_enabled_notifications || device_no_longer_found {
                    names_changed = true;
                    false
                } else {
                    true
                }
            });
            names_changed
        };
        if names_changed {
            self.send_device_names_change_event();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use chromeos_ash_s4::remote_device::RemoteDevice;
    use components_safe_browsing_s10::gms_core_notifications_state_tracker::GmsCoreNotificationsStateObserver;

    use super::*;

    const NUM_TEST_DEVICES: u8 = 3;

    /// The name of every test device: `kTestRemoteDeviceName` of the C++ test
    /// utilities.
    const TEST_DEVICE_NAME: &str = "remote device";

    /// `CreateTestDevices()`: the devices of `CreateRemoteDeviceRefListForTest`,
    /// with the device ID of each (the base64 of its public key) and the name
    /// "remote device".
    fn create_test_devices() -> Vec<ScannedDeviceInfo> {
        (0..NUM_TEST_DEVICES)
            .map(|i| {
                let public_key = format!("publicKey{i}");
                ScannedDeviceInfo::new(
                    &RemoteDevice::generate_device_id(public_key.as_bytes()),
                    TEST_DEVICE_NAME,
                    None,
                    false,
                    false,
                )
            })
            .collect()
    }

    /// `TestObserver`: records the names that the tracker has when it is told
    /// of a change. It reads the map of the tracker through the same function
    /// as `GetGmsCoreNotificationsDisabledDeviceNames`.
    struct TestObserver {
        device_id_to_name_map: Rc<RefCell<BTreeMap<String, String>>>,
        change_count: Cell<u32>,
        names_from_last_update: RefCell<Vec<String>>,
    }

    impl GmsCoreNotificationsStateObserver for TestObserver {
        fn on_gms_core_notification_state_changed(&self) {
            *self.names_from_last_update.borrow_mut() =
                device_names(&self.device_id_to_name_map.borrow());
            self.change_count.set(self.change_count.get() + 1);
        }
    }

    /// The fixture of `GmsCoreNotificationsStateTrackerImplTest`.
    struct Fixture {
        test_devices: Vec<ScannedDeviceInfo>,
        scanned_device_infos: Vec<ScannedDeviceInfo>,
        devices_to_send: Vec<ScannedDeviceInfo>,
        tracker: Option<GmsCoreNotificationsStateTrackerImpl>,
        observer: Rc<TestObserver>,
    }

    impl Fixture {
        fn new() -> Self {
            let tracker = GmsCoreNotificationsStateTrackerImpl::new();
            let observer = Rc::new(TestObserver {
                device_id_to_name_map: tracker.device_id_to_name_map.clone(),
                change_count: Cell::new(0),
                names_from_last_update: RefCell::new(Vec::new()),
            });
            let observer_dyn: Rc<dyn GmsCoreNotificationsStateObserver> = observer.clone();
            tracker.add_observer(&observer_dyn);
            Self {
                test_devices: create_test_devices(),
                scanned_device_infos: Vec::new(),
                devices_to_send: Vec::new(),
                tracker: Some(tracker),
                observer,
            }
        }

        fn tracker(&self) -> &GmsCoreNotificationsStateTrackerImpl {
            self.tracker.as_ref().expect("the tracker is alive")
        }

        fn receive_tether_availability_response(&self, is_final_scan_result: bool) {
            self.tracker().on_tether_availability_response(
                &self.scanned_device_infos,
                &self.devices_to_send,
                is_final_scan_result,
            );
        }

        fn add_scanned_tether_host(&mut self, scanned_device_info: &ScannedDeviceInfo) {
            // `DeviceStatus()` in C++: a default status, not an empty optional.
            self.scanned_device_infos.push(ScannedDeviceInfo::new(
                &scanned_device_info.device_id,
                &scanned_device_info.device_name,
                Some(chromium_proto::chromeos::ash::components::tether::proto::tether::DeviceStatus::default()),
                false,
                true,
            ));
        }

        fn verify_expected_names(&self, expected_names: &[&str], expected_change_count: u32) {
            assert_eq!(
                *self.observer.names_from_last_update.borrow(),
                expected_names
                    .iter()
                    .map(|name| name.to_string())
                    .collect::<Vec<_>>()
            );
            assert_eq!(self.observer.change_count.get(), expected_change_count);
        }

        fn name(&self, index: usize) -> &str {
            &self.test_devices[index].device_name
        }
    }

    #[test]
    fn test_tracking() {
        let mut f = Fixture::new();
        f.receive_tether_availability_response(false);
        f.verify_expected_names(&[], 0);

        // Add two devices and verify that they are now tracked.
        f.devices_to_send.push(f.test_devices[0].clone());
        f.receive_tether_availability_response(false);
        f.verify_expected_names(&[f.name(0)], 1);

        f.devices_to_send.push(f.test_devices[1].clone());
        f.receive_tether_availability_response(false);
        f.verify_expected_names(&[f.name(0), f.name(1)], 2);

        // Receive another response with the same list; this should not result in
        // an additional "state changed" event.
        f.receive_tether_availability_response(false);
        f.verify_expected_names(&[f.name(0), f.name(1)], 2);

        // End the scan session.
        f.receive_tether_availability_response(true);
        f.verify_expected_names(&[f.name(0), f.name(1)], 2);

        // Start a new session; since the previous session contains device 0 and
        // device 1, these devices should remain at least until the scan session
        // ends.
        f.devices_to_send.clear();
        f.receive_tether_availability_response(false);
        f.verify_expected_names(&[f.name(0), f.name(1)], 2);

        // Add two devices (one new and one from a previous session).
        f.devices_to_send.push(f.test_devices[0].clone());
        f.receive_tether_availability_response(false);
        f.verify_expected_names(&[f.name(0), f.name(1)], 2);

        f.devices_to_send.push(f.test_devices[2].clone());
        f.receive_tether_availability_response(false);
        f.verify_expected_names(&[f.name(0), f.name(1), f.name(2)], 3);

        // End the scan session; since device 1 was not present in this session,
        // it should be removed.
        f.receive_tether_availability_response(true);
        f.verify_expected_names(&[f.name(0), f.name(2)], 4);

        // Start another session (devices 0 and 2 should still be present).
        f.devices_to_send.clear();
        f.receive_tether_availability_response(false);
        f.verify_expected_names(&[f.name(0), f.name(2)], 4);

        // Add device 0 as a potential tether host. This removes it from the list
        // while the scan session has not yet ended.
        let device_0 = f.test_devices[0].clone();
        f.add_scanned_tether_host(&device_0);
        f.receive_tether_availability_response(false);
        f.verify_expected_names(&[f.name(2)], 5);

        // Keep device 2 in the list; since it already existed from the previous
        // scan session, no new event should have occurred.
        f.devices_to_send.push(f.test_devices[2].clone());
        f.receive_tether_availability_response(false);
        f.verify_expected_names(&[f.name(2)], 5);

        // End the scan session.
        f.receive_tether_availability_response(true);
        f.verify_expected_names(&[f.name(2)], 5);

        // Now, destroy the tracker; this results in one more change event.
        f.tracker = None;
        f.verify_expected_names(&[], 6);
    }

    #[test]
    fn test_tracking_same_name() {
        let mut f = Fixture::new();
        f.receive_tether_availability_response(false);
        f.verify_expected_names(&[], 0);

        // Add device 0.
        f.devices_to_send.push(f.test_devices[0].clone());
        f.receive_tether_availability_response(false);
        f.verify_expected_names(&[f.name(0)], 1);

        // Add the updated device 1. Both names are sent in the event, even though
        // they are the same name.
        f.devices_to_send.push(ScannedDeviceInfo::new(
            &f.test_devices[1].device_id,
            &f.test_devices[0].device_name,
            None,
            false,
            false,
        ));
        f.receive_tether_availability_response(false);
        f.verify_expected_names(&[f.name(0), f.name(0)], 2);

        f.tracker = None;
        f.verify_expected_names(&[], 3);
    }
}
