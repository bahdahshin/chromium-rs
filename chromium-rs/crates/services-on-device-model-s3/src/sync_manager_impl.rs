// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/engine/sync_manager_impl.h` and `.cc`.
//!
//! `SyncManagerImpl` is used through `Rc<RefCell<SyncManagerImpl>>`, which
//! [`SyncManagerImpl::new`] returns, as the C++ `this` pointer is shared with
//! its listeners. Each listener holds a `Weak` to the manager, so the manager
//! and its listeners do not keep each other alive. A listener that reaches the
//! manager while the manager is borrowed does nothing, and that event is lost.
//!
//! The collaborators of the C++ class are in other slices and have their own
//! generic types. The calls that this class makes on them are the traits
//! [`ConnectionManagerPort`], [`CycleContextPort`], [`DataTypeRegistryPort`],
//! [`SyncEncryptionHandlerPort`], [`NetworkConnectionTrackerPort`] and
//! [`EngineComponentsPort`]. The scheduler is
//! [`crate::sync_scheduler::SyncScheduler`].

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::command_line::CommandLine;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::sync::protocol::nigori_specifics::NigoriSpecifics_TrustedVaultDebugInfo;
use chromium_proto::components::sync::protocol::sync_enums::SyncEnums_GetUpdatesOrigin;
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_sync_base_2::{DataType, DataTypeSet};
use components_sync_s1::base::custom_passphrase_bootstrap_token::CustomPassphraseBootstrapToken;
use components_sync_s1::base::passphrase_enums::PassphraseType;
use components_sync_s1::base::sync_invalidation::SyncInvalidation;
use components_sync_s1::engine::active_devices_invalidation_info::ActiveDevicesInvalidationInfo;
use components_sync_s1::engine::cancelation_signal::CancelationSignal;
use components_sync_s1::engine::configure_reason::ConfigureReason;
use components_sync_s1::engine::connection_status::ConnectionStatus;
use components_sync_s1::engine::events::protocol_event::ProtocolEvent;
use components_sync_s1::engine::sync_credentials::SyncCredentials;
use components_sync_s1::engine::sync_encryption_handler::SyncEncryptionHandlerObserver;
use components_sync_s10::engine::debug_info_event_listener::DebugInfoEventListener;
use components_sync_s10::engine::sync_cycle_event::{EventCause, SyncCycleEvent};
use components_sync_s10::engine::sync_status_tracker::SyncStatusTracker;
use components_sync_s12::data_type_worker::{DataTypeWorker, PendingInvalidationStatus};
use components_sync_s2::engine::sync_manager::{SyncFeatureState, SyncManagerObserver};
use components_sync_s2::engine::sync_protocol_error::SyncProtocolError;
use components_sync_s2::engine::sync_status::SyncStatus;
use components_sync_s3::engine::cryptographer::Cryptographer;
use components_sync_s3::engine::required_passphrase_verifier::RequiredPassphraseVerifier;
use components_sync_s4::engine::sync_engine_event_listener::SyncEngineEventListener;
use components_sync_s5::protocol_event_buffer::ProtocolEventBuffer;
use components_sync_s7::engine::cycle::sync_cycle_snapshot::SyncCycleSnapshot;
use components_sync_s7::engine::net::server_connection_manager::{
    ServerConnectionCode, ServerConnectionEvent, ServerConnectionEventListener,
};
use net_base_s5::network_change_notifier::ConnectionType;

use crate::sync_scheduler::{Mode, SyncScheduler};

/// The observers of the sync manager, shared with the status tracker.
type ObserverList =
    Rc<RefCell<Vec<Rc<dyn SyncManagerObserver<CycleSnapshot = SyncCycleSnapshot>>>>>;

/// The calls that the sync manager makes on the `ServerConnectionManager`.
pub trait ConnectionManagerPort {
    /// `AddListener`.
    fn add_listener(&mut self, listener: Rc<dyn ServerConnectionEventListener>);
    /// `RemoveListener`: removes the listener that was added, by identity.
    fn remove_listener(&mut self, listener: &Rc<dyn ServerConnectionEventListener>);
    /// `SetAccessTokenInfo`. Returns `false` when the token is known to be
    /// invalid.
    fn set_access_token_info(&mut self, access_token_info: AccessTokenInfo) -> bool;
}

/// The calls that the sync manager makes on the `SyncCycleContext`.
pub trait CycleContextPort {
    /// `set_is_sync_feature_enabled`.
    fn set_is_sync_feature_enabled(&mut self, value: bool);
    /// `cache_guid()`.
    fn cache_guid(&self) -> String;
    /// `birthday()`.
    fn birthday(&self) -> String;
    /// `bag_of_chips()`.
    fn bag_of_chips(&self) -> Vec<u8>;
    /// `set_cookie_jar_mismatch`.
    fn set_cookie_jar_mismatch(&mut self, cookie_jar_mismatch: bool);
    /// `set_active_devices_invalidation_info`.
    fn set_active_devices_invalidation_info(
        &mut self,
        active_devices_invalidation_info: ActiveDevicesInvalidationInfo,
    );
}

/// The calls that the sync manager makes on the `DataTypeRegistry`.
pub trait DataTypeRegistryPort {
    /// `GetInitialSyncEndedTypes`.
    fn initial_sync_ended_types(&self) -> DataTypeSet;
    /// `GetConnectedTypes`.
    fn connected_types(&self) -> DataTypeSet;
    /// `GetMutableUpdateHandler(type)->RecordRemoteInvalidation`. Returns
    /// `false` when the type has no update handler, because it is not
    /// connected. The invalidation is then dropped, and the caller records
    /// `PendingInvalidationStatus::kDataTypeNotConnected`.
    fn record_remote_invalidation(
        &mut self,
        data_type: DataType,
        invalidation: Box<dyn SyncInvalidation>,
    ) -> bool;
    /// `HasUnsyncedItems`.
    fn has_unsynced_items(&self) -> bool;
}

