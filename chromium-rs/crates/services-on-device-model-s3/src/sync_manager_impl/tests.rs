// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/engine/sync_manager_impl_unittest.cc`.
//!
//! The fixture uses fakes for the collaborators. The fake scheduler records
//! its calls, as `MockSyncScheduler` does in C++.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::sync::protocol::nigori_specifics::NigoriSpecifics_TrustedVaultDebugInfo;
use chromium_proto::components::sync::protocol::sync_enums::{
    SyncEnums_GetUpdatesOrigin, SyncEnums_SingletonDebugEventType,
};
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_sync_base_2::{DataType, DataTypeSet};
use components_sync_s1::base::custom_passphrase_bootstrap_token::CustomPassphraseBootstrapToken;
use components_sync_s1::base::sync_invalidation::SyncInvalidation;
use components_sync_s1::engine::active_devices_invalidation_info::ActiveDevicesInvalidationInfo;
use components_sync_s1::engine::cancelation_signal::CancelationSignal;
use components_sync_s1::engine::configure_reason::ConfigureReason;
use components_sync_s1::engine::connection_status::ConnectionStatus;
use components_sync_s1::engine::events::protocol_event::ProtocolEvent;
use components_sync_s10::engine::sync_cycle_event::SyncCycleEvent;
use components_sync_s12::data_type_worker::PendingInvalidationStatus;
use components_sync_s2::engine::sync_manager::{SyncFeatureState, SyncManagerObserver};
use components_sync_s2::engine::sync_protocol_error::SyncProtocolError;
use components_sync_s2::engine::sync_status::SyncStatus;
use components_sync_s3::engine::required_passphrase_verifier::RequiredPassphraseVerifier;
use components_sync_s4::engine::sync_engine_event_listener::SyncEngineEventListener;
use components_sync_s5::debug_info_getter::DebugInfoGetter;
use components_sync_s7::engine::cycle::sync_cycle_snapshot::SyncCycleSnapshot;
use components_sync_s7::engine::net::server_connection_manager::ServerConnectionEventListener;
use net_base_s5::network_change_notifier::ConnectionType;

use crate::sync_cycle::Delegate;
use crate::sync_manager_impl::{
    for_each_observer, ConnectionManagerPort, CycleContextPort, DataTypeRegistryPort,
    EngineComponentsPort, InitArgs, NetworkConnectionObserverPort, NetworkConnectionTrackerPort,
    ObserverList, SyncEncryptionHandlerPort, SyncEncryptionObserver, SyncManagerImpl,
};
use crate::sync_scheduler::{Mode, SyncScheduler};

/// The calls that the fake scheduler got.
#[derive(Default)]
struct SchedulerCalls {
    start_modes: Vec<Mode>,
    configurations: Vec<(SyncEnums_GetUpdatesOrigin, DataTypeSet)>,
    pending_invalidations: Vec<(DataType, bool)>,
    invalidation_nudges: Vec<DataType>,
    /// The ready tasks of the configuration cycles that did not run yet.
    ready_tasks: Vec<Box<dyn FnOnce()>>,
}

/// `FakeSyncScheduler` with the calls recorded in `calls`.
struct FakeScheduler {
    calls: Rc<RefCell<SchedulerCalls>>,
}

impl Delegate for FakeScheduler {
    fn on_throttled(&self, _throttle_duration: TimeDelta) {}
    fn on_types_throttled(&self, _types: DataTypeSet, _throttle_duration: TimeDelta) {}
    fn on_types_backed_off(&self, _types: DataTypeSet) {}
    fn is_any_throttle_or_backoff(&self) -> bool {
        false
    }
    fn on_received_poll_interval_update(&self, _new_interval: TimeDelta) {}
    fn on_received_custom_nudge_delays(
        &self,
        _nudge_delays: &std::collections::BTreeMap<DataType, TimeDelta>,
    ) {
    }
    fn on_sync_protocol_error(&self, _sync_protocol_error: &SyncProtocolError) {}
    fn on_received_migration_request(&self, _types: DataTypeSet) {}
    fn on_received_quota_params_for_extension_types(
        &self,
        _max_tokens: Option<i32>,
        _refill_interval: Option<TimeDelta>,
        _depleted_quota_nudge_delay: Option<TimeDelta>,
    ) {
    }
}

impl SyncScheduler for FakeScheduler {
    fn start(&mut self, mode: Mode, _last_poll_time: Time) {
        self.calls.borrow_mut().start_modes.push(mode);
    }

