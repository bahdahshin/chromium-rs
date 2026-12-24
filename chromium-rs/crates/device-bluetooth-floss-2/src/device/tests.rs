// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests for the device state machine. The expected values are read from the
//! C++ in `bluetooth_device_floss.cc`. The fake host records the requests
//! that the device makes, so the tests can check them.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::time::TimeDelta;

use super::*;
use crate::types::{
    AddressType, BluetoothTransport, BondState, BtifStatus, ConnectErrorCode, ConnectionLatency,
    DeviceType, FlossAddressType, FlossDeviceType, FlossTransport, GattStatus, VendorIdSource,
    VendorProductInfo,
};

type Log = Rc<RefCell<Vec<String>>>;

/// Records every host call as a string in order.
struct FakeHost {
    log: Log,
    paired_connection_state: bool,
    status_map_error: ConnectErrorCode,
}

impl DeviceHost for FakeHost {
    fn is_connection_paired(&self, connection_state: u32) -> bool {
        // Treat connection state 7 (paired both) as paired, as Floss does.
        self.paired_connection_state && connection_state == 7
    }
    fn btif_status_to_connect_error_code(&self, status: BtifStatus) -> ConnectErrorCode {
        self.log.borrow_mut().push(format!("map_status {status:?}"));
        self.status_map_error
    }
    fn notify_device_changed(&mut self) {
        self.log.borrow_mut().push("notify_device_changed".into());
    }
    fn notify_gatt_services_discovered(&mut self) {
        self.log
            .borrow_mut()
            .push("notify_gatt_services_discovered".into());
    }
    fn notify_gatt_needs_discovery(&mut self) {
        self.log
            .borrow_mut()
            .push("notify_gatt_needs_discovery".into());
    }
    fn start_connection_timer(&mut self, timeout: TimeDelta) {
        self.log
            .borrow_mut()
            .push(format!("start_timer {}", timeout.in_secs_f64()));
    }
    fn stop_connection_timer(&mut self) {
        self.log.borrow_mut().push("stop_timer".into());
    }
    fn did_connect_gatt(&mut self, error: Option<ConnectErrorCode>) {
        self.log
            .borrow_mut()
            .push(format!("did_connect_gatt {error:?}"));
    }
    fn create_bond(&mut self, transport: FlossTransport) {
        self.log
            .borrow_mut()
            .push(format!("create_bond {transport:?}"));
    }
    fn connect_all_enabled_profiles(&mut self) {
        self.log.borrow_mut().push("connect_profiles".into());
    }
    fn disconnect_all_enabled_profiles(&mut self) {
        self.log.borrow_mut().push("disconnect_profiles".into());
    }
    fn remove_bond(&mut self) {
        self.log.borrow_mut().push("remove_bond".into());
    }
    fn cancel_bond_process(&mut self) {
        self.log.borrow_mut().push("cancel_bond".into());
    }
    fn set_pin(&mut self, pin: Vec<u8>) {
        self.log.borrow_mut().push(format!("set_pin {pin:?}"));
    }
    fn set_pairing_confirmation(&mut self, accept: bool) {
        self.log.borrow_mut().push(format!("confirm {accept}"));
    }
    fn begin_reliable_write(&mut self) {
        self.log.borrow_mut().push("begin_reliable".into());
    }
    fn end_reliable_write(&mut self, execute: bool) {
        self.log
            .borrow_mut()
            .push(format!("end_reliable {execute}"));
    }
    fn connect_gatt(&mut self, is_direct: bool) {
        self.log
            .borrow_mut()
            .push(format!("connect_gatt direct={is_direct}"));
    }
    fn disconnect_gatt(&mut self) {
        self.log.borrow_mut().push("disconnect_gatt".into());
    }
    fn discover_all_services(&mut self) {
        self.log.borrow_mut().push("discover_all".into());
    }
    fn discover_service_by_uuid(&mut self, uuid: &str) {
        self.log.borrow_mut().push(format!("discover_uuid {uuid}"));
    }
    fn configure_mtu(&mut self, mtu: i32) {
        self.log.borrow_mut().push(format!("mtu {mtu}"));
    }
    fn request_remote_property(&mut self, property: RemoteProperty) {
        self.log.borrow_mut().push(format!("read {property:?}"));
    }
    fn record_forget_result(&mut self, success: bool) {
        self.log
            .borrow_mut()
            .push(format!("forget_result {success}"));
    }
    fn record_user_initiated_disconnect_result(
        &mut self,
        success: bool,
        transport: BluetoothTransport,
    ) {
        self.log
            .borrow_mut()
            .push(format!("disconnect_result {success} {transport:?}"));
    }
}

fn device_with(paired_connection_state: bool) -> (BluetoothDeviceFloss, Log) {
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    let host = FakeHost {
        log: log.clone(),
        paired_connection_state,
        status_map_error: ConnectErrorCode::AuthFailed,
    };
    let device = BluetoothDeviceFloss::new(
        Box::new(host),
        FlossDeviceId {
            address: "AA:BB".into(),
            name: "headset".into(),
        },
    );
    (device, log)
}