/// The part of `SyncEncryptionHandler` that the sync manager uses.
pub trait SyncEncryptionHandlerPort {
    /// `AddObserver`.
    fn add_observer(&mut self, observer: Rc<dyn SyncEncryptionObserver>);
    /// `RemoveObserver`: removes the observer that was added, by identity.
    fn remove_observer(&mut self, observer: &Rc<dyn SyncEncryptionObserver>);
    /// `GetKeystoreKeysHandler()->NeedKeystoreKey()`.
    fn need_keystore_key(&self) -> bool;
    /// `GetKeystoreMigrationTime`.
    fn keystore_migration_time(&self) -> Time;
    /// `GetTrustedVaultDebugInfo`.
    fn trusted_vault_debug_info(&self) -> NigoriSpecifics_TrustedVaultDebugInfo;
}

/// `SyncEncryptionHandler::Observer`. The default methods do nothing, as the
/// C++ methods of `SyncManagerImpl` that are empty.
///
/// `on_cryptographer_state_changed` gets the two values that the manager reads
/// from the cryptographer, `CanEncrypt()` and the pending keys flag. The
/// `_with` methods get the values that the C++ observer gets, for the observers
/// that need them, such as [`DebugInfoEventListener`]. Their default bodies call
/// the methods without the values, so an observer that does not need them only
/// implements the short methods. A handler calls the `_with` methods.
pub trait SyncEncryptionObserver {
    /// `OnPassphraseRequired`.
    fn on_passphrase_required(&self) {}
    /// `OnPassphraseRequired` with the verifier, which the C++ passes in a
    /// `unique_ptr`. The default drops it and calls
    /// [`SyncEncryptionObserver::on_passphrase_required`].
    fn on_passphrase_required_with_verifier(&self, verifier: Box<dyn RequiredPassphraseVerifier>) {
        drop(verifier);
        self.on_passphrase_required();
    }
    /// `OnPassphraseAccepted`.
    fn on_passphrase_accepted(&self) {}
    /// `OnPassphraseAccepted` with the bootstrap token. The default calls
    /// [`SyncEncryptionObserver::on_passphrase_accepted`].
    fn on_passphrase_accepted_with_token(&self, _bootstrap_token: &CustomPassphraseBootstrapToken) {
        self.on_passphrase_accepted();
    }
    /// `OnCryptographerStateChanged` with the cryptographer. The default reads
    /// `CanEncrypt()` from it and calls
    /// [`SyncEncryptionObserver::on_cryptographer_state_changed`].
    /// The cryptographer must be `'static`, as the `Cryptographer` type of
    /// [`SyncEncryptionHandlerObserver`] is.
    fn on_cryptographer_state_changed_with(
        &self,
        cryptographer: &(dyn Cryptographer + 'static),
        has_pending_keys: bool,
    ) {
        self.on_cryptographer_state_changed(cryptographer.can_encrypt(), has_pending_keys);
    }
    /// `OnTrustedVaultKeyRequired`.
    fn on_trusted_vault_key_required(&self) {}
    /// `OnTrustedVaultKeyAccepted`.
    fn on_trusted_vault_key_accepted(&self) {}
    /// `OnKeystoreKeysRequired`.
    fn on_keystore_keys_required(&self) {}
    /// `OnKeystoreKeysAccepted`.
    fn on_keystore_keys_accepted(&self) {}
    /// `OnEncryptedTypesChanged`.
    fn on_encrypted_types_changed(&self, _encrypted_types: DataTypeSet, _encrypt_everything: bool) {
    }
    /// `OnCryptographerStateChanged`.
    fn on_cryptographer_state_changed(&self, _can_encrypt: bool, _has_pending_keys: bool) {}
    /// `OnPassphraseTypeChanged`.
    fn on_passphrase_type_changed(&self, _type: PassphraseType, _explicit_passphrase_time: Time) {}
}

/// The network connection tracker, for the connectivity observers.
pub trait NetworkConnectionTrackerPort {
    /// `AddNetworkConnectionObserver`.
    fn add_network_connection_observer(&mut self, observer: Rc<dyn NetworkConnectionObserverPort>);
    /// `RemoveNetworkConnectionObserver`, by identity.
    fn remove_network_connection_observer(
        &mut self,
        observer: &Rc<dyn NetworkConnectionObserverPort>,
    );
}

/// `NetworkConnectionTracker::NetworkConnectionObserver`.
pub trait NetworkConnectionObserverPort {
    /// `OnConnectionChanged`.
    fn on_connection_changed(&self, connection_type: ConnectionType);
}

/// The factory of the engine components, as `EngineComponentsFactory` is in
/// the C++ code. The extensions activity, the debug info getter and the access
/// token fetcher are bound by the real factory, which this port does not see.
pub trait EngineComponentsPort {
    /// `BuildConnectionManager`.
    fn build_connection_manager(
        &self,
        cache_guid: &str,
        cancelation_signal: &CancelationSignal,
    ) -> Box<dyn ConnectionManagerPort>;

    /// The constructor of `DataTypeRegistry`, with the cancelation signal.
    fn build_data_type_registry(
        &self,
        cancelation_signal: &CancelationSignal,
    ) -> Box<dyn DataTypeRegistryPort>;

