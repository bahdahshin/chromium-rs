// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `syncer::SyncService` and the identity manager, as traits.
//!
//! The `SyncService` class is in no crate of the tree, so this module names the
//! methods that the password manager calls. Each implementor provides them.

use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s5::account_info::CoreAccountInfo;
use components_sync_base_2::DataTypeSet;
use components_sync_s1::base::user_selectable_type::UserSelectableTypeSet;

/// `syncer::SyncService::TransportState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransportState {
    Disabled,
    Paused,
    StartDeferred,
    Initializing,
    PendingDesiredConfiguration,
    Configuring,
    Active,
}

/// `syncer::SyncService::DisableReason`. Only the reason that the password
/// manager checks is named here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisableReason {
    NotSignedIn,
    Other,
}

/// The methods of `syncer::SyncUserSettings` that the password manager calls.
pub trait SyncUserSettingsView {
    /// `SyncUserSettings::GetSelectedTypes`.
    fn get_selected_types(&self) -> UserSelectableTypeSet;
    /// `SyncUserSettings::IsPassphraseRequired`.
    fn is_passphrase_required(&self) -> bool;
    /// `SyncUserSettings::IsTrustedVaultKeyRequired`.
    fn is_trusted_vault_key_required(&self) -> bool;
    /// `SyncUserSettings::IsUsingExplicitPassphrase`.
    fn is_using_explicit_passphrase(&self) -> bool;
}

/// `syncer::SyncService::UserActionableError`. Only the values that the
/// password manager checks are named here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UserActionableError {
    NeedsTrustedVaultKeyForPasswords,
    NeedsTrustedVaultKeyForEverything,
    Other,
}

/// The methods of `syncer::SyncService` that the password manager calls.
pub trait SyncService {
    /// The type that `GetUserSettings()` returns.
    type UserSettings: SyncUserSettingsView + ?Sized;

    /// `SyncService::IsLocalSyncEnabled`.
    fn is_local_sync_enabled(&self) -> bool;
    /// `SyncService::IsSyncFeatureEnabled`.
    fn is_sync_feature_enabled(&self) -> bool;
    /// `SyncService::GetTransportState`.
    fn get_transport_state(&self) -> TransportState;
    /// `SyncService::HasDisableReason`.
    fn has_disable_reason(&self, reason: DisableReason) -> bool;
    /// `SyncService::GetDisableReasons`, as the list of set reasons.
    fn get_disable_reasons(&self) -> Vec<DisableReason>;
    /// `SyncService::GetUserSettings`.
    fn get_user_settings(&self) -> &Self::UserSettings;
    /// `SyncService::GetActiveDataTypes`.
    fn get_active_data_types(&self) -> DataTypeSet;
    /// `SyncService::GetAccountInfo`.
    fn get_account_info(&self) -> CoreAccountInfo;
    /// `SyncService::IsEngineInitialized`.
    fn is_engine_initialized(&self) -> bool;
    /// `SyncService::GetUserActionableError`.
    fn get_user_actionable_error(&self) -> UserActionableError;
}

/// The method of `signin::IdentityManager` that the password sync code calls.
pub trait IdentityManager {
    /// `IdentityManager::GetPrimaryAccountInfo`.
    fn get_primary_account_info(&self, consent_level: ConsentLevel) -> CoreAccountInfo;
}