    fn schedule_configuration(
        &mut self,
        origin: SyncEnums_GetUpdatesOrigin,
        types_to_download: DataTypeSet,
        ready_task: Box<dyn FnOnce()>,
    ) {
        let mut calls = self.calls.borrow_mut();
        calls.configurations.push((origin, types_to_download));
        // The scheduler keeps the ready task until the cycle ends.
        calls.ready_tasks.push(ready_task);
    }

    fn stop(&mut self) {}

    fn schedule_local_nudge(&mut self, _data_type: DataType) {}

    fn schedule_local_refresh_request(&mut self, _types: DataTypeSet) {}

    fn schedule_invalidation_nudge(&mut self, data_type: DataType) {
        self.calls.borrow_mut().invalidation_nudges.push(data_type);
    }

    fn schedule_initial_sync_nudge(&mut self, _data_type: DataType) {}

    fn set_notifications_enabled(&mut self, _notifications_enabled: bool) {}

    fn on_credentials_updated(&mut self) {}

    fn on_connection_status_change(&mut self, _connection_type: ConnectionType) {}

    fn set_has_pending_invalidations(
        &mut self,
        data_type: DataType,
        has_pending_invalidations: bool,
    ) {
        self.calls
            .borrow_mut()
            .pending_invalidations
            .push((data_type, has_pending_invalidations));
    }
}

struct FakeConnectionManager;

impl ConnectionManagerPort for FakeConnectionManager {
    fn add_listener(&mut self, _listener: Rc<dyn ServerConnectionEventListener>) {}
    fn remove_listener(&mut self, _listener: &Rc<dyn ServerConnectionEventListener>) {}
    fn set_access_token_info(&mut self, _access_token_info: AccessTokenInfo) -> bool {
        true
    }
}

struct FakeRegistry;

/// An invalidation that nothing handles.
struct FakeInvalidation;

impl SyncInvalidation for FakeInvalidation {
    fn is_unknown_version(&self) -> bool {
        false
    }
    fn payload(&self) -> &[u8] {
        &[]
    }
    fn version(&self) -> i64 {
        1
    }
    fn acknowledge(&mut self) {}
    fn drop_invalidation(&mut self) {}
}

impl DataTypeRegistryPort for FakeRegistry {
    fn initial_sync_ended_types(&self) -> DataTypeSet {
        DataTypeSet::new()
    }
    fn connected_types(&self) -> DataTypeSet {
        DataTypeSet::new()
    }
    fn record_remote_invalidation(
        &mut self,
        _data_type: DataType,
        _invalidation: Box<dyn SyncInvalidation>,
    ) -> bool {
        // No type is connected in this fake, so no handler takes the
        // invalidation.
        false
    }
    fn has_unsynced_items(&self) -> bool {
        false
    }
}

struct FakeContext {
    cache_guid: String,
}

impl CycleContextPort for FakeContext {
    fn set_is_sync_feature_enabled(&mut self, _value: bool) {}
    fn cache_guid(&self) -> String {
        self.cache_guid.clone()
    }
    fn birthday(&self) -> String {
        String::new()
    }
    fn bag_of_chips(&self) -> Vec<u8> {
        Vec::new()
    }
    fn set_cookie_jar_mismatch(&mut self, _cookie_jar_mismatch: bool) {}
    fn set_active_devices_invalidation_info(
        &mut self,
        _active_devices_invalidation_info: ActiveDevicesInvalidationInfo,
    ) {
    }
}

/// The factory of the fakes. It hands out the scheduler that the test made.
struct FakeComponents {
    scheduler: RefCell<Option<Box<dyn SyncScheduler>>>,
}

impl EngineComponentsPort for FakeComponents {
    fn build_connection_manager(
        &self,
        _cache_guid: &str,
        _cancelation_signal: &CancelationSignal,
    ) -> Box<dyn ConnectionManagerPort> {
        Box::new(FakeConnectionManager)
    }

    fn build_data_type_registry(
        &self,
        _cancelation_signal: &CancelationSignal,
    ) -> Box<dyn DataTypeRegistryPort> {
        Box::new(FakeRegistry)
    }

    fn build_context(
        &self,
        _connection_manager: &mut dyn ConnectionManagerPort,
        _listeners: Vec<Rc<RefCell<dyn SyncEngineEventListener<SyncCycleEvent = SyncCycleEvent>>>>,
        cache_guid: &str,
        _birthday: &str,
        _bag_of_chips: &[u8],
        _poll_interval: TimeDelta,
        _account_email: &str,
    ) -> Box<dyn CycleContextPort> {
        Box::new(FakeContext {
            cache_guid: cache_guid.to_string(),
        })
    }