    /// `BuildContext`. `listeners` are the engine event listeners, in the order
    /// that the C++ code gives them. `connection_manager` is the one that
    /// [`EngineComponentsPort::build_connection_manager`] built.
    #[allow(clippy::too_many_arguments)]
    fn build_context(
        &self,
        connection_manager: &mut dyn ConnectionManagerPort,
        listeners: Vec<Rc<RefCell<dyn SyncEngineEventListener<SyncCycleEvent = SyncCycleEvent>>>>,
        cache_guid: &str,
        birthday: &str,
        bag_of_chips: &[u8],
        poll_interval: TimeDelta,
        account_email: &str,
    ) -> Box<dyn CycleContextPort>;

    /// `BuildScheduler`.
    fn build_scheduler(
        &self,
        name: &str,
        context: &mut dyn CycleContextPort,
        cancelation_signal: &CancelationSignal,
    ) -> Box<dyn SyncScheduler>;
}

/// `SyncManager::InitArgs`, with the owned values that the C++ `unique_ptr`
/// and `raw_ptr` fields have.
pub struct InitArgs<'a> {
    /// The observer of the encryption handler that the caller owns.
    pub encryption_observer_proxy: Rc<dyn SyncEncryptionObserver>,
    /// Shared with the caller, which must keep it alive.
    pub encryption_handler: Rc<RefCell<dyn SyncEncryptionHandlerPort>>,
    pub engine_components_factory: Box<dyn EngineComponentsPort>,
    /// Must outlive the sync manager.
    pub cancelation_signal: &'a CancelationSignal,
    /// Must not be zero.
    pub poll_interval: TimeDelta,
    /// Must not be empty.
    pub cache_guid: String,
    pub birthday: String,
    pub bag_of_chips: Vec<u8>,
    pub account_email: String,
}

/// The `SyncManager` implementation. It is used through the
/// `Rc<RefCell<SyncManagerImpl>>` that [`SyncManagerImpl::new`] returns.
pub struct SyncManagerImpl {
    name: String,
    /// The `this` of the C++ code, for the listeners.
    self_ref: Weak<RefCell<SyncManagerImpl>>,
    /// Whether the access token propagation feature is on. The C++ code reads
    /// `kSyncUsePropagatedAccessToken` from the feature list.
    use_propagated_access_token: bool,
    network_connection_tracker: Rc<RefCell<dyn NetworkConnectionTrackerPort>>,
    observers: ObserverList,
    connection_manager: Option<Box<dyn ConnectionManagerPort>>,
    data_type_registry: Option<Box<dyn DataTypeRegistryPort>>,
    cycle_context: Option<Box<dyn CycleContextPort>>,
    scheduler: Option<Box<dyn SyncScheduler>>,
    sync_status_tracker: Option<Rc<RefCell<SyncStatusTracker>>>,
    initialized: bool,
    observing_network_connectivity_changes: bool,
    debug_info_event_listener: Rc<DebugInfoEventListener>,
    protocol_event_buffer: ProtocolEventBuffer,
    sync_encryption_handler: Option<Rc<RefCell<dyn SyncEncryptionHandlerPort>>>,
    encryption_observer_proxy: Option<Rc<dyn SyncEncryptionObserver>>,
    // The listeners that this manager registered. They are kept for their
    // identity when they are removed.
    server_connection_listener: Option<Rc<dyn ServerConnectionEventListener>>,
    encryption_listener: Option<Rc<dyn SyncEncryptionObserver>>,
    debug_encryption_listener: Option<Rc<dyn SyncEncryptionObserver>>,
    network_listener: Option<Rc<dyn NetworkConnectionObserverPort>>,
    /// The histograms of `DataTypeWorker::LogPendingInvalidationStatus`. The
    /// C++ records into the process-wide UMA system; the port records into
    /// this handle, which [`SyncManagerImpl::set_histograms`] replaces.
    histograms: Histograms,
}

impl Drop for SyncManagerImpl {
    /// `~SyncManagerImpl`: the C++ destructor `DCHECK`s that the manager was shut
    /// down.
    fn drop(&mut self) {
        debug_assert!(!self.initialized);
    }
}

/// `GetOriginFromReason`.
fn get_origin_from_reason(reason: ConfigureReason) -> SyncEnums_GetUpdatesOrigin {
    match reason {
        ConfigureReason::Reconfiguration => SyncEnums_GetUpdatesOrigin::RECONFIGURATION,
        ConfigureReason::Migration => SyncEnums_GetUpdatesOrigin::MIGRATION,
        ConfigureReason::NewClient => SyncEnums_GetUpdatesOrigin::NEW_CLIENT,
        // Mapping these cases to NEWLY_SUPPORTED_DATATYPE is rather wrong, as it
        // includes common cases like sync being unpaused or a crypto error having
        // been resolved, if initial sync didn't complete earlier (or data was
        // cleared while paused). The legacy behavior is kept until a better
        // solution is found.
        ConfigureReason::ExistingClientRestart | ConfigureReason::Crypto => {
            SyncEnums_GetUpdatesOrigin::NEWLY_SUPPORTED_DATATYPE
        }
        ConfigureReason::Programmatic => SyncEnums_GetUpdatesOrigin::PROGRAMMATIC,
        // `NOTREACHED()` in C++. It is fatal in every build, so it is a panic.
        ConfigureReason::Unknown => panic!("NOTREACHED: unknown configure reason"),
    }
}

/// `NotifySyncStatusChanged`: tells every observer of the new status.
/// Calls `call` on each observer, as `base::ObserverList` does: an observer
/// that is removed before its turn is not called, and one that is added during
/// the loop is not called either. The calls run on a copy of the list, so an
/// observer may add or remove observers without a borrow conflict.
fn for_each_observer(
    observers: &ObserverList,
    mut call: impl FnMut(&dyn SyncManagerObserver<CycleSnapshot = SyncCycleSnapshot>),
) {
    let snapshot: Vec<_> = observers.borrow().clone();
    for observer in snapshot {
        let still_registered = observers
            .borrow()
            .iter()
            .any(|registered| Rc::ptr_eq(registered, &observer));
        if still_registered {
            call(observer.as_ref());
        }
    }
}

