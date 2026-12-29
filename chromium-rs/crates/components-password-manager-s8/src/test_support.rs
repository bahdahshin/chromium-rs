// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Fakes of the sync service and of the identity manager for the tests. They
//! stand in for `syncer::TestSyncService`, `TestSyncUserSettings` and
//! `SyncUsernameTestBase` of the C++ tests.

use crate::sync_service::{
    DisableReason, IdentityManager, SyncService, SyncUserSettingsView, TransportState,
    UserActionableError,
};
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s5::account_info::CoreAccountInfo;
use components_sync_base_2::{DataType, DataTypeSet};
use components_sync_s1::base::user_selectable_type::{UserSelectableType, UserSelectableTypeSet};
use google_apis_gaia_s1::core_account_id::CoreAccountId;

/// The user settings of [`FakeSyncService`].
#[derive(Clone, Debug, Default)]
pub struct FakeUserSettings {
    pub selected_types: UserSelectableTypeSet,
    pub explicit_passphrase: bool,
    pub passphrase_required: bool,
    pub trusted_vault_key_required: bool,
}

impl SyncUserSettingsView for FakeUserSettings {
    fn get_selected_types(&self) -> UserSelectableTypeSet {
        self.selected_types.clone()
    }

    fn is_passphrase_required(&self) -> bool {
        self.passphrase_required
    }

    fn is_trusted_vault_key_required(&self) -> bool {
        self.trusted_vault_key_required
    }

    fn is_using_explicit_passphrase(&self) -> bool {
        self.explicit_passphrase
    }
}

/// A sync service with the state that the tests set. Signing in makes the
/// transport active, and the passwords data type active when passwords are
/// selected.
#[derive(Clone, Debug)]
pub struct FakeSyncService {
    pub local_sync_enabled: bool,
    pub sync_feature_enabled: bool,
    pub transport_state: TransportState,
    pub disable_reasons: Vec<DisableReason>,
    pub settings: FakeUserSettings,
    pub active_data_types: DataTypeSet,
    pub account_info: CoreAccountInfo,
    pub engine_initialized: bool,
    pub user_actionable_error: UserActionableError,
}

impl Default for FakeSyncService {
    fn default() -> Self {
        let mut service = Self {
            local_sync_enabled: false,
            sync_feature_enabled: false,
            transport_state: TransportState::Disabled,
            disable_reasons: vec![DisableReason::NotSignedIn],
            settings: FakeUserSettings::default(),
            active_data_types: DataTypeSet::default(),
            account_info: CoreAccountInfo::default(),
            engine_initialized: false,
            user_actionable_error: UserActionableError::Other,
        };
        service.set_signed_out();
        service
    }
}

impl FakeSyncService {
    /// Signs out. The transport is disabled and nothing is selected.
    pub fn set_signed_out(&mut self) {
        self.sync_feature_enabled = false;
        self.transport_state = TransportState::Disabled;
        self.disable_reasons = vec![DisableReason::NotSignedIn];
        self.account_info = CoreAccountInfo::default();
        self.engine_initialized = false;
        self.active_data_types = DataTypeSet::default();
        self.settings.selected_types = UserSelectableType::ALL.into_iter().collect();
    }

    /// Signs in with `info`. The sync feature is on only for `ConsentLevel::Sync`.
    pub fn set_signed_in(&mut self, consent_level: ConsentLevel, info: CoreAccountInfo) {
        self.disable_reasons.clear();
        self.transport_state = TransportState::Active;
        self.account_info = info;
        self.engine_initialized = true;
        self.sync_feature_enabled = consent_level == ConsentLevel::Sync;
        self.refresh_active_types();
    }

    /// Makes the transport paused by a persistent auth error.
    pub fn set_persistent_auth_error(&mut self) {
        self.transport_state = TransportState::Paused;
        self.refresh_active_types();
    }

    /// Recomputes the active data types: passwords are active while the
    /// transport is active and passwords are selected, with or without sync.
    fn refresh_active_types(&mut self) {
        let passwords_on = self.transport_state == TransportState::Active
            && self
                .settings
                .selected_types
                .contains(&UserSelectableType::Passwords);
        self.active_data_types = if passwords_on {
            DataTypeSet::from_types(&[DataType::Passwords])
        } else {
            DataTypeSet::default()
        };
    }

    /// Selects or deselects `type_`, and recomputes the active types.
    pub fn set_selected_type(&mut self, type_: UserSelectableType, selected: bool) {
        if selected {
            self.settings.selected_types.insert(type_);
        } else {
            self.settings.selected_types.remove(&type_);
        }
        self.refresh_active_types();
    }

    /// Replaces the selected types, and recomputes the active types.
    pub fn set_selected_types(&mut self, types: &[UserSelectableType]) {
        self.settings.selected_types = types.iter().copied().collect();
        self.refresh_active_types();
    }
}

impl SyncService for FakeSyncService {
    type UserSettings = FakeUserSettings;

    fn is_local_sync_enabled(&self) -> bool {
        self.local_sync_enabled
    }

    fn is_sync_feature_enabled(&self) -> bool {
        self.sync_feature_enabled
    }

    fn get_transport_state(&self) -> TransportState {
        self.transport_state
    }

    fn has_disable_reason(&self, reason: DisableReason) -> bool {
        self.disable_reasons.contains(&reason)
    }

    fn get_disable_reasons(&self) -> Vec<DisableReason> {
        self.disable_reasons.clone()
    }

    fn get_user_settings(&self) -> &FakeUserSettings {
        &self.settings
    }

    fn get_active_data_types(&self) -> DataTypeSet {
        self.active_data_types
    }

    fn get_account_info(&self) -> CoreAccountInfo {
        self.account_info.clone()
    }

    fn is_engine_initialized(&self) -> bool {
        self.engine_initialized
    }

    fn get_user_actionable_error(&self) -> UserActionableError {
        self.user_actionable_error
    }
}

/// An identity manager with a primary account for each consent level.
#[derive(Clone, Debug, Default)]
pub struct FakeIdentityManager {
    pub signin_account: CoreAccountInfo,
    pub sync_account: CoreAccountInfo,
}

impl FakeIdentityManager {
    /// Signs in as `email` for `consent_level`. The sync account is the signin
    /// account too, as on a real profile.
    pub fn fake_signin_as(&mut self, email: &str, consent_level: ConsentLevel) {
        let info = CoreAccountInfo {
            account_id: CoreAccountId::from_email(email),
            email: email.to_string(),
            ..CoreAccountInfo::default()
        };
        match consent_level {
            ConsentLevel::Signin => self.signin_account = info,
            ConsentLevel::Sync => {
                self.sync_account = info.clone();
                self.signin_account = info;
            }
        }
    }
}

impl IdentityManager for FakeIdentityManager {
    fn get_primary_account_info(&self, consent_level: ConsentLevel) -> CoreAccountInfo {
        match consent_level {
            ConsentLevel::Signin => self.signin_account.clone(),
            ConsentLevel::Sync => self.sync_account.clone(),
        }
    }
}