    fn build_scheduler(
        &self,
        _name: &str,
        _context: &mut dyn CycleContextPort,
        _cancelation_signal: &CancelationSignal,
    ) -> Box<dyn SyncScheduler> {
        match self.scheduler.borrow_mut().take() {
            Some(scheduler) => scheduler,
            None => panic!("the test builds one scheduler"),
        }
    }
}

struct FakeNetworkTracker;

impl NetworkConnectionTrackerPort for FakeNetworkTracker {
    fn add_network_connection_observer(
        &mut self,
        _observer: Rc<dyn NetworkConnectionObserverPort>,
    ) {
    }
    fn remove_network_connection_observer(
        &mut self,
        _observer: &Rc<dyn NetworkConnectionObserverPort>,
    ) {
    }
}

#[derive(Default)]
struct FakeEncryptionHandler {
    observers: Vec<Rc<dyn SyncEncryptionObserver>>,
}

impl SyncEncryptionHandlerPort for FakeEncryptionHandler {
    fn add_observer(&mut self, observer: Rc<dyn SyncEncryptionObserver>) {
        self.observers.push(observer);
    }
    fn remove_observer(&mut self, observer: &Rc<dyn SyncEncryptionObserver>) {
        self.observers.retain(|o| !Rc::ptr_eq(o, observer));
    }
    fn need_keystore_key(&self) -> bool {
        false
    }
    fn keystore_migration_time(&self) -> Time {
        Time::default()
    }
    fn trusted_vault_debug_info(&self) -> NigoriSpecifics_TrustedVaultDebugInfo {
        NigoriSpecifics_TrustedVaultDebugInfo::default()
    }
}

struct FakeEncryptionObserverProxy;

impl SyncEncryptionObserver for FakeEncryptionObserverProxy {}

/// `SyncManagerObserverMock`, recording the status changes.
#[derive(Default)]
struct RecordingObserver {
    statuses: RefCell<Vec<SyncStatus>>,
}

impl SyncManagerObserver for RecordingObserver {
    type CycleSnapshot = SyncCycleSnapshot;

    fn on_sync_cycle_completed(&self, _snapshot: &SyncCycleSnapshot) {}
    fn on_connection_status_change(&self, _status: ConnectionStatus) {}
    fn on_actionable_protocol_error(&self, _sync_protocol_error: &SyncProtocolError) {}
    fn on_migration_requested(&self, _types: DataTypeSet) {}
    fn on_protocol_event(&self, _event: &dyn ProtocolEvent) {}
    fn on_sync_status_changed(&self, status: &SyncStatus) {
        self.statuses.borrow_mut().push(status.clone());
    }
}

/// The fixture: an initialized manager with a fake scheduler.
struct Fixture {
    manager: Rc<RefCell<SyncManagerImpl>>,
    calls: Rc<RefCell<SchedulerCalls>>,
    observer: Rc<RecordingObserver>,
    /// The fake encryption handler, which keeps the observers that the manager
    /// registered.
    handler: Rc<RefCell<FakeEncryptionHandler>>,
}

impl Drop for Fixture {
    /// `TearDown`: removes the observer and shuts the manager down.
    fn drop(&mut self) {
        let observer: Rc<dyn SyncManagerObserver<CycleSnapshot = SyncCycleSnapshot>> =
            self.observer.clone();
        self.manager.borrow_mut().remove_observer(&observer);
        self.manager.borrow_mut().shutdown_on_sync_thread();
    }
}

fn set_up() -> Fixture {
    let calls = Rc::new(RefCell::new(SchedulerCalls::default()));
    let scheduler: Box<dyn SyncScheduler> = Box::new(FakeScheduler {
        calls: calls.clone(),
    });
    let tracker: Rc<RefCell<dyn NetworkConnectionTrackerPort>> =
        Rc::new(RefCell::new(FakeNetworkTracker));
    let manager = SyncManagerImpl::new("Test sync manager", tracker, false);
    let observer = Rc::new(RecordingObserver::default());
    manager.borrow_mut().add_observer(observer.clone());

    let handler = Rc::new(RefCell::new(FakeEncryptionHandler::default()));
    let encryption_handler: Rc<RefCell<dyn SyncEncryptionHandlerPort>> = handler.clone();
    let args = InitArgs {
        encryption_observer_proxy: Rc::new(FakeEncryptionObserverProxy),
        encryption_handler,
        engine_components_factory: Box::new(FakeComponents {
            scheduler: RefCell::new(Some(scheduler)),
        }),
        cancelation_signal: &CancelationSignal::new(),
        poll_interval: TimeDelta::from_minutes(60),
        cache_guid: "fake_cache_guid".to_string(),
        birthday: String::new(),
        bag_of_chips: Vec::new(),
        account_email: String::new(),
    };
    manager.borrow_mut().init(args);
    Fixture {
        manager,
        calls,
        observer,
        handler,
    }
}

