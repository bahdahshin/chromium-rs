// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/cycle/sync_cycle_context.h` and `.cc`.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::time::TimeDelta;
use chromium_proto::components::sync::protocol::sync::ClientStatus;
use components_sync_base_2::data_type::DataTypeSet;
use components_sync_s1::engine::active_devices_invalidation_info::ActiveDevicesInvalidationInfo;
use components_sync_s10::engine::sync_cycle_event::SyncCycleEvent;
use components_sync_s3::base::extensions_activity::ExtensionsActivity;
use components_sync_s3::engine::sync_access_token_fetcher::SyncAccessTokenFetcher;
use components_sync_s4::engine::sync_engine_event_listener::SyncEngineEventListener;
use components_sync_s5::debug_info_getter::DebugInfoGetter;
use components_sync_s7::engine::net::server_connection_manager::{
    PostBufferTransport, ServerConnectionManager,
};

use crate::data_type_registry::DataTypeRegistry;

/// `kDefaultMaxCommitBatchSize`: the default number of items in one commit.
pub const DEFAULT_MAX_COMMIT_BATCH_SIZE: i32 = 25;

/// `SyncEngineEventListener` observers, as the cycle context holds them. The
/// C++ `ObserverList` holds raw pointers that the caller owns.
pub type ListenerRefs<'a> =
    Vec<&'a mut dyn SyncEngineEventListener<SyncCycleEvent = SyncCycleEvent>>;

/// `SyncCycleContext`: the state that one sync cycle shares with the components
/// that it runs. The components are borrowed, not owned, as in the C++.
pub struct SyncCycleContext<'a, T: PostBufferTransport> {
    /// `connection_manager_`. Not owned.
    connection_manager: &'a mut ServerConnectionManager<T>,
    /// `listeners_`. Not owned.
    listeners: ListenerRefs<'a>,
    /// `extensions_activity_`. Shared with the other users of it.
    extensions_activity: Rc<ExtensionsActivity>,
    /// Whether the notification channel is authorized and open.
    notifications_enabled: bool,
    cache_guid: String,
    birthday: String,
    bag_of_chips: Vec<u8>,
    /// The server limits the number of items per commit.
    max_commit_batch_size: i32,
    /// The server limits the total `EntitySpecifics` bytes per commit.
    max_target_commit_batch_specifics_bytes: usize,
    /// `debug_info_getter_`. Not owned.
    debug_info_getter: &'a mut dyn DebugInfoGetter,
    /// `data_type_registry_`. Not owned.
    data_type_registry: Rc<RefCell<DataTypeRegistry>>,
    /// The status information that is sent to the server.
    client_status: ClientStatus,
    /// Whether the cookie jar accounts differ from the Chrome account.
    cookie_jar_mismatch: bool,
    active_devices_invalidation_info: ActiveDevicesInvalidationInfo,
    poll_interval: TimeDelta,
    /// The email of the account being synced.
    account_email: String,
    /// `sync_access_token_fetcher_`. Not owned.
    sync_access_token_fetcher: &'a mut dyn SyncAccessTokenFetcher,
}