fn device() -> (BluetoothDeviceFloss, Log) {
    device_with(false)
}

/// A connect callback that records its result. `None` means not called yet.
fn connect_cb() -> (ConnectCallback, Rc<Cell<Option<Option<ConnectErrorCode>>>>) {
    let result = Rc::new(Cell::new(None));
    let sink = result.clone();
    (Box::new(move |e| sink.set(Some(e))), result)
}

fn closure_flag() -> (OnceClosure, Rc<Cell<bool>>) {
    let flag = Rc::new(Cell::new(false));
    let sink = flag.clone();
    (Box::new(move || sink.set(true)), flag)
}

fn entries(log: &Log) -> Vec<String> {
    log.borrow().clone()
}

#[test]
fn connection_parameters_match_the_cpp_table() {
    let low = connection_parameters(ConnectionLatency::Low);
    assert_eq!(
        (
            low.min_interval,
            low.max_interval,
            low.min_ce_len,
            low.max_ce_len
        ),
        (6, 6, 12, 12)
    );
    let medium = connection_parameters(ConnectionLatency::Medium);
    assert_eq!(
        (
            medium.min_interval,
            medium.max_interval,
            medium.min_ce_len,
            medium.max_ce_len
        ),
        (40, 56, 80, 112)
    );
    let high = connection_parameters(ConnectionLatency::High);
    assert_eq!(
        (
            high.min_interval,
            high.max_interval,
            high.min_ce_len,
            high.max_ce_len
        ),
        (80, 100, 160, 200)
    );
    assert_eq!(high.latency, 0);
    assert_eq!(high.timeout, 2000);
}

#[test]
fn constants_match_the_cpp() {
    assert_eq!(MAX_MTU_SIZE, 517);
    assert_eq!(DEFAULT_CONNECT_TIMEOUT, TimeDelta::from_secs(10));
}

#[test]
fn getters_return_the_constructor_values() {
    let (dev, _) = device();
    assert_eq!(dev.address(), "AA:BB");
    assert_eq!(dev.name(), Some("headset"));
    assert_eq!(dev.transport(), BluetoothTransport::Classic);
    assert_eq!(dev.address_type(), AddressType::Unknown);
    assert_eq!(dev.vendor_id_source(), VendorIdSource::Unknown);
    assert!(!dev.is_connected());
    assert!(!dev.is_gatt_connected());
    assert!(!dev.is_connecting());
    assert!(!dev.is_bonded());
    assert_eq!(dev.inquiry_tx_power(), None);
    assert!(!dev.is_gatt_services_discovery_complete());
    assert!(!dev.has_read_properties());
    assert_eq!(dev.properties_state(), PropertiesState::NOT_READ);
    assert_eq!(
        dev.as_floss_device_id(),
        FlossDeviceId {
            address: "AA:BB".into(),
            name: "headset".into()
        }
    );
}

#[test]
fn empty_name_is_none_and_set_name_replaces_it() {
    let (mut dev, _) = device();
    dev.set_name("");
    assert_eq!(dev.name(), None);
    dev.set_name("x");
    assert_eq!(dev.name(), Some("x"));
}

#[test]
fn connectable_except_human_interface_types() {
    let (dev, _) = device();
    assert!(!dev.is_connectable(DeviceType::Peripheral));
    assert!(!dev.is_connectable(DeviceType::Joystick));
    assert!(!dev.is_connectable(DeviceType::Keyboard));
    assert!(!dev.is_connectable(DeviceType::Mouse));
    assert!(!dev.is_connectable(DeviceType::KeyboardMouseCombo));
    assert!(dev.is_connectable(DeviceType::Other));
}

#[test]
fn connection_info_defaults_missing_values_to_zero() {
    let (dev, _) = device();
    let info = dev.connection_info(Some(-40), None);
    assert_eq!(
        info,
        ConnectionInfo {
            rssi: -40,
            transmit_power: 0,
            max_transmit_power: 0
        }
    );
}

#[test]
fn pin_code_is_sent_as_string_bytes() {
    let (mut dev, log) = device();
    dev.set_pin_code("1A");
    assert_eq!(entries(&log), vec!["set_pin [49, 65]".to_string()]);
}

#[test]
fn passkey_is_not_sent() {
    let (mut dev, log) = device();
    dev.set_passkey(1234);
    assert!(entries(&log).is_empty());
}

#[test]
fn confirm_and_reject_send_the_answer() {
    let (mut dev, log) = device();
    dev.confirm_pairing();
    dev.reject_pairing();
    assert_eq!(entries(&log), vec!["confirm true", "confirm false"]);
}

#[test]
fn connect_without_delegate_goes_straight_to_profiles() {
    let (mut dev, log) = device();
    let (cb, result) = connect_cb();
    dev.connect(None, cb);
    assert_eq!(result.get(), None, "the callback waits for the profiles");
    assert_eq!(
        entries(&log),
        vec![
            "notify_device_changed",
            "start_timer 10",
            "connect_profiles"
        ]
    );
    assert!(dev.is_connecting());
}