fn notify_sync_status_changed(observers: &ObserverList, status: &SyncStatus) {
    for_each_observer(observers, |observer| {
        observer.on_sync_status_changed(status)
    });
}

/// Runs `f` on the manager behind `manager`, if the manager is alive and not
/// borrowed. A listener that is called while the manager is borrowed drops the
/// event.
fn with_manager(manager: &Weak<RefCell<SyncManagerImpl>>, f: impl FnOnce(&mut SyncManagerImpl)) {
    if let Some(manager) = manager.upgrade() {
        if let Ok(mut manager) = manager.try_borrow_mut() {
            f(&mut manager);
        }
    }
}

/// Forwards the engine events to the manager, as `SyncManagerImpl` is an
/// `SyncEngineEventListener`.
struct EngineEventForwarder {
    manager: Weak<RefCell<SyncManagerImpl>>,
}

impl SyncEngineEventListener for EngineEventForwarder {
    type SyncCycleEvent = SyncCycleEvent;

    fn on_sync_cycle_event(&mut self, event: &SyncCycleEvent) {
        with_manager(&self.manager, |m| m.on_sync_cycle_event(event));
    }

    fn on_actionable_protocol_error(&mut self, error: &SyncProtocolError) {
        with_manager(&self.manager, |m| m.on_actionable_protocol_error(error));
    }

    fn on_retry_time_changed(&mut self, retry_time: Time) {
        with_manager(&self.manager, |m| m.on_retry_time_changed(retry_time));
    }

    fn on_throttled_types_changed(&mut self, throttled_types: DataTypeSet) {
        with_manager(&self.manager, |m| {
            m.on_throttled_types_changed(throttled_types)
        });
    }

    fn on_backed_off_types_changed(&mut self, backed_off_types: DataTypeSet) {
        with_manager(&self.manager, |m| {
            m.on_backed_off_types_changed(backed_off_types)
        });
    }

    fn on_migration_requested(&mut self, migration_types: DataTypeSet) {
        with_manager(&self.manager, |m| m.on_migration_requested(migration_types));
    }

    fn on_protocol_event(&mut self, event: &dyn ProtocolEvent) {
        with_manager(&self.manager, |m| m.on_protocol_event(event));
    }
}

/// Forwards the connection events of the server connection manager.
struct ServerConnectionForwarder {
    manager: Weak<RefCell<SyncManagerImpl>>,
}

impl ServerConnectionEventListener for ServerConnectionForwarder {
    fn on_server_connection_event(&self, event: &ServerConnectionEvent) {
        with_manager(&self.manager, |m| m.on_server_connection_event(event));
    }
}

/// Forwards the network connectivity changes.
struct NetworkConnectionForwarder {
    manager: Weak<RefCell<SyncManagerImpl>>,
}

impl NetworkConnectionObserverPort for NetworkConnectionForwarder {
    fn on_connection_changed(&self, connection_type: ConnectionType) {
        with_manager(&self.manager, |m| m.on_connection_changed(connection_type));
    }
}

/// Forwards the encryption events to the manager.
struct EncryptionForwarder {
    manager: Weak<RefCell<SyncManagerImpl>>,
}

impl SyncEncryptionObserver for EncryptionForwarder {
    fn on_encrypted_types_changed(&self, encrypted_types: DataTypeSet, encrypt_everything: bool) {
        with_manager(&self.manager, |m| {
            m.on_encrypted_types_changed(encrypted_types, encrypt_everything)
        });
    }

    fn on_cryptographer_state_changed(&self, can_encrypt: bool, has_pending_keys: bool) {
        with_manager(&self.manager, |m| {
            m.on_cryptographer_state_changed(can_encrypt, has_pending_keys)
        });
    }

    fn on_passphrase_type_changed(&self, passphrase_type: PassphraseType, time: Time) {
        with_manager(&self.manager, |m| {
            m.on_passphrase_type_changed(passphrase_type, time)
        });
    }
}

/// The encryption observer of the debug info listener. `Init` registers the
/// listener as an encryption handler observer, as the C++ code does, so the
/// listener gets the encryption events too.
struct DebugInfoEncryptionObserver {
    listener: Rc<DebugInfoEventListener>,
}

impl SyncEncryptionObserver for DebugInfoEncryptionObserver {
    fn on_passphrase_required_with_verifier(&self, verifier: Box<dyn RequiredPassphraseVerifier>) {
        SyncEncryptionHandlerObserver::on_passphrase_required(
            self.listener.as_ref(),
            Box::new(verifier),
        );
    }

    fn on_passphrase_accepted_with_token(&self, bootstrap_token: &CustomPassphraseBootstrapToken) {
        SyncEncryptionHandlerObserver::on_passphrase_accepted(
            self.listener.as_ref(),
            bootstrap_token,
        );
    }

    fn on_trusted_vault_key_required(&self) {
        SyncEncryptionHandlerObserver::on_trusted_vault_key_required(self.listener.as_ref());
    }

    fn on_trusted_vault_key_accepted(&self) {
        SyncEncryptionHandlerObserver::on_trusted_vault_key_accepted(self.listener.as_ref());
    }

    fn on_keystore_keys_required(&self) {
        SyncEncryptionHandlerObserver::on_keystore_keys_required(self.listener.as_ref());
    }

    fn on_keystore_keys_accepted(&self) {
        SyncEncryptionHandlerObserver::on_keystore_keys_accepted(self.listener.as_ref());
    }

