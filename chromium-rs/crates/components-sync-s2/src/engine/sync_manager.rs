// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/sync_manager.h` and `.cc`.
//!
//! The C++ `SyncManager::Observer` is [`SyncManagerObserver`], and
//! `SyncManager::InitArgs` is [`InitArgs`]. The C++ `SyncManager::SyncFeatureState`
//! is [`SyncFeatureState`].

use std::rc::Rc;

use chromium_base::time::{Time, TimeDelta};
use components_sync_base_2::{DataType, DataTypeSet};
use components_sync_s1::base::sync_invalidation::SyncInvalidation;
use components_sync_s1::engine::active_devices_invalidation_info::ActiveDevicesInvalidationInfo;
use components_sync_s1::engine::cancelation_signal::CancelationSignal;
use components_sync_s1::engine::configure_reason::ConfigureReason;
use components_sync_s1::engine::connection_status::ConnectionStatus;
use components_sync_s1::engine::data_type_connector::DataTypeConnector;
use components_sync_s1::engine::engine_components_factory::EngineComponentsFactory;
use components_sync_s1::engine::events::protocol_event::ProtocolEvent;
use components_sync_s1::engine::sync_credentials::SyncCredentials;
use components_sync_s1::engine::sync_encryption_handler::{
    SyncEncryptionHandler, SyncEncryptionHandlerObserver,
};

use super::sync_protocol_error::SyncProtocolError;
use super::sync_status::SyncStatus;

/// `SyncManager::Observer`: notifications from the sync manager. Observers are
/// called on the sync sequence, through shared references, as the observer list
/// of `chromium_base::observers` does.
pub trait SyncManagerObserver {
    /// The snapshot of a sync cycle. The C++ `SyncCycleSnapshot` is not in this
    /// slice.
    type CycleSnapshot;

    /// A round-trip sync cycle took place and the syncer has resolved any
    /// conflicts that may have arisen.
    fn on_sync_cycle_completed(&self, snapshot: &Self::CycleSnapshot);

    /// The status of the connection to the sync server has changed.
    fn on_connection_status_change(&self, status: ConnectionStatus);

    fn on_actionable_protocol_error(&self, sync_protocol_error: &SyncProtocolError);

    fn on_migration_requested(&self, types: DataTypeSet);

    fn on_protocol_event(&self, event: &dyn ProtocolEvent);

    fn on_sync_status_changed(&self, status: &SyncStatus);
}

/// `SyncManager::SyncFeatureState`: the state of the sync feature. It is
/// `Initializing` until the actual state is known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncFeatureState {
    Initializing,
    On,
    Off,
}

/// `SyncManager::InitArgs`: the arguments for initializing a sync manager.
///
/// The C++ `unique_ptr` fields are owned values here. The C++ `raw_ptr` fields
/// are borrows, which must outlive the sync manager.
pub struct InitArgs<'a, F, H>
where
    F: EngineComponentsFactory,
    H: SyncEncryptionHandler,
{
    pub encryption_observer_proxy: Option<
        Box<
            dyn SyncEncryptionHandlerObserver<
                    Verifier = H::Verifier,
                    Cryptographer = H::Cryptographer,
                > + 'a,
        >,
    >,
    /// Must outlive the sync manager.
    pub extensions_activity: Option<&'a mut F::ExtensionsActivity>,
    pub engine_components_factory: Option<Box<F>>,
    /// Must outlive the sync manager.
    pub encryption_handler: Option<&'a mut H>,
    /// Carries shutdown requests across sequences. It cuts short any network
    /// I/O and tells the syncer to exit early. Must outlive the sync manager.
    pub cancelation_signal: Option<&'a CancelationSignal>,
    /// Must outlive the sync manager. The C++ type is not in this slice.
    pub sync_access_token_fetcher: Option<&'a mut F::AccessTokenFetcher>,
    /// The polling interval. Must not be zero.
    pub poll_interval: TimeDelta,
    /// The initial authoritative values, usually read from prefs.
    pub cache_guid: String,
    pub birthday: String,
    pub bag_of_chips: String,
    pub account_email: String,
}

impl<F, H> Default for InitArgs<'_, F, H>
where
    F: EngineComponentsFactory,
    H: SyncEncryptionHandler,
{
    fn default() -> Self {
        Self {
            encryption_observer_proxy: None,
            extensions_activity: None,
            engine_components_factory: None,
            encryption_handler: None,
            cancelation_signal: None,
            sync_access_token_fetcher: None,
            poll_interval: TimeDelta::from_micros(0),
            cache_guid: String::new(),
            birthday: String::new(),
            bag_of_chips: String::new(),
            account_email: String::new(),
        }
    }
}