#[test]
fn connect_while_in_progress_fails_at_once() {
    let (mut dev, _) = device();
    let (cb1, _r1) = connect_cb();
    dev.connect(None, cb1);
    let (cb2, r2) = connect_cb();
    dev.connect(None, cb2);
    assert_eq!(r2.get(), Some(Some(ConnectErrorCode::InProgress)));
}

#[test]
fn connect_when_already_connected_fails_at_once() {
    let (mut dev, _) = device();
    let (cb, _r) = connect_cb();
    dev.connect(None, cb);
    // The link comes up while profiles connect, which completes the connect.
    dev.set_is_connected(true);
    let (cb2, r2) = connect_cb();
    dev.connect(None, cb2);
    assert_eq!(r2.get(), Some(Some(ConnectErrorCode::AlreadyConnected)));
}

#[test]
fn connect_with_delegate_creates_bond_first() {
    let (mut dev, log) = device();
    let (cb, result) = connect_cb();
    dev.connect_classic(Some(Box::new(NoopPairing)), cb);
    assert!(dev.pairing().is_some());
    assert_eq!(entries(&log), vec!["create_bond BrEdr"]);
    assert_eq!(result.get(), None);
}

#[test]
fn bonding_in_progress_then_bonded_starts_profiles() {
    let (mut dev, log) = device();
    let (cb, result) = connect_cb();
    dev.connect(Some(Box::new(NoopPairing)), cb);
    log.borrow_mut().clear();
    dev.set_bond_state(BondState::BondingInProgress, None);
    dev.set_bond_state(BondState::Bonded, None);
    assert_eq!(
        entries(&log),
        vec![
            "notify_device_changed",
            "notify_device_changed",
            "start_timer 10",
            "connect_profiles"
        ]
    );
    assert_eq!(result.get(), None);
    assert!(dev.is_bonded());
}

#[test]
fn bond_failure_through_status_completes_connect_with_mapped_error() {
    let (mut dev, log) = device();
    let (cb, result) = connect_cb();
    dev.connect(Some(Box::new(NoopPairing)), cb);
    log.borrow_mut().clear();
    dev.on_create_bond_status(Ok(BtifStatus::AuthRejected));
    assert_eq!(entries(&log), vec!["map_status AuthRejected", "stop_timer"]);
    assert_eq!(result.get(), Some(Some(ConnectErrorCode::AuthFailed)));
    assert!(dev.pairing().is_none(), "the pairing is dropped at the end");
}

#[test]
fn create_bond_bool_false_fails_the_connect() {
    let (mut dev, _) = device();
    let (cb, result) = connect_cb();
    dev.connect(Some(Box::new(NoopPairing)), cb);
    dev.on_create_bond_bool(Ok(false));
    assert_eq!(result.get(), Some(Some(ConnectErrorCode::Failed)));
}

#[test]
fn create_bond_bool_true_keeps_waiting() {
    let (mut dev, _) = device();
    let (cb, result) = connect_cb();
    dev.connect(Some(Box::new(NoopPairing)), cb);
    dev.on_create_bond_bool(Ok(true));
    assert_eq!(result.get(), None);
}

#[test]
fn create_bond_dbus_error_gives_unknown_or_failed() {
    let (mut dev, _) = device();
    let (cb, result) = connect_cb();
    dev.connect(Some(Box::new(NoopPairing)), cb);
    dev.on_create_bond_status(Err("bus".into()));
    assert_eq!(result.get(), Some(Some(ConnectErrorCode::Unknown)));

    let (mut dev2, _) = device();
    let (cb2, result2) = connect_cb();
    dev2.connect(Some(Box::new(NoopPairing)), cb2);
    dev2.on_create_bond_bool(Err("bus".into()));
    assert_eq!(result2.get(), Some(Some(ConnectErrorCode::Failed)));
}

#[test]
fn already_paired_connects_without_pairing() {
    let (mut dev, log) = device_with(true);
    dev.set_connection_state(7);
    assert!(dev.is_paired());
    let (cb, _r) = connect_cb();
    dev.connect(Some(Box::new(NoopPairing)), cb);
    assert!(dev.pairing().is_none());
    assert!(entries(&log).contains(&"connect_profiles".to_string()));
    assert!(!entries(&log).iter().any(|e| e.starts_with("create_bond")));
}

#[test]
fn link_down_during_connect_reports_device_unconnected() {
    let (mut dev, _) = device();
    let (cb, result) = connect_cb();
    dev.connect(None, cb);
    dev.set_is_connected(false);
    assert_eq!(
        result.get(),
        Some(Some(ConnectErrorCode::DeviceUnconnected))
    );
}