    fn on_encrypted_types_changed(&self, encrypted_types: DataTypeSet, encrypt_everything: bool) {
        SyncEncryptionHandlerObserver::on_encrypted_types_changed(
            self.listener.as_ref(),
            encrypted_types,
            encrypt_everything,
        );
    }

    fn on_cryptographer_state_changed_with(
        &self,
        cryptographer: &(dyn Cryptographer + 'static),
        has_pending_keys: bool,
    ) {
        SyncEncryptionHandlerObserver::on_cryptographer_state_changed(
            self.listener.as_ref(),
            cryptographer,
            has_pending_keys,
        );
    }

    fn on_passphrase_type_changed(&self, passphrase_type: PassphraseType, time: Time) {
        SyncEncryptionHandlerObserver::on_passphrase_type_changed(
            self.listener.as_ref(),
            passphrase_type,
            time,
        );
    }
}

impl SyncManagerImpl {
    /// `SyncManagerImpl(name, network_connection_tracker)`. The manager is
    /// uninitialized until [`SyncManagerImpl::init`] is called.
    /// `use_propagated_access_token` is the value of the feature
    /// `kSyncUsePropagatedAccessToken`.
    pub fn new(
        name: &str,
        network_connection_tracker: Rc<RefCell<dyn NetworkConnectionTrackerPort>>,
        use_propagated_access_token: bool,
    ) -> Rc<RefCell<SyncManagerImpl>> {
        Rc::new_cyclic(|self_ref| {
            RefCell::new(SyncManagerImpl {
                name: name.to_string(),
                self_ref: self_ref.clone(),
                use_propagated_access_token,
                network_connection_tracker,
                observers: Rc::new(RefCell::new(Vec::new())),
                connection_manager: None,
                data_type_registry: None,
                cycle_context: None,
                scheduler: None,
                sync_status_tracker: None,
                initialized: false,
                observing_network_connectivity_changes: false,
                debug_info_event_listener: Rc::new(DebugInfoEventListener::new()),
                protocol_event_buffer: ProtocolEventBuffer::new(&CommandLine::from_argv([])),
                sync_encryption_handler: None,
                encryption_observer_proxy: None,
                server_connection_listener: None,
                encryption_listener: None,
                debug_encryption_listener: None,
                network_listener: None,
                histograms: Histograms::default(),
            })
        })
    }

    /// Replaces the histogram handle that the invalidation statistics are
    /// recorded into.
    pub fn set_histograms(&mut self, histograms: Histograms) {
        self.histograms = histograms;
    }

    /// `Init(args)`. The C++ `DCHECK`s are `debug_assert!`s.
    pub fn init(&mut self, args: InitArgs<'_>) {
        debug_assert!(!self.initialized);
        debug_assert!(!args.cache_guid.is_empty());
        debug_assert!(args.poll_interval != TimeDelta::from_micros(0));

        self.encryption_observer_proxy = Some(args.encryption_observer_proxy);
        let debug_observer: Rc<dyn SyncManagerObserver<CycleSnapshot = SyncCycleSnapshot>> =
            self.debug_info_event_listener.clone();
        self.add_observer(debug_observer);

        // Register for encryption related changes now. We have to do this
        // before the initial download of control types or initializing the
        // encryption handler in order to receive notifications triggered
        // during encryption startup.
        let handler = args.encryption_handler;
        self.sync_encryption_handler = Some(handler.clone());
        let encryption_listener: Rc<dyn SyncEncryptionObserver> = Rc::new(EncryptionForwarder {
            manager: self.self_ref.clone(),
        });
        self.encryption_listener = Some(encryption_listener.clone());
        let debug_encryption_listener: Rc<dyn SyncEncryptionObserver> =
            Rc::new(DebugInfoEncryptionObserver {
                listener: self.debug_info_event_listener.clone(),
            });
        self.debug_encryption_listener = Some(debug_encryption_listener.clone());
        {
            let mut handler_ref = handler.borrow_mut();
            handler_ref.add_observer(encryption_listener);
            if let Some(proxy) = self.encryption_observer_proxy.clone() {
                handler_ref.add_observer(proxy);
            }
            handler_ref.add_observer(debug_encryption_listener);
        }

        // The status tracker reports to the observers. The observers are kept
        // in a list that the callback shares, so the callback does not borrow
        // the manager.
        let observers = self.observers.clone();
        let tracker = Rc::new(RefCell::new(SyncStatusTracker::new(Box::new(
            move |status: &SyncStatus| notify_sync_status_changed(&observers, status),
        ))));
        let has_keystore_key = !handler.borrow().need_keystore_key();
        tracker.borrow_mut().set_has_keystore_key(has_keystore_key);
        self.sync_status_tracker = Some(tracker.clone());

        let factory = args.engine_components_factory;
        let mut connection_manager =
            factory.build_connection_manager(&args.cache_guid, args.cancelation_signal);
        let server_listener: Rc<dyn ServerConnectionEventListener> =
            Rc::new(ServerConnectionForwarder {
                manager: self.self_ref.clone(),
            });
        connection_manager.add_listener(server_listener.clone());
        self.server_connection_listener = Some(server_listener);

        tracker.borrow_mut().set_cache_guid(&args.cache_guid);

        self.data_type_registry = Some(factory.build_data_type_registry(args.cancelation_signal));

        // Build a context, and the scheduler that runs with it.
        let engine_listener: Rc<
            RefCell<dyn SyncEngineEventListener<SyncCycleEvent = SyncCycleEvent>>,
        > = Rc::new(RefCell::new(EngineEventForwarder {
            manager: self.self_ref.clone(),
        }));
        let status_listener: Rc<
            RefCell<dyn SyncEngineEventListener<SyncCycleEvent = SyncCycleEvent>>,
        > = tracker.clone();
        let mut context = factory.build_context(
            connection_manager.as_mut(),
            vec![engine_listener, status_listener],
            &args.cache_guid,
            &args.birthday,
            &args.bag_of_chips,
            args.poll_interval,
            &args.account_email,
        );
        let mut scheduler =
            factory.build_scheduler(&self.name, context.as_mut(), args.cancelation_signal);
        scheduler.start(Mode::ConfigurationMode, Time::default());

        self.connection_manager = Some(connection_manager);
        self.cycle_context = Some(context);
        self.scheduler = Some(scheduler);

        self.initialized = true;
        let network_listener: Rc<dyn NetworkConnectionObserverPort> =
            Rc::new(NetworkConnectionForwarder {
                manager: self.self_ref.clone(),
            });
        self.network_connection_tracker
            .borrow_mut()
            .add_network_connection_observer(network_listener.clone());
        self.network_listener = Some(network_listener);
        self.debug_info_event_listener.initialization_complete();
    }