impl<'a, T: PostBufferTransport> SyncCycleContext<'a, T> {
    /// `SyncCycleContext(...)`. Every listener is added as an observer, in the
    /// order given.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        connection_manager: &'a mut ServerConnectionManager<T>,
        extensions_activity: Rc<ExtensionsActivity>,
        listeners: ListenerRefs<'a>,
        debug_info_getter: &'a mut dyn DebugInfoGetter,
        data_type_registry: Rc<RefCell<DataTypeRegistry>>,
        cache_guid: &str,
        birthday: &str,
        bag_of_chips: &[u8],
        poll_interval: TimeDelta,
        account_email: &str,
        sync_access_token_fetcher: &'a mut dyn SyncAccessTokenFetcher,
    ) -> Self {
        debug_assert!(poll_interval != TimeDelta::ZERO);
        Self {
            connection_manager,
            listeners,
            extensions_activity,
            notifications_enabled: false,
            cache_guid: cache_guid.to_owned(),
            birthday: birthday.to_owned(),
            bag_of_chips: bag_of_chips.to_owned(),
            max_commit_batch_size: DEFAULT_MAX_COMMIT_BATCH_SIZE,
            max_target_commit_batch_specifics_bytes: usize::MAX,
            debug_info_getter,
            data_type_registry,
            client_status: ClientStatus::default(),
            cookie_jar_mismatch: false,
            active_devices_invalidation_info: ActiveDevicesInvalidationInfo::create_uninitialized(),
            poll_interval,
            account_email: account_email.to_owned(),
            sync_access_token_fetcher,
        }
    }

    /// `GetConnectedTypes`: the types of the registry that have a worker.
    pub fn get_connected_types(&self) -> DataTypeSet {
        self.data_type_registry.borrow().get_connected_types()
    }

    /// `connection_manager()`.
    pub fn connection_manager(&mut self) -> &mut ServerConnectionManager<T> {
        self.connection_manager
    }

    /// `extensions_activity()`.
    pub fn extensions_activity(&self) -> &ExtensionsActivity {
        &self.extensions_activity
    }

    /// `debug_info_getter()`.
    pub fn debug_info_getter(&mut self) -> &mut dyn DebugInfoGetter {
        self.debug_info_getter
    }

    /// `set_notifications_enabled`.
    pub fn set_notifications_enabled(&mut self, enabled: bool) {
        self.notifications_enabled = enabled;
    }

    /// `notifications_enabled()`.
    pub fn notifications_enabled(&self) -> bool {
        self.notifications_enabled
    }

    /// `cache_guid()`.
    pub fn cache_guid(&self) -> &str {
        &self.cache_guid
    }

    /// `set_birthday`. The birthday must be empty before it is set.
    pub fn set_birthday(&mut self, birthday: &str) {
        debug_assert!(self.birthday.is_empty());
        self.birthday = birthday.to_owned();
    }

    /// `birthday()`.
    pub fn birthday(&self) -> &str {
        &self.birthday
    }

    /// `set_bag_of_chips`: a serialized `sync_pb::ChipBag`.
    pub fn set_bag_of_chips(&mut self, bag_of_chips: &[u8]) {
        self.bag_of_chips = bag_of_chips.to_owned();
    }

    /// `bag_of_chips()`.
    pub fn bag_of_chips(&self) -> &[u8] {
        &self.bag_of_chips
    }

    /// `account_email()`.
    pub fn account_email(&self) -> &str {
        &self.account_email
    }

    /// `set_max_commit_batch_size`.
    pub fn set_max_commit_batch_size(&mut self, batch_size: i32) {
        self.max_commit_batch_size = batch_size;
    }

    /// `max_commit_batch_size()`.
    pub fn max_commit_batch_size(&self) -> i32 {
        self.max_commit_batch_size
    }

    /// `set_max_target_commit_batch_specifics_bytes`.
    ///
    /// # Panics
    ///
    /// Panics where the C++ `CHECK_GT`s: the size must be positive.
    pub fn set_max_target_commit_batch_specifics_bytes(&mut self, batch_bytes: usize) {
        assert!(batch_bytes > 0);
        self.max_target_commit_batch_specifics_bytes = batch_bytes;
    }

    /// `max_target_commit_batch_specifics_bytes()`.
    pub fn max_target_commit_batch_specifics_bytes(&self) -> usize {
        self.max_target_commit_batch_specifics_bytes
    }

    /// `listeners()`: the observers of the cycle events.
    pub fn listeners(&mut self) -> &mut ListenerRefs<'a> {
        &mut self.listeners
    }

    /// `set_is_sync_feature_enabled`.
    pub fn set_is_sync_feature_enabled(&mut self, value: bool) {
        self.client_status.is_sync_feature_enabled = Some(value);
    }

    /// `client_status()`.
    pub fn client_status(&self) -> &ClientStatus {
        &self.client_status
    }

    /// `data_type_registry()`.
    pub fn data_type_registry(&self) -> Rc<RefCell<DataTypeRegistry>> {
        Rc::clone(&self.data_type_registry)
    }

    /// `cookie_jar_mismatch()`.
    pub fn cookie_jar_mismatch(&self) -> bool {
        self.cookie_jar_mismatch
    }

    /// `set_cookie_jar_mismatch`.
    pub fn set_cookie_jar_mismatch(&mut self, cookie_jar_mismatch: bool) {
        self.cookie_jar_mismatch = cookie_jar_mismatch;
    }

    /// `poll_interval()`.
    pub fn poll_interval(&self) -> TimeDelta {
        self.poll_interval
    }

    /// `set_poll_interval`. The interval must not be zero.
    pub fn set_poll_interval(&mut self, interval: TimeDelta) {
        debug_assert!(interval != TimeDelta::ZERO);
        self.poll_interval = interval;
    }

    /// `active_devices_invalidation_info()`.
    pub fn active_devices_invalidation_info(&self) -> &ActiveDevicesInvalidationInfo {
        &self.active_devices_invalidation_info
    }

    /// `set_active_devices_invalidation_info`.
    pub fn set_active_devices_invalidation_info(
        &mut self,
        active_devices_invalidation_info: ActiveDevicesInvalidationInfo,
    ) {
        self.active_devices_invalidation_info = active_devices_invalidation_info;
    }

    /// `sync_access_token_fetcher()`.
    pub fn sync_access_token_fetcher(&mut self) -> &mut dyn SyncAccessTokenFetcher {
        self.sync_access_token_fetcher
    }
}