#[test]
fn link_up_while_profiles_connecting_completes_connect() {
    let (mut dev, _) = device();
    let (cb, result) = connect_cb();
    dev.connect(None, cb);
    dev.set_is_connected(true);
    assert_eq!(result.get(), Some(None));
    assert!(dev.is_connected());
    assert!(!dev.is_connecting());
}

#[test]
fn profiles_reply_ok_while_link_is_up_completes_connect() {
    let (mut dev, _) = device();
    // The link is already up before the connect starts, so Floss sends no
    // profile event. The successful reply has to finish the connect.
    dev.set_is_connected(true);
    let (cb, result) = connect_cb();
    dev.connect(None, cb);
    assert_eq!(result.get(), None);
    dev.on_connect_all_enabled_profiles_void(Ok(()));
    assert_eq!(result.get(), Some(None));
    assert!(!dev.is_connecting());
}

#[test]
fn profiles_reply_ok_without_link_keeps_waiting() {
    let (mut dev, _) = device();
    let (cb, result) = connect_cb();
    dev.connect(None, cb);
    dev.on_connect_all_enabled_profiles_void(Ok(()));
    assert_eq!(result.get(), None);
    assert!(dev.is_connecting());
}

#[test]
fn profiles_reply_error_fails_with_unknown() {
    let (mut dev, _) = device();
    let (cb, result) = connect_cb();
    dev.connect(None, cb);
    dev.on_connect_all_enabled_profiles_void(Err("boom".into()));
    assert_eq!(result.get(), Some(Some(ConnectErrorCode::Unknown)));
}

#[test]
fn profiles_status_reply_maps_error_and_ignores_success() {
    let (mut dev, _) = device();
    let (cb, result) = connect_cb();
    dev.connect(None, cb);
    dev.on_connect_all_enabled_profiles_status(Ok(BtifStatus::Success));
    assert_eq!(result.get(), None);
    dev.on_connect_all_enabled_profiles_status(Ok(BtifStatus::DeviceNotFound));
    assert_eq!(result.get(), Some(Some(ConnectErrorCode::AuthFailed)));
}

#[test]
fn device_connection_timeout_is_ignored() {
    let (mut dev, log) = device();
    let (cb, result) = connect_cb();
    dev.connect(None, cb);
    log.borrow_mut().clear();
    dev.on_device_connection_failed(BtifStatus::Timeout);
    assert!(entries(&log).is_empty());
    assert_eq!(result.get(), None);
}

#[test]
fn device_connection_failure_other_than_timeout_fails_connect() {
    let (mut dev, _) = device();
    let (cb, result) = connect_cb();
    dev.connect(None, cb);
    dev.on_device_connection_failed(BtifStatus::Fail);
    assert_eq!(result.get(), Some(Some(ConnectErrorCode::AuthFailed)));
}

#[test]
fn connection_timer_reports_non_auth_timeout() {
    let (mut dev, _) = device();
    let (cb, result) = connect_cb();
    dev.connect(None, cb);
    dev.on_connection_incomplete();
    assert_eq!(result.get(), Some(Some(ConnectErrorCode::NonAuthTimeout)));
}

#[test]
fn disconnect_records_result_and_returns_success() {
    let (mut dev, log) = device();
    dev.disconnect();
    assert!(dev.on_disconnect_all_enabled_profiles(Ok(())));
    assert!(!dev.on_disconnect_all_enabled_profiles(Err("x".into())));
    assert_eq!(
        entries(&log),
        vec![
            "disconnect_profiles",
            "disconnect_result true Classic",
            "disconnect_result false Classic"
        ]
    );
}

#[test]
fn forget_records_success_only_for_true() {
    let (mut dev, log) = device();
    dev.forget();
    dev.on_remove_bond(Ok(true));
    dev.on_remove_bond(Ok(false));
    dev.on_remove_bond(Err("x".into()));
    assert_eq!(
        entries(&log),
        vec![
            "remove_bond",
            "forget_result true",
            "forget_result false",
            "forget_result false"
        ]
    );
}

#[test]
fn cancel_pairing_cancels_and_asks_floss() {
    let (mut dev, log) = device();
    let cancelled = Rc::new(Cell::new(false));
    dev.begin_pairing(Box::new(TrackingPairing {
        cancelled: cancelled.clone(),
        active: Rc::new(Cell::new(false)),
    }));
    dev.cancel_pairing();
    assert!(cancelled.get());
    assert_eq!(entries(&log), vec!["cancel_bond"]);
}

#[test]
fn cancel_bond_reply_resets_pairing_only_when_inactive() {
    let (mut dev, _) = device();
    let active = Rc::new(Cell::new(true));
    dev.begin_pairing(Box::new(TrackingPairing {
        cancelled: Rc::new(Cell::new(false)),
        active: active.clone(),
    }));
    dev.on_cancel_bond_process();
    assert!(dev.pairing().is_some(), "still active, so kept");
    active.set(false);
    dev.on_cancel_bond_process();
    assert!(dev.pairing().is_none());
}

