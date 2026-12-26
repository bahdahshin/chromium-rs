// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/sync_status.h` and `.cc`.

use chromium_base::time::Time;
use chromium_proto::components::sync::protocol::nigori_specifics::NigoriSpecifics_TrustedVaultDebugInfo;
use components_sync_base_2::DataTypeSet;
use components_sync_s1::base::passphrase_enums::PassphraseType;

use super::sync_protocol_error::SyncProtocolError;

/// `SyncStatus`: detailed state about the internals of the sync manager.
#[derive(Clone, Debug)]
pub struct SyncStatus {
    /// True only if subscribed for notifications.
    pub notifications_enabled: bool,
    /// Notifications counters updated by the actions in synapi.
    pub notifications_received: i32,
    pub sync_protocol_error: SyncProtocolError,
    /// Number of items the server refused to commit due to conflict during the
    /// most recent sync cycle.
    pub server_conflicts: i32,
    /// Number of items successfully committed during the most recent sync
    /// cycle.
    pub committed_count: i32,
    /// Whether a sync cycle is going on right now.
    pub syncing: bool,
    /// Total updates received by the syncer since browser start.
    pub updates_received: i32,
    /// Of `updates_received`, how many were tombstones.
    pub tombstone_updates_received: i32,
    /// Total successful commits.
    pub num_commits_total: i32,
    /// Encryption related.
    pub encrypted_types: DataTypeSet,
    pub cryptographer_can_encrypt: bool,
    pub crypto_has_pending_keys: bool,
    pub has_keystore_key: bool,
    pub keystore_migration_time: Time,
    pub passphrase_type: PassphraseType,
    pub trusted_vault_debug_info: NigoriSpecifics_TrustedVaultDebugInfo,
    /// Per-datatype throttled status.
    pub throttled_types: DataTypeSet,
    /// Per-datatype backed off status.
    pub backed_off_types: DataTypeSet,
    pub cache_guid: String,
    /// Data types having pending invalidations.
    pub invalidated_data_types: DataTypeSet,
    /// Time of the next retry if the sync scheduler is throttled or in backoff.
    pub retry_time: Time,
}

impl Default for SyncStatus {
    fn default() -> Self {
        Self {
            notifications_enabled: false,
            notifications_received: 0,
            sync_protocol_error: SyncProtocolError::default(),
            server_conflicts: 0,
            committed_count: 0,
            syncing: false,
            updates_received: 0,
            tombstone_updates_received: 0,
            num_commits_total: 0,
            encrypted_types: DataTypeSet::default(),
            cryptographer_can_encrypt: false,
            crypto_has_pending_keys: false,
            has_keystore_key: false,
            keystore_migration_time: Time::default(),
            passphrase_type: PassphraseType::ImplicitPassphrase,
            trusted_vault_debug_info: NigoriSpecifics_TrustedVaultDebugInfo::default(),
            throttled_types: DataTypeSet::default(),
            backed_off_types: DataTypeSet::default(),
            cache_guid: String::new(),
            invalidated_data_types: DataTypeSet::default(),
            retry_time: Time::default(),
        }
    }
}
