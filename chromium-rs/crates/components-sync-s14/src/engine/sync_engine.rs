// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/sync_engine.h` and `.cc`.
//!
//! `SyncEngine` is an interface, so it is a trait. The C++ `scoped_refptr`s and
//! `raw_ptr`s of [`InitParams`] are `Rc`s and references.

use std::rc::Rc;

use chromium_base::time::Time;
use components_services_s1::os_crypt_async::common::encryptor::Encryptor;
use components_signin_s5::account_info::CoreAccountInfo;
use components_sync_base_2::data_type::DataTypeSet;
use components_sync_s1::base::custom_passphrase_bootstrap_token::CustomPassphraseBootstrapToken;
use components_sync_s1::engine::engine_components_factory::EngineComponentsFactory;
use components_sync_s1::engine::shutdown_reason::ShutdownReason;
use components_sync_s1::engine::sync_credentials::SyncCredentials;
use components_sync_s1::engine::sync_encryption_handler::SyncEncryptionHandlerObserver;
use components_sync_s2::engine::sync_engine_host::SyncEngineHost;
use components_sync_s2::engine::sync_status::SyncStatus;
use components_sync_s3::base::extensions_activity::ExtensionsActivity;
use components_sync_s3::engine::data_type_configurer::DataTypeConfigurer;
use services_on_device_model_s3::sync_manager_factory::SyncManagerFactory;

/// `SyncEngine::InitParams`: the options of [`SyncEngine::initialize`].
///
/// `H` is the host, `O` the encryption observer and `F` the components factory.
/// They are type parameters, since the traits have associated types that a
/// trait object would have to name.
pub struct InitParams<H: SyncEngineHost + ?Sized, O: ?Sized, F: ?Sized> {
    /// `host`. The C++ `raw_ptr` is only observed. Here the caller shares the
    /// host through an `Rc`, and the engine keeps that share.
    pub host: Option<Rc<H>>,
    pub encryption_observer_proxy: Option<Box<O>>,
    pub extensions_activity: Option<Rc<ExtensionsActivity>>,
    pub authenticated_account_info: CoreAccountInfo,
    pub sync_manager_factory: Option<Box<SyncManagerFactory>>,
    pub engine_components_factory: Option<Box<F>>,
    pub encryptor: Option<Rc<Encryptor>>,
}

impl<H: SyncEngineHost + ?Sized, O: ?Sized, F: ?Sized> Default for InitParams<H, O, F> {
    fn default() -> Self {
        Self {
            host: None,
            encryption_observer_proxy: None,
            extensions_activity: None,
            authenticated_account_info: CoreAccountInfo::default(),
            sync_manager_factory: None,
            engine_components_factory: None,
            encryptor: None,
        }
    }
}

/// `SyncEngine`: the interface into the sync engine, which performs the
/// communication between the data types and the sync server. It lives on the UI
/// thread.
pub trait SyncEngine: DataTypeConfigurer {
    /// The host of the engine, as [`InitParams::host`] takes it.
    type Host: SyncEngineHost + ?Sized;
    /// The observer of the encryption handler, as [`InitParams`] takes it.
    type EncryptionObserver: SyncEncryptionHandlerObserver + ?Sized;
    /// The factory of the engine components, as [`InitParams`] takes it.
    type ComponentsFactory: EngineComponentsFactory + ?Sized;

    /// `Initialize`: starts the asynchronous initialization.
    fn initialize(
        &mut self,
        params: InitParams<Self::Host, Self::EncryptionObserver, Self::ComponentsFactory>,
    );

    /// `IsInitialized`: whether the initialization has finished.
    fn is_initialized(&self) -> bool;

    /// `TriggerRefresh`: triggers a sync cycle for `types`.
    fn trigger_refresh(&mut self, types: &DataTypeSet);

    /// `UpdateCredentials`. The credentials must be complete: to invalidate them,
    /// use [`Self::invalidate_credentials`].
    fn update_credentials(&mut self, credentials: &SyncCredentials);