#[test]
fn pairing_expectation_is_reported() {
    let (mut dev, _) = device();
    assert!(!dev.expecting_pin_code());
    dev.begin_pairing(Box::new(FixedExpectation(PairingExpectation::PinCode)));
    assert!(dev.expecting_pin_code());
    assert!(!dev.expecting_passkey());
    assert!(!dev.expecting_confirmation());
    dev.begin_pairing(Box::new(FixedExpectation(PairingExpectation::Passkey)));
    assert!(dev.expecting_passkey());
    dev.begin_pairing(Box::new(FixedExpectation(PairingExpectation::Confirmation)));
    assert!(dev.expecting_confirmation());
}

#[test]
fn set_is_connected_true_moves_connection_state_to_connected_only() {
    let (mut dev, _) = device();
    dev.set_is_connected(true);
    assert!(dev.is_connected());
    // Pairing check reads the connection state. Connected-only is 1, so it is
    // not paired.
    assert!(!dev.is_paired());
}

#[test]
fn set_is_connected_false_resets_connection_state_to_disconnected() {
    let (mut dev, _) = device_with(true);
    dev.set_connection_state(7);
    dev.set_is_connected(false);
    assert!(!dev.is_connected());
    // The connection state is now 0, so the fake host does not call it paired.
    assert!(!dev.is_paired());
}

#[test]
fn gatt_connect_is_direct_only_first_time_or_unbonded() {
    let (mut dev, log) = device();
    dev.create_gatt_connection(None);
    assert!(dev.is_connecting());
    assert!(entries(&log).contains(&"connect_gatt direct=true".to_string()));
}

#[test]
fn gatt_connect_on_bonded_device_after_first_is_not_direct() {
    let (mut dev, log) = device();
    dev.create_gatt_connection(None);
    dev.gatt_client_connection_state(GattStatus::Success, false, "AA:BB");
    dev.set_bond_state(BondState::Bonded, None);
    log.borrow_mut().clear();
    dev.create_gatt_connection(None);
    assert_eq!(
        entries(&log),
        vec!["notify_device_changed", "connect_gatt direct=false"]
    );
}

#[test]
fn gatt_connect_on_unbonded_device_is_direct_again() {
    let (mut dev, log) = device();
    dev.create_gatt_connection(None);
    dev.gatt_client_connection_state(GattStatus::Success, false, "AA:BB");
    log.borrow_mut().clear();
    dev.create_gatt_connection(None);
    assert_eq!(
        entries(&log),
        vec!["notify_device_changed", "connect_gatt direct=true"]
    );
}

#[test]
fn gatt_connected_event_asks_for_mtu() {
    let (mut dev, log) = device();
    dev.create_gatt_connection(None);
    log.borrow_mut().clear();
    dev.gatt_client_connection_state(GattStatus::Success, true, "AA:BB");
    assert!(dev.is_gatt_connected());
    assert_eq!(entries(&log), vec!["notify_device_changed", "mtu 517"]);
}

#[test]
fn gatt_disconnect_with_error_status_reports_unknown() {
    let (mut dev, log) = device();
    dev.create_gatt_connection(None);
    log.borrow_mut().clear();
    dev.gatt_client_connection_state(GattStatus::Error, false, "AA:BB");
    assert!(!dev.is_gatt_connected());
    assert_eq!(
        entries(&log),
        vec!["notify_device_changed", "did_connect_gatt Some(Unknown)"]
    );
}

#[test]
fn gatt_event_for_another_address_is_ignored() {
    let (mut dev, log) = device();
    dev.gatt_client_connection_state(GattStatus::Success, true, "other");
    assert!(log.borrow().is_empty());
    assert!(!dev.is_gatt_connected());
}

#[test]
fn gatt_connect_failure_marks_disconnected() {
    let (mut dev, _) = device();
    dev.create_gatt_connection(None);
    dev.on_connect_gatt(Err("x".into()));
    assert!(!dev.is_gatt_connected());
    assert!(!dev.is_connecting());
}

#[test]
fn configure_mtu_discovers_by_uuid_when_searching_for_one() {
    let (mut dev, log) = device();
    dev.create_gatt_connection(Some("0000180f".into()));
    log.borrow_mut().clear();
    dev.gatt_configure_mtu("AA:BB");
    assert_eq!(
        entries(&log),
        vec!["discover_uuid 0000180f", "did_connect_gatt None"]
    );
}

#[test]
fn configure_mtu_discovers_all_when_not_resolved() {
    let (mut dev, log) = device();
    dev.create_gatt_connection(None);
    log.borrow_mut().clear();
    dev.gatt_configure_mtu("AA:BB");
    assert_eq!(entries(&log), vec!["discover_all", "did_connect_gatt None"]);
}

#[test]
fn configure_mtu_skips_discovery_when_already_resolved() {
    let (mut dev, log) = device();
    dev.create_gatt_connection(None);
    assert_eq!(
        dev.gatt_search_complete("AA:BB", true),
        GattSearchOutcome::Resolved
    );
    log.borrow_mut().clear();
    dev.gatt_configure_mtu("AA:BB");
    assert_eq!(entries(&log), vec!["did_connect_gatt None"]);
}