/// A verifier that accepts nothing. The debug listener only drops it.
struct FakeVerifier;

impl RequiredPassphraseVerifier for FakeVerifier {
    fn is_valid_decryption_passphrase(&mut self, _passphrase: &str) -> bool {
        false
    }
    fn is_valid_decryption_bootstrap_token(
        &mut self,
        _bootstrap_token: &CustomPassphraseBootstrapToken,
    ) -> bool {
        false
    }
    fn clone_verifier(&self) -> Box<dyn RequiredPassphraseVerifier> {
        Box::new(FakeVerifier)
    }
}

/// `Init` registers the encryption observers in the C++ order: this manager,
/// the proxy, and the debug info listener. The listener then gets the
/// encryption events, and `ShutdownOnSyncThread` removes all three.
#[test]
fn debug_info_listener_observes_the_encryption_handler() {
    let fixture = set_up();
    let observers = fixture.handler.borrow().observers.clone();
    assert_eq!(observers.len(), 3);

    observers[2].on_passphrase_required_with_verifier(Box::new(FakeVerifier));

    let debug_info = fixture
        .manager
        .borrow()
        .debug_info_event_listener
        .get_debug_info();
    let events: Vec<_> = debug_info
        .events
        .iter()
        .filter_map(|event| event.singleton_event)
        .collect();
    assert_eq!(
        events,
        vec![
            SyncEnums_SingletonDebugEventType::INITIALIZATION_COMPLETE,
            SyncEnums_SingletonDebugEventType::PASSPHRASE_REQUIRED,
        ]
    );

    fixture.manager.borrow_mut().shutdown_on_sync_thread();
    assert!(fixture.handler.borrow().observers.is_empty());
}

/// `BasicConfiguration`: the configuration parameters are sent to the
/// scheduler. No ready task runs.
#[test]
fn basic_configuration() {
    let fixture = set_up();
    let types_to_download: DataTypeSet = [DataType::Bookmarks, DataType::Preferences]
        .into_iter()
        .collect();
    fixture.calls.borrow_mut().start_modes.clear();
    let ran = Rc::new(Cell::new(false));
    let ran_flag = ran.clone();

    fixture.manager.borrow_mut().configure_syncer(
        ConfigureReason::Reconfiguration,
        types_to_download,
        SyncFeatureState::On,
        Box::new(move || ran_flag.set(true)),
    );

    let calls = fixture.calls.borrow();
    assert_eq!(calls.start_modes, vec![Mode::ConfigurationMode]);
    assert_eq!(calls.configurations.len(), 1);
    assert_eq!(
        calls.configurations[0],
        (
            SyncEnums_GetUpdatesOrigin::RECONFIGURATION,
            types_to_download
        )
    );
    assert_eq!(calls.ready_tasks.len(), 1);
    assert!(!ran.get());
}

/// `ShouldSetHasPendingInvalidations`: the scheduler and the status see the
/// invalidation, in order.
#[test]
fn should_set_has_pending_invalidations() {
    let fixture = set_up();
    fixture.observer.statuses.borrow_mut().clear();

    fixture
        .manager
        .borrow_mut()
        .set_has_pending_invalidations(DataType::Bookmarks, true);
    {
        let statuses = fixture.observer.statuses.borrow();
        assert_eq!(statuses.len(), 1);
        let status = &statuses[0];
        assert_eq!(status.invalidated_data_types.size(), 1);
        assert!(status.invalidated_data_types.has(DataType::Bookmarks));
    }

    fixture
        .manager
        .borrow_mut()
        .set_has_pending_invalidations(DataType::Bookmarks, false);
    {
        let statuses = fixture.observer.statuses.borrow();
        assert_eq!(statuses.len(), 2);
        assert!(statuses[1].invalidated_data_types.empty());
    }

    assert_eq!(
        fixture.calls.borrow().pending_invalidations,
        vec![(DataType::Bookmarks, true), (DataType::Bookmarks, false)]
    );
}

/// `Init` notifies the observers twice, once for the keystore key and once for
/// the cache GUID.
#[test]
fn init_notifies_status_twice() {
    let fixture = set_up();
    assert_eq!(fixture.observer.statuses.borrow().len(), 2);
    assert_eq!(fixture.manager.borrow().cache_guid(), "fake_cache_guid");
    // The scheduler starts in configuration mode, as the C++ `Init` does.
    assert_eq!(
        fixture.calls.borrow().start_modes,
        vec![Mode::ConfigurationMode]
    );
}

