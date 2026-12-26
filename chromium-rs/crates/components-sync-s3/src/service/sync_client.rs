// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/service/sync_client.h`.

use std::path::PathBuf;
use std::sync::Arc;

use components_prefs_s2::pref_service::PrefService;

use crate::base::extensions_activity::ExtensionsActivity;

use super::sync_engine_factory::SyncEngineFactory;
use super::trusted_vault_synthetic_field_trial::TrustedVaultAutoUpgradeSyntheticFieldTrialGroup;

/// `SyncClient`: what sync needs from the embedder.
///
/// The types of the services that the C++ interface returns are not in any crate
/// yet, so the caller names them as associated types.
pub trait SyncClient {
    /// `signin::IdentityManager`.
    type IdentityManager;
    /// `network_time::NetworkTimeTracker`.
    type NetworkTimeTracker;
    /// `SyncInvalidationsService`.
    type SyncInvalidationsService;
    /// `trusted_vault::TrustedVaultClient`.
    type TrustedVaultClient;
    /// `SyncEngineFactory`.
    type SyncEngineFactory: SyncEngineFactory;

    /// `GetPrefService`: the preference service of the current profile.
    fn get_pref_service(&self) -> &PrefService;

    /// `GetIdentityManager`.
    fn get_identity_manager(&mut self) -> &mut Self::IdentityManager;

    /// `GetNetworkTimeTracker`: the tracker of the synchronized network time.
    fn get_network_time_tracker(&mut self) -> &mut Self::NetworkTimeTracker;

    /// `GetLocalSyncBackendFolder`: the folder of the local sync database. It is
    /// used only when sync runs against a local backend.
    fn get_local_sync_backend_folder(&self) -> PathBuf;

    /// `GetSyncInvalidationsService`.
    fn get_sync_invalidations_service(&mut self) -> &mut Self::SyncInvalidationsService;

    /// `GetTrustedVaultClient`.
    fn get_trusted_vault_client(&mut self) -> &mut Self::TrustedVaultClient;

    /// `GetExtensionsActivity`.
    fn get_extensions_activity(&self) -> Arc<ExtensionsActivity>;

    /// `GetSyncEngineFactory`: the current engine factory.
    fn get_sync_engine_factory(&mut self) -> &mut Self::SyncEngineFactory;

    /// `IsCustomPassphraseAllowed`: whether a custom passphrase is allowed for
    /// the current user.
    fn is_custom_passphrase_allowed(&self) -> bool;

    /// `RegisterTrustedVaultAutoUpgradeSyntheticFieldTrial`: registers the
    /// synthetic field trial for the auto upgrade to trusted vault. `group` must
    /// be valid, and this is called at most once.
    fn register_trusted_vault_auto_upgrade_synthetic_field_trial(
        &mut self,
        group: &TrustedVaultAutoUpgradeSyntheticFieldTrialGroup,
    );

    /// `IsMetricsAndCrashReportingEnabled`.
    fn is_metrics_and_crash_reporting_enabled(&self) -> bool;
}