#[test]
fn search_complete_outcomes() {
    let (mut dev, log) = device();
    assert_eq!(
        dev.gatt_search_complete("other", true),
        GattSearchOutcome::Ignored
    );
    assert_eq!(
        dev.gatt_search_complete("AA:BB", false),
        GattSearchOutcome::Failed
    );
    assert!(!dev.is_gatt_services_discovery_complete());
    assert_eq!(
        dev.gatt_search_complete("AA:BB", true),
        GattSearchOutcome::Resolved
    );
    assert!(dev.is_gatt_services_discovery_complete());
    dev.gatt_services_replaced();
    assert_eq!(entries(&log), vec!["notify_gatt_services_discovered"]);
}

#[test]
fn services_discovered_flag_notifies_only_on_change() {
    let (mut dev, log) = device();
    dev.set_gatt_services_discovery_complete(true);
    dev.set_gatt_services_discovery_complete(true);
    assert_eq!(entries(&log), vec!["notify_gatt_services_discovered"]);
    dev.set_gatt_services_discovery_complete(false);
    assert!(!dev.is_gatt_services_discovery_complete());
}

#[test]
fn upgrade_to_full_discovery_needs_a_search_uuid() {
    let (mut dev, log) = device();
    dev.upgrade_to_full_discovery();
    assert!(entries(&log).is_empty());

    dev.create_gatt_connection(Some("uuid".into()));
    dev.gatt_search_complete("AA:BB", true);
    assert!(!dev.is_gatt_services_discovery_complete());
    log.borrow_mut().clear();
    dev.upgrade_to_full_discovery();
    assert_eq!(entries(&log), vec!["discover_all"]);
    assert!(!dev.is_gatt_services_discovery_complete());
}

#[test]
fn disconnect_gatt_clears_resolved_flag() {
    let (mut dev, log) = device();
    dev.set_gatt_services_discovery_complete(true);
    dev.disconnect_gatt();
    assert!(!dev.is_gatt_services_discovery_complete());
    assert!(entries(&log).contains(&"disconnect_gatt".to_string()));
}

#[test]
fn set_connection_latency_error_before_reply_runs_error() {
    let (mut dev, _) = device();
    let (cb, cb_flag) = closure_flag();
    let (err, err_flag) = closure_flag();
    dev.on_set_connection_latency(Err("x".into()), cb, err);
    assert!(!cb_flag.get());
    assert!(err_flag.get());
}

#[test]
fn set_connection_latency_completes_on_gatt_update() {
    let (mut dev, _) = device();
    let (cb, cb_flag) = closure_flag();
    let (err, err_flag) = closure_flag();
    dev.on_set_connection_latency(Ok(()), cb, err);
    dev.gatt_connection_updated("AA:BB", true);
    assert!(cb_flag.get());
    assert!(!err_flag.get());
}

#[test]
fn set_connection_latency_failure_on_gatt_update_runs_error() {
    let (mut dev, _) = device();
    let (cb, cb_flag) = closure_flag();
    let (err, err_flag) = closure_flag();
    dev.on_set_connection_latency(Ok(()), cb, err);
    dev.gatt_connection_updated("AA:BB", false);
    assert!(!cb_flag.get());
    assert!(err_flag.get());
}

#[test]
fn newer_latency_request_fails_the_older_pending_one() {
    let (mut dev, _) = device();
    let (cb1, cb1_flag) = closure_flag();
    let (err1, err1_flag) = closure_flag();
    dev.on_set_connection_latency(Ok(()), cb1, err1);
    let (cb2, cb2_flag) = closure_flag();
    let (err2, _err2_flag) = closure_flag();
    dev.on_set_connection_latency(Ok(()), cb2, err2);
    assert!(err1_flag.get(), "the older request gets its error");
    assert!(!cb1_flag.get());
    dev.gatt_connection_updated("AA:BB", true);
    assert!(cb2_flag.get());
}

#[test]
fn gatt_update_for_other_address_is_ignored() {
    let (mut dev, _) = device();
    let (cb, cb_flag) = closure_flag();
    let (err, _) = closure_flag();
    dev.on_set_connection_latency(Ok(()), cb, err);
    dev.gatt_connection_updated("other", true);
    assert!(!cb_flag.get());
}

#[test]
fn reliable_write_begins_once() {
    let (mut dev, log) = device();
    dev.begin_reliable_write();
    dev.begin_reliable_write();
    assert_eq!(entries(&log), vec!["begin_reliable"]);
}

#[test]
fn execute_write_needs_reliable_write() {
    let (mut dev, log) = device();
    assert_eq!(dev.begin_execute_write(true), Err(GattErrorCode::Failed));
    assert!(entries(&log).is_empty());
}

#[test]
fn execute_write_ok_sends_end_reliable_write() {
    let (mut dev, log) = device();
    dev.begin_reliable_write();
    log.borrow_mut().clear();
    assert_eq!(dev.begin_execute_write(false), Ok(()));
    assert_eq!(entries(&log), vec!["end_reliable false"]);
}