/// `OnIncomingInvalidation` for a type that is not connected records
/// `PendingInvalidationStatus::kDataTypeNotConnected`, as the C++ `else`
/// branch does, and still counts the notification and schedules the nudge.
#[test]
fn incoming_invalidation_for_unconnected_type_is_recorded() {
    let fixture = set_up();
    let histograms = Histograms::default();
    fixture
        .manager
        .borrow_mut()
        .set_histograms(histograms.clone());

    let invalidation: Box<dyn SyncInvalidation> = Box::new(FakeInvalidation);
    fixture
        .manager
        .borrow_mut()
        .on_incoming_invalidation(DataType::Bookmarks, invalidation);

    assert_eq!(
        histograms.count(
            "Sync.PendingInvalidationStatus",
            PendingInvalidationStatus::DataTypeNotConnected as i64
        ),
        1
    );
    assert_eq!(
        fixture.calls.borrow().invalidation_nudges,
        vec![DataType::Bookmarks]
    );
}

/// `ShutdownOnSyncThread` keeps the encryption handler pointer, as the C++
/// code does, so `GetEncryptionHandler` still returns it afterwards.
#[test]
fn encryption_handler_is_kept_after_shutdown() {
    let fixture = set_up();
    assert!(fixture.manager.borrow().get_encryption_handler().is_some());
    fixture.manager.borrow_mut().shutdown_on_sync_thread();
    assert!(fixture.manager.borrow().get_encryption_handler().is_some());
}

/// An observer that removes another observer from the list when it is called,
/// as an observer may do during a notification.
struct RemovesOther {
    list: ObserverList,
    other: RefCell<Option<Rc<dyn SyncManagerObserver<CycleSnapshot = SyncCycleSnapshot>>>>,
}

impl SyncManagerObserver for RemovesOther {
    type CycleSnapshot = SyncCycleSnapshot;

    fn on_sync_cycle_completed(&self, _snapshot: &SyncCycleSnapshot) {}
    fn on_connection_status_change(&self, _status: ConnectionStatus) {}
    fn on_actionable_protocol_error(&self, _sync_protocol_error: &SyncProtocolError) {}
    fn on_migration_requested(&self, _types: DataTypeSet) {}
    fn on_protocol_event(&self, _event: &dyn ProtocolEvent) {}
    fn on_sync_status_changed(&self, _status: &SyncStatus) {
        if let Some(other) = self.other.borrow_mut().take() {
            self.list
                .borrow_mut()
                .retain(|registered| !Rc::ptr_eq(registered, &other));
        }
    }
}

/// An observer that counts the status changes it receives.
#[derive(Default)]
struct CountingObserver {
    calls: Cell<u32>,
}

impl SyncManagerObserver for CountingObserver {
    type CycleSnapshot = SyncCycleSnapshot;

    fn on_sync_cycle_completed(&self, _snapshot: &SyncCycleSnapshot) {}
    fn on_connection_status_change(&self, _status: ConnectionStatus) {}
    fn on_actionable_protocol_error(&self, _sync_protocol_error: &SyncProtocolError) {}
    fn on_migration_requested(&self, _types: DataTypeSet) {}
    fn on_protocol_event(&self, _event: &dyn ProtocolEvent) {}
    fn on_sync_status_changed(&self, _status: &SyncStatus) {
        self.calls.set(self.calls.get() + 1);
    }
}

/// `ObserverList`: an observer that is removed before its turn is not called
/// in the same notification, as `base::ObserverList` does.
#[test]
fn observer_removed_during_a_notification_is_not_called() {
    let list: ObserverList = Rc::new(RefCell::new(Vec::new()));
    let counting = Rc::new(CountingObserver::default());
    let counting_dyn: Rc<dyn SyncManagerObserver<CycleSnapshot = SyncCycleSnapshot>> =
        counting.clone();
    let remover: Rc<dyn SyncManagerObserver<CycleSnapshot = SyncCycleSnapshot>> =
        Rc::new(RemovesOther {
            list: list.clone(),
            other: RefCell::new(Some(counting_dyn.clone())),
        });
    list.borrow_mut().push(remover);
    list.borrow_mut().push(counting_dyn);

    let status = SyncStatus::default();
    for_each_observer(&list, |observer| observer.on_sync_status_changed(&status));

    assert_eq!(counting.calls.get(), 0);
    assert_eq!(list.borrow().len(), 1);
}