    /// `InitialSyncEndedTypes`. Empty before `init`.
    pub fn initial_sync_ended_types(&self) -> DataTypeSet {
        debug_assert!(self.initialized);
        self.data_type_registry
            .as_ref()
            .map(|registry| registry.initial_sync_ended_types())
            .unwrap_or_default()
    }

    /// `GetConnectedTypes`. Empty before `init`.
    pub fn get_connected_types(&self) -> DataTypeSet {
        debug_assert!(self.initialized);
        self.data_type_registry
            .as_ref()
            .map(|registry| registry.connected_types())
            .unwrap_or_default()
    }

    /// `ConfigureSyncer`: switches the scheduler to configuration mode, and
    /// schedules the configuration. `ready_task` runs when it is done.
    pub fn configure_syncer(
        &mut self,
        reason: ConfigureReason,
        to_download: DataTypeSet,
        sync_feature_state: SyncFeatureState,
        ready_task: Box<dyn FnOnce()>,
    ) {
        debug_assert!(self.initialized);
        let origin = get_origin_from_reason(reason);
        if let Some(scheduler) = self.scheduler.as_mut() {
            scheduler.start(Mode::ConfigurationMode, Time::default());
            scheduler.schedule_configuration(origin, to_download, ready_task);
        }
        if sync_feature_state != SyncFeatureState::Initializing {
            let enabled = sync_feature_state == SyncFeatureState::On;
            if let Some(context) = self.cycle_context.as_mut() {
                context.set_is_sync_feature_enabled(enabled);
            }
        }
    }

    /// `StartSyncingNormally`.
    pub fn start_syncing_normally(&mut self, last_poll_time: Time) {
        if let Some(scheduler) = self.scheduler.as_mut() {
            scheduler.start(Mode::NormalMode, last_poll_time);
        }
    }

    /// `StartConfiguration`.
    pub fn start_configuration(&mut self) {
        if let Some(scheduler) = self.scheduler.as_mut() {
            scheduler.start(Mode::ConfigurationMode, Time::default());
        }
    }

    /// `UpdateCredentials`. The legacy path, without the propagated token.
    pub fn update_credentials(&mut self, credentials: &SyncCredentials) {
        assert!(!self.use_propagated_access_token);
        debug_assert!(self.initialized);
        self.observing_network_connectivity_changes = true;
        let Some(connection_manager) = self.connection_manager.as_mut() else {
            return;
        };
        if !connection_manager.set_access_token_info(credentials.access_token_info.clone()) {
            // Auth token is known to be invalid, so exit early.
            return;
        }
        if let Some(scheduler) = self.scheduler.as_mut() {
            scheduler.on_credentials_updated();
        }
    }

    /// `InvalidateCredentials`.
    pub fn invalidate_credentials(&mut self) {
        assert!(!self.use_propagated_access_token);
        if let Some(connection_manager) = self.connection_manager.as_mut() {
            connection_manager.set_access_token_info(AccessTokenInfo::default());
        }
    }

    /// `OnCredentialsChanged`. The propagated token path.
    pub fn on_credentials_changed(&mut self) {
        assert!(self.use_propagated_access_token);
        if let Some(scheduler) = self.scheduler.as_mut() {
            scheduler.on_credentials_updated();
        }
    }

    /// `AddObserver`.
    pub fn add_observer(
        &mut self,
        observer: Rc<dyn SyncManagerObserver<CycleSnapshot = SyncCycleSnapshot>>,
    ) {
        self.observers.borrow_mut().push(observer);
    }

    /// `RemoveObserver`, by identity.
    pub fn remove_observer(
        &mut self,
        observer: &Rc<dyn SyncManagerObserver<CycleSnapshot = SyncCycleSnapshot>>,
    ) {
        self.observers
            .borrow_mut()
            .retain(|registered| !Rc::ptr_eq(registered, observer));
    }