#[test]
fn execute_write_reply_and_status_callbacks() {
    let (mut dev, _) = device();
    dev.begin_reliable_write();
    assert!(dev.begin_execute_write(true).is_ok());

    let (cb, cb_flag) = closure_flag();
    let err_seen = Rc::new(Cell::new(None));
    let sink = err_seen.clone();
    dev.on_execute_write(Ok(()), cb, Box::new(move |e| sink.set(Some(e))));
    // A status other than success uses the status-to-error mapping.
    dev.gatt_execute_write("AA:BB", GattStatus::ReadNotPermitted);
    assert_eq!(err_seen.get(), Some(GattErrorCode::NotPermitted));
    assert!(!cb_flag.get());
    // The pending write is gone, so a second status does nothing.
    dev.gatt_execute_write("AA:BB", GattStatus::Success);
    assert!(!cb_flag.get());
}

#[test]
fn execute_write_success_runs_callback() {
    let (mut dev, _) = device();
    dev.begin_reliable_write();
    assert!(dev.begin_execute_write(true).is_ok());
    let (cb, cb_flag) = closure_flag();
    dev.on_execute_write(Ok(()), cb, Box::new(|_| {}));
    dev.gatt_execute_write("AA:BB", GattStatus::Success);
    assert!(cb_flag.get());
}

#[test]
fn execute_write_reply_error_runs_failed() {
    let (mut dev, _) = device();
    dev.begin_reliable_write();
    assert!(dev.begin_execute_write(true).is_ok());
    let seen = Rc::new(Cell::new(None));
    let sink = seen.clone();
    dev.on_execute_write(
        Err("x".into()),
        Box::new(|| {}),
        Box::new(move |e| sink.set(Some(e))),
    );
    assert_eq!(seen.get(), Some(GattErrorCode::Failed));
}

#[test]
fn second_execute_write_while_pending_is_in_progress() {
    let (mut dev, _) = device();
    dev.begin_reliable_write();
    assert!(dev.begin_execute_write(true).is_ok());
    dev.on_execute_write(Ok(()), Box::new(|| {}), Box::new(|_| {}));
    assert_eq!(
        dev.begin_execute_write(false),
        Err(GattErrorCode::InProgress)
    );
}

#[test]
fn remote_type_maps_to_transport() {
    let (mut dev, _) = device();
    assert!(dev.on_get_remote_type(Ok(FlossDeviceType::Ble)));
    assert_eq!(dev.transport(), BluetoothTransport::Le);
    dev.on_get_remote_type(Ok(FlossDeviceType::Dual));
    assert_eq!(dev.transport(), BluetoothTransport::Dual);
    dev.on_get_remote_type(Ok(FlossDeviceType::Unknown));
    assert_eq!(dev.transport(), BluetoothTransport::Classic);
    dev.on_get_remote_type(Ok(FlossDeviceType::Ble));
    dev.on_get_remote_type(Err("x".into()));
    assert_eq!(
        dev.transport(),
        BluetoothTransport::Le,
        "an error leaves it"
    );
}

#[test]
fn remote_address_type_mapping() {
    let (mut dev, _) = device();
    dev.on_get_remote_address_type(Ok(FlossAddressType::PublicId));
    assert_eq!(dev.address_type(), AddressType::Public);
    dev.on_get_remote_address_type(Ok(FlossAddressType::RandomId));
    assert_eq!(dev.address_type(), AddressType::Random);
    dev.on_get_remote_address_type(Ok(FlossAddressType::Anonymous));
    assert_eq!(dev.address_type(), AddressType::Unknown);
}

#[test]
fn vendor_source_above_max_becomes_unknown() {
    let (mut dev, _) = device();
    let vpi = VendorProductInfo {
        vendor_id_src: 9,
        vendor_id: 0x1234,
        product_id: 0x5678,
        version: 0x9abc,
    };
    dev.on_get_remote_vendor_product_info(Ok(vpi));
    assert_eq!(dev.vendor_id_source(), VendorIdSource::Unknown);
    assert_eq!(dev.vendor_id(), 0x1234);
    assert_eq!(dev.product_id(), 0x5678);
    assert_eq!(dev.device_id(), 0x9abc);

    let vpi2 = VendorProductInfo {
        vendor_id_src: 2,
        ..vpi
    };
    dev.on_get_remote_vendor_product_info(Ok(vpi2));
    assert_eq!(dev.vendor_id_source(), VendorIdSource::Usb);
}

#[test]
fn class_appearance_uuids_are_stored() {
    let (mut dev, _) = device();
    dev.on_get_remote_class(Ok(0x240404));
    dev.on_get_remote_appearance(Ok(0x03c1));
    dev.on_get_remote_uuids(Ok(vec!["b".into(), "a".into(), "a".into()]));
    assert_eq!(dev.bluetooth_class(), 0x240404);
    assert_eq!(dev.appearance(), 0x03c1);
    let uuids: Vec<&str> = dev.uuids().iter().map(String::as_str).collect();
    assert_eq!(uuids, vec!["a", "b"]);
    // An error keeps the old value.
    dev.on_get_remote_class(Err("x".into()));
    assert_eq!(dev.bluetooth_class(), 0x240404);
}