    /// `InvalidateCredentials`.
    fn invalidate_credentials(&mut self);

    /// `OnCredentialsChanged`: the credentials changed, with access token
    /// propagation enabled.
    fn on_credentials_changed(&mut self);

    /// `GetCacheGuid`.
    fn get_cache_guid(&self) -> String;

    /// `GetBirthday`.
    fn get_birthday(&self) -> String;

    /// `GetLastSyncedTimeForDebugging`.
    fn get_last_synced_time_for_debugging(&self) -> Time;

    /// `StartConfiguration`: only the initial data of the new types is
    /// downloaded, and no local change is committed.
    fn start_configuration(&mut self);

    /// `StartSyncingWithServer`: lets changes leave and enter the browser.
    fn start_syncing_with_server(&mut self);

    /// `StartHandlingInvalidations`: must be called once the types are
    /// configured.
    fn start_handling_invalidations(&mut self);

    /// `SetEncryptionPassphrase`. It is an error if an explicit passphrase is
    /// set already, or if there are pending keys.
    fn set_encryption_passphrase(&mut self, passphrase: &str);

    /// `SetTrustedVaultEncryptionPassphrase`: transitions from the keystore
    /// passphrase to the trusted vault one. `done_cb` gets `true` once committed,
    /// or `false` if ignored or superseded.
    fn set_trusted_vault_encryption_passphrase(
        &mut self,
        key: &[u8],
        version: i32,
        done_cb: Box<dyn FnOnce(bool)>,
    );

    /// `SetDecryptionPassphrase`. It is an error to call it without pending keys.
    fn set_decryption_passphrase(&mut self, passphrase: &str);

    /// `SetDecryptionBootstrapToken`.
    fn set_decryption_bootstrap_token(&mut self, bootstrap_token: &CustomPassphraseBootstrapToken);

    /// `AddTrustedVaultDecryptionKeys`: new keys that may decrypt the pending
    /// Nigori keys. `done_cb` runs at the very end.
    fn add_trusted_vault_decryption_keys(&mut self, keys: &[Vec<u8>], done_cb: Box<dyn FnOnce()>);

    /// `StopSyncingForShutdown`: cuts short the long tasks, so that the shutdown
    /// task does not wait long. It comes before [`Self::shutdown`].
    fn stop_syncing_for_shutdown(&mut self);

    /// `Shutdown`.
    fn shutdown(&mut self, reason: ShutdownReason);

    /// `GetDetailedStatus`.
    fn get_detailed_status(&self) -> &SyncStatus;

    /// `HasUnsyncedItemsForTest`: whether local changes wait to be synced. Only
    /// call it after `OnInitializationComplete`.
    fn has_unsynced_items_for_test(&self, cb: Box<dyn FnOnce(bool)>);

    /// `GetThrottledDataTypesForTest`.
    fn get_throttled_data_types_for_test(&self, cb: Box<dyn FnOnce(DataTypeSet)>);

    /// `RequestBufferedProtocolEventsAndEnableForwarding`: forwards the buffered
    /// protocol events, and forwards the new ones from now on. Repeated calls can
    /// emit the same events several times.
    fn request_buffered_protocol_events_and_enable_forwarding(&mut self);

    /// `DisableProtocolEventForwarding`.
    fn disable_protocol_event_forwarding(&mut self);

    /// `OnCookieJarChanged`: the cookie jar changed. See
    /// `SyncManager::OnCookieJarChanged`.
    fn on_cookie_jar_changed(&mut self, account_mismatch: bool, callback: Box<dyn FnOnce()>);

    /// `IsNextPollTimeInThePast`: whether the poll interval has elapsed since the
    /// last known poll time. The next periodic cycle is then likely, but not
    /// certain.
    fn is_next_poll_time_in_the_past(&self) -> bool;

    /// `IsInitialInvalidationConnectionReady`: whether the first invalidations
    /// connection is up, and the startup invalidations queued before that have
    /// been processed.
    fn is_initial_invalidation_connection_ready(&self) -> bool;
}
