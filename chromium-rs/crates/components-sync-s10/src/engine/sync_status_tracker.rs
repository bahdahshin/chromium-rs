// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/sync_status_tracker.h` and `.cc`.

use chromium_base::time::Time;
use chromium_proto::components::sync::protocol::nigori_specifics::NigoriSpecifics_TrustedVaultDebugInfo;
use components_sync_base_2::{DataType, DataTypeSet};
use components_sync_s1::base::passphrase_enums::PassphraseType;
use components_sync_s1::engine::events::protocol_event::ProtocolEvent;
use components_sync_s2::engine::sync_protocol_error::SyncProtocolError;
use components_sync_s2::engine::sync_status::SyncStatus;
use components_sync_s4::engine::sync_engine_event_listener::SyncEngineEventListener;

use crate::engine::sync_cycle_event::{EventCause, SyncCycleEvent};

/// `SyncStatusTracker`: keeps the current [`SyncStatus`] up to date from the
/// events of the sync engine, and passes each new status to the callback.
///
/// The C++ checks that it is used on one sequence. This port is used from the
/// thread that owns it, and the callback is called in place of `Run`.
pub struct SyncStatusTracker {
    /// `status_`: the status that the events update.
    pub(crate) status: SyncStatus,
    /// `status_changed_callback_`.
    status_changed_callback: Box<dyn Fn(&SyncStatus)>,
}

impl SyncStatusTracker {
    /// `SyncStatusTracker(status_changed_callback)`.
    pub fn new(status_changed_callback: Box<dyn Fn(&SyncStatus)>) -> Self {
        Self {
            status: SyncStatus::default(),
            status_changed_callback,
        }
    }

    fn notify(&self) {
        (self.status_changed_callback)(&self.status);
    }

    /// `CreateBlankStatus`: the status is initialized with the previous status
    /// value. Variables whose values accumulate (such as lifetime counters like
    /// `updates_received`) are not cleared here.
    pub(crate) fn create_blank_status(&self) -> SyncStatus {
        let mut status = self.status.clone();
        status.server_conflicts = 0;
        status.committed_count = 0;
        status
    }

    /// `CalcSyncing`: examines the syncer to calculate the syncing state and the
    /// unsynced count, and returns a status with the new values.
    pub(crate) fn calc_syncing(&self, event: &SyncCycleEvent) -> SyncStatus {
        let mut status = self.create_blank_status();
        let snapshot = &event.snapshot;
        status.server_conflicts = snapshot.num_server_conflicts();
        status.committed_count = snapshot.model_neutral_state().num_successful_commits;

        match event.what_happened {
            EventCause::SyncCycleBegin => {
                status.syncing = true;
            }
            EventCause::SyncCycleEnded => {
                status.syncing = false;
                // Accumulate the update count only once per cycle, to avoid
                // double-counting.
                let state = snapshot.model_neutral_state();
                status.updates_received = status
                    .updates_received
                    .saturating_add(state.num_updates_downloaded_total);
                status.tombstone_updates_received = status
                    .tombstone_updates_received
                    .saturating_add(state.num_tombstone_updates_downloaded_total);
                status.num_commits_total = status
                    .num_commits_total
                    .saturating_add(state.num_successful_commits);
            }
            EventCause::StatusChanged => {}
        }
        status
    }

    /// `SetNotificationsEnabled`.
    pub fn set_notifications_enabled(&mut self, notifications_enabled: bool) {
        self.status.notifications_enabled = notifications_enabled;
        self.notify();
    }

    /// `IncrementNotificationsReceived`.
    pub fn increment_notifications_received(&mut self) {
        self.status.notifications_received = self.status.notifications_received.saturating_add(1);
        self.notify();
    }

    /// `SetEncryptedTypes`.
    pub fn set_encrypted_types(&mut self, types: DataTypeSet) {
        self.status.encrypted_types = types;
        self.notify();
    }

    /// `SetCryptographerCanEncrypt`.
    pub fn set_cryptographer_can_encrypt(&mut self, can_encrypt: bool) {
        self.status.cryptographer_can_encrypt = can_encrypt;
        self.notify();
    }

    /// `SetCryptoHasPendingKeys`.
    pub fn set_crypto_has_pending_keys(&mut self, has_pending_keys: bool) {
        self.status.crypto_has_pending_keys = has_pending_keys;
        self.notify();
    }

    /// `SetPassphraseType`.
    pub fn set_passphrase_type(&mut self, passphrase_type: PassphraseType) {
        self.status.passphrase_type = passphrase_type;
        self.notify();
    }

    /// `SetHasKeystoreKey`.
    pub fn set_has_keystore_key(&mut self, has_keystore_key: bool) {
        self.status.has_keystore_key = has_keystore_key;
        self.notify();
    }

    /// `SetKeystoreMigrationTime`.
    pub fn set_keystore_migration_time(&mut self, migration_time: Time) {
        self.status.keystore_migration_time = migration_time;
        self.notify();
    }

    /// `SetTrustedVaultDebugInfo`.
    pub fn set_trusted_vault_debug_info(
        &mut self,
        trusted_vault_debug_info: &NigoriSpecifics_TrustedVaultDebugInfo,
    ) {
        self.status.trusted_vault_debug_info = trusted_vault_debug_info.clone();
        self.notify();
    }

    /// `SetCacheGuid`.
    pub fn set_cache_guid(&mut self, cache_guid: &str) {
        self.status.cache_guid = cache_guid.to_owned();
        self.notify();
    }

    /// `SetHasPendingInvalidations`.
    pub fn set_has_pending_invalidations(
        &mut self,
        data_type: DataType,
        has_pending_invalidations: bool,
    ) {
        if has_pending_invalidations {
            self.status.invalidated_data_types.put(data_type);
        } else {
            self.status.invalidated_data_types.remove(data_type);
        }
        self.notify();
    }
}

impl SyncEngineEventListener for SyncStatusTracker {
    type SyncCycleEvent = SyncCycleEvent;

    fn on_sync_cycle_event(&mut self, event: &SyncCycleEvent) {
        self.status = self.calc_syncing(event);
        self.notify();
    }

    fn on_actionable_protocol_error(&mut self, sync_protocol_error: &SyncProtocolError) {
        self.status = self.create_blank_status();
        self.status.sync_protocol_error = sync_protocol_error.clone();
        self.notify();
    }

    fn on_retry_time_changed(&mut self, retry_time: Time) {
        self.status.retry_time = retry_time;
        self.notify();
    }

    fn on_throttled_types_changed(&mut self, throttled_types: DataTypeSet) {
        self.status.throttled_types = throttled_types;
        self.notify();
    }

    fn on_backed_off_types_changed(&mut self, backed_off_types: DataTypeSet) {
        self.status.backed_off_types = backed_off_types;
        self.notify();
    }

    fn on_migration_requested(&mut self, _types: DataTypeSet) {}

    fn on_protocol_event(&mut self, _event: &dyn ProtocolEvent) {}
}