#[test]
fn remote_bond_state_error_does_not_run_callback() {
    let (mut dev, _) = device();
    assert!(!dev.on_get_remote_bond_state(Err("x".into())));
    assert!(dev.on_get_remote_bond_state(Ok(2)));
    assert!(dev.is_bonded());
}

#[test]
fn remote_connection_state_error_does_not_run_callback() {
    let (mut dev, _) = device();
    assert!(!dev.on_get_remote_connection_state(Err("x".into())));
    assert!(dev.on_get_remote_connection_state(Ok(1)));
    assert!(dev.is_connected());
    assert!(dev.on_get_remote_connection_state(Ok(0)));
    assert!(!dev.is_connected());
}

#[test]
fn property_reads_complete_after_all_replies() {
    let (mut dev, log) = device();
    let (done, done_flag) = closure_flag();
    dev.initialize_device_properties(PropertiesState::TRIGGERED_BY_BOTH, done);
    assert!(dev.is_reading_properties());
    assert_eq!(log.borrow().len(), 8, "one D-Bus read per property");
    let reads = entries(&log);
    assert_eq!(reads.first().map(String::as_str), Some("read Type"));
    assert_eq!(
        reads.get(7).map(String::as_str),
        Some("read ConnectionState")
    );

    // A second start while reading is dropped, and does not send reads.
    let (other, other_flag) = closure_flag();
    dev.initialize_device_properties(PropertiesState::TRIGGERED_BY_SCAN, other);
    assert_eq!(log.borrow().len(), 8);

    for _ in 0..7 {
        dev.trigger_init_device_properties_callback();
        assert!(!done_flag.get());
    }
    dev.trigger_init_device_properties_callback();
    assert!(done_flag.get());
    assert!(!other_flag.get());
    assert!(!dev.is_reading_properties());
    assert!(dev.has_read_properties());
    assert_eq!(dev.properties_state(), PropertiesState::TRIGGERED_BY_BOTH);
}

#[test]
fn properties_state_bits_match_cpp() {
    assert_eq!(PropertiesState::TRIGGERED_BY_SCAN.bits(), 2);
    assert_eq!(PropertiesState::TRIGGERED_BY_INQUIRY.bits(), 4);
    assert_eq!(PropertiesState::TRIGGERED_BY_BOTH.bits(), 6);
}

#[test]
fn fetch_remote_property_asks_host_once() {
    let (mut dev, log) = device();
    dev.fetch_remote_property(RemoteProperty::AddressType);
    assert_eq!(entries(&log), vec!["read AddressType"]);
}

#[test]
fn gatt_service_changed_notifies_discovery_needed() {
    let (mut dev, log) = device();
    dev.gatt_service_changed("other");
    assert!(log.borrow().is_empty());
    dev.gatt_service_changed("AA:BB");
    assert_eq!(entries(&log), vec!["notify_gatt_needs_discovery"]);
}

#[test]
fn bond_state_error_argument_reaches_connect_callback() {
    let (mut dev, _) = device();
    let (cb, result) = connect_cb();
    dev.connect(None, cb);
    // Bond state change to not bonded during profile connection fails the
    // connect with the given error.
    dev.set_bond_state(BondState::NotBonded, Some(ConnectErrorCode::AuthTimeout));
    assert_eq!(result.get(), Some(Some(ConnectErrorCode::AuthTimeout)));
}

#[test]
fn floss_transport_for_classic_connect_is_br_edr() {
    let (mut dev, log) = device();
    let (cb, _) = connect_cb();
    dev.connect_classic(Some(Box::new(NoopPairing)), cb);
    assert!(entries(&log).contains(&"create_bond BrEdr".to_string()));
}

struct NoopPairing;

impl FlossPairing for NoopPairing {
    fn pairing_expectation(&self) -> PairingExpectation {
        PairingExpectation::None
    }
    fn cancel(&mut self) {}
    fn active(&self) -> bool {
        true
    }
}

struct TrackingPairing {
    cancelled: Rc<Cell<bool>>,
    active: Rc<Cell<bool>>,
}

impl FlossPairing for TrackingPairing {
    fn pairing_expectation(&self) -> PairingExpectation {
        PairingExpectation::None
    }
    fn cancel(&mut self) {
        self.cancelled.set(true);
    }
    fn active(&self) -> bool {
        self.active.get()
    }
}

struct FixedExpectation(PairingExpectation);

impl FlossPairing for FixedExpectation {
    fn pairing_expectation(&self) -> PairingExpectation {
        self.0
    }
    fn cancel(&mut self) {}
    fn active(&self) -> bool {
        true
    }
}