    /// `ShutdownOnSyncThread`: drops the engine, and removes this manager from
    /// its collaborators.
    pub fn shutdown_on_sync_thread(&mut self) {
        self.scheduler = None;
        self.cycle_context = None;
        self.data_type_registry = None;
        // The handler pointer stays set, as in the C++ code, so that
        // `GetEncryptionHandler` still returns it after shutdown.
        if let Some(handler) = self.sync_encryption_handler.clone() {
            let mut handler = handler.borrow_mut();
            // The order is the C++ order: the debug listener, this manager, and
            // the proxy.
            if let Some(debug_listener) = self.debug_encryption_listener.take() {
                handler.remove_observer(&debug_listener);
            }
            if let Some(listener) = self.encryption_listener.take() {
                handler.remove_observer(&listener);
            }
            if let Some(proxy) = self.encryption_observer_proxy.as_ref() {
                handler.remove_observer(proxy);
            }
        }
        let debug_observer: Rc<dyn SyncManagerObserver<CycleSnapshot = SyncCycleSnapshot>> =
            self.debug_info_event_listener.clone();
        self.remove_observer(&debug_observer);
        // The connection manager may be absent when the manager was never
        // initialized, as the C++ comment says.
        if let Some(mut connection_manager) = self.connection_manager.take() {
            if let Some(listener) = self.server_connection_listener.take() {
                connection_manager.remove_listener(&listener);
            }
        }
        if let Some(listener) = self.network_listener.take() {
            self.network_connection_tracker
                .borrow_mut()
                .remove_network_connection_observer(&listener);
        }
        self.observing_network_connectivity_changes = false;
        self.initialized = false;
    }

    /// `OnConnectionChanged`: the network connectivity changed.
    pub fn on_connection_changed(&mut self, connection_type: ConnectionType) {
        // In the legacy model (without token propagation), observing network
        // connectivity changes is paused after an auth error, to prevent a sync
        // cycle with stale credentials. With the propagated token, the
        // scheduler waits for a token, so the change can be forwarded.
        if !self.observing_network_connectivity_changes && !self.use_propagated_access_token {
            return;
        }
        if let Some(scheduler) = self.scheduler.as_mut() {
            scheduler.on_connection_status_change(connection_type);
        }
    }

    /// `OnServerConnectionEvent`.
    pub fn on_server_connection_event(&mut self, event: &ServerConnectionEvent) {
        if event.connection_code == ServerConnectionCode::ServerConnectionOk {
            self.notify_connection_status(ConnectionStatus::Ok);
        }
        if event.connection_code == ServerConnectionCode::SyncAuthError {
            self.observing_network_connectivity_changes = false;
            self.notify_connection_status(ConnectionStatus::AuthError);
        }
        if event.connection_code == ServerConnectionCode::SyncServerError {
            self.notify_connection_status(ConnectionStatus::ServerError);
        }
    }

    /// `NudgeForInitialDownload`.
    pub fn nudge_for_initial_download(&mut self, data_type: DataType) {
        if let Some(scheduler) = self.scheduler.as_mut() {
            scheduler.schedule_initial_sync_nudge(data_type);
        }
    }

    /// `NudgeForCommit`.
    pub fn nudge_for_commit(&mut self, data_type: DataType) {
        self.debug_info_event_listener
            .on_nudge_from_datatype(data_type);
        if let Some(scheduler) = self.scheduler.as_mut() {
            scheduler.schedule_local_nudge(data_type);
        }
    }

    /// `SetHasPendingInvalidations`.
    pub fn set_has_pending_invalidations(
        &mut self,
        data_type: DataType,
        has_pending_invalidations: bool,
    ) {
        if let Some(scheduler) = self.scheduler.as_mut() {
            scheduler.set_has_pending_invalidations(data_type, has_pending_invalidations);
        }
        if let Some(tracker) = self.sync_status_tracker.clone() {
            tracker
                .borrow_mut()
                .set_has_pending_invalidations(data_type, has_pending_invalidations);
        }
    }

    /// `SetInvalidatorEnabled`.
    pub fn set_invalidator_enabled(&mut self, invalidator_enabled: bool) {
        if let Some(tracker) = self.sync_status_tracker.clone() {
            tracker
                .borrow_mut()
                .set_notifications_enabled(invalidator_enabled);
        }
        if let Some(scheduler) = self.scheduler.as_mut() {
            scheduler.set_notifications_enabled(invalidator_enabled);
        }
    }

    /// `OnIncomingInvalidation`.
    pub fn on_incoming_invalidation(
        &mut self,
        data_type: DataType,
        invalidation: Box<dyn SyncInvalidation>,
    ) {
        if let Some(registry) = self.data_type_registry.as_mut() {
            if !registry.record_remote_invalidation(data_type, invalidation) {
                DataTypeWorker::log_pending_invalidation_status(
                    &self.histograms,
                    PendingInvalidationStatus::DataTypeNotConnected,
                );
            }
        }
        if let Some(tracker) = self.sync_status_tracker.clone() {
            tracker.borrow_mut().increment_notifications_received();
        }
        if let Some(scheduler) = self.scheduler.as_mut() {
            scheduler.schedule_invalidation_nudge(data_type);
        }
    }

    /// `RefreshTypes`.
    pub fn refresh_types(&mut self, types: DataTypeSet) {
        let connected = self.get_connected_types();
        let types_to_refresh = types.intersection(connected);
        if !types_to_refresh.empty() {
            if let Some(scheduler) = self.scheduler.as_mut() {
                scheduler.schedule_local_refresh_request(types_to_refresh);
            }
        }
    }

    /// `GetDataTypeConnector`. The registry is the connector of the data
    /// types. `None` before `init`.
    pub fn get_data_type_connector(&mut self) -> Option<&mut dyn DataTypeRegistryPort> {
        self.data_type_registry
            .as_mut()
            .map(|registry| registry.as_mut() as &mut dyn DataTypeRegistryPort)
    }

    /// `cache_guid`. Empty before `init`.
    pub fn cache_guid(&self) -> String {
        debug_assert!(self.initialized);
        self.cycle_context
            .as_ref()
            .map(|context| context.cache_guid())
            .unwrap_or_default()
    }

    /// `birthday`. Empty before `init`.
    pub fn birthday(&self) -> String {
        debug_assert!(self.initialized);
        self.cycle_context
            .as_ref()
            .map(|context| context.birthday())
            .unwrap_or_default()
    }