/// `SyncManager`: the sync engine's main interface. It lives on the sync
/// sequence.
pub trait SyncManager {
    /// Builds the components of the engine. `InitArgs` names it.
    type Factory: EngineComponentsFactory;
    /// The encryption handler of the engine.
    type EncryptionHandler: SyncEncryptionHandler;
    /// The snapshot of a sync cycle, as the observers see it.
    type CycleSnapshot;
    /// The connector that registers data types with the engine.
    type Connector: DataTypeConnector;

    /// Initializes the sync manager with `args`. The implementation may take
    /// the owned fields out of `args`.
    fn init(&mut self, args: &mut InitArgs<'_, Self::Factory, Self::EncryptionHandler>);

    /// The types for which the initial sync has ended.
    fn initial_sync_ended_types(&mut self) -> DataTypeSet;

    fn get_connected_types(&mut self) -> DataTypeSet;

    /// Updates the tokens that the sync engine uses. The email must not change.
    fn update_credentials(&mut self, credentials: &SyncCredentials);

    /// Clears the authentication tokens.
    fn invalidate_credentials(&mut self);

    /// Notifies that the credentials have changed, when access token
    /// propagation is enabled.
    fn on_credentials_changed(&mut self);

    /// Puts the syncer in normal mode, ready to perform nudges and polls.
    fn start_syncing_normally(&mut self, last_poll_time: Time);

    /// Puts the syncer in configuration mode. Only configuration sync cycles run,
    /// and no local changes are committed to the server.
    fn start_configuration(&mut self);

    /// Switches to configuration mode and performs the configuration tasks that
    /// `reason` and `to_download` need. The syncer stays in configuration mode
    /// until [`SyncManager::start_syncing_normally`] is called. `ready_task` is
    /// called when the configuration completes.
    fn configure_syncer(
        &mut self,
        reason: ConfigureReason,
        to_download: DataTypeSet,
        sync_feature_state: SyncFeatureState,
        ready_task: Box<dyn FnOnce()>,
    );

    /// Informs the syncer of a change in the invalidator's state.
    fn set_invalidator_enabled(&mut self, invalidator_enabled: bool);

    /// Informs the syncer that its cached information about a type is obsolete.
    fn on_incoming_invalidation(
        &mut self,
        data_type: DataType,
        invalidation: Box<dyn SyncInvalidation>,
    );

    /// Adds an observer of sync events. It is fine to call this before the
    /// initialization completes.
    fn add_observer(
        &mut self,
        observer: Rc<dyn SyncManagerObserver<CycleSnapshot = Self::CycleSnapshot>>,
    );

    /// Removes an observer. Call this when the observer is destroyed.
    fn remove_observer(
        &mut self,
        observer: &Rc<dyn SyncManagerObserver<CycleSnapshot = Self::CycleSnapshot>>,
    );

    fn shutdown_on_sync_thread(&mut self);

    /// The connector of this sync manager. In contrast with the proxy, every
    /// call is synchronous, so use it on the sync sequence.
    fn get_data_type_connector(&mut self) -> &mut Self::Connector;

    /// A connector that owns its link to the sync manager.
    fn get_data_type_connector_proxy(&mut self) -> Box<Self::Connector>;

    /// The cache GUID of the database that is open. Requires that the sync
    /// manager is initialized.
    fn cache_guid(&mut self) -> String;

    /// The birthday of the database that is open. Requires that the sync
    /// manager is initialized.
    fn birthday(&mut self) -> String;

    /// The bag of chips of the database that is open. Requires that the sync
    /// manager is initialized.
    fn bag_of_chips(&mut self) -> String;

    /// Whether there are remaining unsynced items.
    fn has_unsynced_items_for_test(&mut self) -> bool;

    /// The encryption handler of the sync manager.
    fn get_encryption_handler(&mut self) -> &mut Self::EncryptionHandler;

    /// Asks the sync manager to fetch updates for `types`.
    fn refresh_types(&mut self, types: DataTypeSet);

    /// The buffered protocol events. The buffer is not cleared.
    fn get_buffered_protocol_events(&mut self) -> Vec<Box<dyn ProtocolEvent>>;

    /// Updates the tracking of whether the cookie jar has a mismatch with the
    /// chrome account. This does not trigger a sync cycle.
    fn on_cookie_jar_changed(&mut self, account_mismatch: bool);

    /// Updates the invalidation information from the known active devices.
    fn update_active_devices_invalidation_info(
        &mut self,
        active_devices_invalidation_info: ActiveDevicesInvalidationInfo,
    );
}