    /// `bag_of_chips`. Empty before `init`.
    pub fn bag_of_chips(&self) -> Vec<u8> {
        debug_assert!(self.initialized);
        self.cycle_context
            .as_ref()
            .map(|context| context.bag_of_chips())
            .unwrap_or_default()
    }

    /// `HasUnsyncedItemsForTest`.
    pub fn has_unsynced_items_for_test(&self) -> bool {
        self.data_type_registry
            .as_ref()
            .is_some_and(|registry| registry.has_unsynced_items())
    }

    /// `GetEncryptionHandler`. `None` before `init`.
    pub fn get_encryption_handler(&self) -> Option<Rc<RefCell<dyn SyncEncryptionHandlerPort>>> {
        self.sync_encryption_handler.clone()
    }

    /// `GetBufferedProtocolEvents`.
    pub fn get_buffered_protocol_events(&self) -> Vec<Box<dyn ProtocolEvent>> {
        self.protocol_event_buffer.get_buffered_protocol_events()
    }

    /// `OnCookieJarChanged`.
    pub fn on_cookie_jar_changed(&mut self, account_mismatch: bool) {
        if let Some(context) = self.cycle_context.as_mut() {
            context.set_cookie_jar_mismatch(account_mismatch);
        }
    }

    /// `UpdateActiveDevicesInvalidationInfo`.
    pub fn update_active_devices_invalidation_info(&mut self, info: ActiveDevicesInvalidationInfo) {
        if let Some(context) = self.cycle_context.as_mut() {
            context.set_active_devices_invalidation_info(info);
        }
    }

    /// `OnEncryptedTypesChanged`.
    pub fn on_encrypted_types_changed(
        &mut self,
        encrypted_types: DataTypeSet,
        _encrypt_everything: bool,
    ) {
        if let Some(tracker) = self.sync_status_tracker.clone() {
            tracker.borrow_mut().set_encrypted_types(encrypted_types);
        }
    }

    /// `OnCryptographerStateChanged`.
    pub fn on_cryptographer_state_changed(&mut self, can_encrypt: bool, has_pending_keys: bool) {
        let Some(handler) = self.sync_encryption_handler.clone() else {
            return;
        };
        let Some(tracker) = self.sync_status_tracker.clone() else {
            return;
        };
        let (migration_time, debug_info, has_keystore_key) = {
            let handler = handler.borrow();
            (
                handler.keystore_migration_time(),
                handler.trusted_vault_debug_info(),
                !handler.need_keystore_key(),
            )
        };
        let mut tracker = tracker.borrow_mut();
        tracker.set_cryptographer_can_encrypt(can_encrypt);
        tracker.set_crypto_has_pending_keys(has_pending_keys);
        tracker.set_keystore_migration_time(migration_time);
        tracker.set_trusted_vault_debug_info(&debug_info);
        tracker.set_has_keystore_key(has_keystore_key);
    }

    /// `OnPassphraseTypeChanged`.
    pub fn on_passphrase_type_changed(
        &mut self,
        passphrase_type: PassphraseType,
        _explicit_passphrase_time: Time,
    ) {
        let Some(handler) = self.sync_encryption_handler.clone() else {
            return;
        };
        let Some(tracker) = self.sync_status_tracker.clone() else {
            return;
        };
        let migration_time = handler.borrow().keystore_migration_time();
        let mut tracker = tracker.borrow_mut();
        tracker.set_passphrase_type(passphrase_type);
        tracker.set_keystore_migration_time(migration_time);
    }

    /// `OnSyncCycleEvent`.
    pub fn on_sync_cycle_event(&mut self, event: &SyncCycleEvent) {
        // Only send an event if this is due to a cycle ending and this cycle
        // concludes a canonical "sync" process; that is, based on what is known
        // locally we are "all happy" and up to date. Notifications are sent at
        // the end of every sync cycle, regardless of whether we should sync
        // again.
        if event.what_happened == EventCause::SyncCycleEnded && self.initialized {
            for_each_observer(&self.observers, |observer| {
                observer.on_sync_cycle_completed(&event.snapshot)
            });
        }
    }

    /// `OnActionableProtocolError`.
    pub fn on_actionable_protocol_error(&mut self, error: &SyncProtocolError) {
        for_each_observer(&self.observers, |observer| {
            observer.on_actionable_protocol_error(error)
        });
    }

    /// `OnRetryTimeChanged`. Does nothing.
    pub fn on_retry_time_changed(&mut self, _retry_time: Time) {}

    /// `OnThrottledTypesChanged`. Does nothing.
    pub fn on_throttled_types_changed(&mut self, _throttled_types: DataTypeSet) {}

    /// `OnBackedOffTypesChanged`. Does nothing.
    pub fn on_backed_off_types_changed(&mut self, _backed_off_types: DataTypeSet) {}

    /// `OnMigrationRequested`.
    pub fn on_migration_requested(&mut self, types: DataTypeSet) {
        for_each_observer(&self.observers, |observer| {
            observer.on_migration_requested(types)
        });
    }

    /// `OnProtocolEvent`.
    pub fn on_protocol_event(&mut self, event: &dyn ProtocolEvent) {
        self.protocol_event_buffer.record_protocol_event(event);
        for_each_observer(&self.observers, |observer| {
            observer.on_protocol_event(event)
        });
    }

    /// Reports a connection status to the observers, as the C++
    /// `OnServerConnectionEvent` does.
    fn notify_connection_status(&self, status: ConnectionStatus) {
        for_each_observer(&self.observers, |observer| {
            observer.on_connection_status_change(status)
        });
    }
}

#[cfg(test)]
mod tests;
