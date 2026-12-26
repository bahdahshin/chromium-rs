// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/service/sync_user_settings.h`.
//!
//! The Linux and the ChromeOS methods are all in one trait. The C++ compiles
//! one set on each platform, and the `#if` blocks of the header are merged here.

use chromium_base::time::Time;
use components_sync_base_2::DataTypeSet;
use components_sync_s1::base::passphrase_enums::PassphraseType;
use components_sync_s1::base::user_selectable_type::{
    UserSelectableOsType, UserSelectableOsTypeSet, UserSelectableType, UserSelectableTypeSet,
};
use google_apis_gaia_s1::gaia_id::GaiaId;

/// `SyncUserSettings::UserSelectableTypePrefState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UserSelectableTypePrefState {
    /// The type is disabled by the user.
    Disabled,
    /// The type is enabled by the user, or no user choice affected it.
    EnabledOrDefault,
    /// The type state is not available: sync-the-feature is enabled, or the user
    /// is signed out.
    NotApplicable,
}

/// `SyncUserSettings`: the user-configurable parts of sync.
pub trait SyncUserSettings {
    /// Whether the initial sync feature setup is complete, that is, the user
    /// turned on sync-the-feature. On ChromeOS this is set automatically, so it
    /// means nothing there.
    fn is_initial_sync_feature_setup_complete(&self) -> bool;

    fn set_initial_sync_feature_setup_complete(&mut self);

    /// The selected types, for both sync-the-feature and sync-the-transport.
    fn get_selected_types(&self) -> UserSelectableTypeSet;

    fn is_type_managed_by_policy(&self, type_: UserSelectableType) -> bool;

    fn is_type_managed_by_custodian(&self, type_: UserSelectableType) -> bool;

    /// The pref state of the type for the account. It is `Disabled` if a user
    /// choice disabled the type. It is `EnabledOrDefault` if there is no value of
    /// the pref, or it was enabled. This checks the actual pref value.
    fn get_type_pref_state_for_account(
        &self,
        type_: UserSelectableType,
    ) -> UserSelectableTypePrefState;

    /// Whether "sync everything" is enabled. It has an effect only if
    /// sync-the-feature is enabled. Some types may still be disabled, for
    /// example by enterprise policy.
    fn is_sync_everything_enabled(&self) -> bool;

    /// If `sync_everything` is true, sets the selected types to all types, and
    /// `types` is ignored. Otherwise, sets the selected types to `types`.
    fn set_selected_types(&mut self, sync_everything: bool, types: UserSelectableTypeSet);

    /// Sets the selection of one type. For sync-the-feature, this is allowed only
    /// while `is_sync_everything_enabled` is false.
    fn set_selected_type(&mut self, type_: UserSelectableType, is_type_on: bool);

    /// Resets the selection of one type to its default. Must only be called for
    /// signed-in users who are not syncing.
    fn reset_selected_type(&mut self, type_: UserSelectableType);

    /// Clears the per-account prefs of all users, except the users in
    /// `available_gaia_ids`.
    fn keep_account_settings_prefs_only_for_users(&mut self, available_gaia_ids: &[GaiaId]);

    /// The selectable types that are registered. A type is registered if any of its
    /// data types is registered.
    fn get_registered_selectable_types(&self) -> UserSelectableTypeSet;

    /// On ChromeOS, whether sync-the-feature is disabled because the user cleared
    /// the data on the sync dashboard.
    fn is_sync_feature_disabled_via_dashboard(&self) -> bool;

    /// Makes [`SyncUserSettings::is_sync_feature_disabled_via_dashboard`] return
    /// false. The user confirmed that it is fine to resume sync.
    fn clear_sync_feature_disabled_via_dashboard(&mut self);

    /// On ChromeOS, whether all the OS types are synced. They are controlled by the
    /// toggles of the OS settings UI.
    fn is_sync_all_os_types_enabled(&self) -> bool;

    fn get_selected_os_types(&self) -> UserSelectableOsTypeSet;

    fn is_os_type_managed_by_policy(&self, type_: UserSelectableOsType) -> bool;

    fn set_selected_os_types(&mut self, sync_all_os_types: bool, types: UserSelectableOsTypeSet);

    fn get_registered_selectable_os_types(&self) -> UserSelectableOsTypeSet;

    /// Whether the user may set a custom passphrase to encrypt all the sync data.
    /// For example, child accounts may not.
    fn is_custom_passphrase_allowed(&self) -> bool;

    /// Whether the user may switch to a trusted vault passphrase (on-device
    /// encryption). It is false for ineligible accounts, when not using a
    /// keystore passphrase, and when local sync is enabled. If false, the UI for
    /// trusted vault enrollment should not be shown.
    fn is_trusted_vault_passphrase_allowed(&self) -> bool;

    /// Whether an explicit passphrase is in use: a custom passphrase, or a legacy
    /// frozen implicit passphrase.
    fn is_using_explicit_passphrase(&self) -> bool;

    /// The type of the passphrase in use. `None` if the state is not known yet,
    /// that is, before the engine has initialized successfully at least once. It is
    /// `None` for all signed-out users.
    fn get_passphrase_type(&self) -> Option<PassphraseType>;

    /// The passphrase prompt mute state, used on Android.
    fn is_passphrase_prompt_muted_for_current_product_version(&self) -> bool;

    fn mark_passphrase_prompt_muted_for_current_product_version(&mut self);

    /// Asynchronously determines whether the account capabilities, the sync
    /// passphrase state and the local trusted vault state allow a non-interactive
    /// opt-in to trusted vault encryption. This does not check whether the
    /// encrypted data types are selected. `callback` gets the result asynchronously,
    /// or `false` if sync transport is not active.
    fn is_trusted_vault_enrollment_possible(&mut self, callback: Box<dyn FnOnce(bool)>);

    /// Asynchronously enrolls the account in trusted vault encryption, and moves
    /// the sync encryption to the new key. `callback` gets `true` once both
    /// succeed. It gets `false` if sync transport is not active, the local
    /// prerequisites are not met, the enrollment fails, or the transition does not
    /// complete.
    fn enroll_in_trusted_vault(&mut self, callback: Box<dyn FnOnce(bool)>);

    /// Whether all the sync data is encrypted. The state below may only be queried
    /// or changed while the sync engine is initialized.
    fn is_encrypt_everything_enabled(&self) -> bool;

    /// The current set of encrypted data types.
    fn get_all_encrypted_data_types(&self) -> DataTypeSet;

    /// Whether a passphrase is required to encrypt or decrypt. Sync may still work
    /// if all the encrypted types are disabled.
    fn is_passphrase_required(&self) -> bool;

    /// Whether a passphrase is required to decrypt the data of any enabled type.
    fn is_passphrase_required_for_preferred_data_types(&self) -> bool;

    /// Whether trusted vault keys are required to encrypt or decrypt.
    fn is_trusted_vault_key_required(&self) -> bool;

    /// Whether keystore keys are required to encrypt or decrypt.
    fn is_keystore_key_required_for_testing(&self) -> bool;

    /// Whether trusted vault keys are required for the enabled data types.
    fn is_trusted_vault_key_required_for_preferred_data_types(&self) -> bool;

    /// Whether the recoverability of the trusted vault keys is degraded, and the
    /// user must act. This affects the enabled data types.
    fn is_trusted_vault_recoverability_degraded(&self) -> bool;

    /// The time the current explicit passphrase was set. A null time if no explicit
    /// passphrase is in use, or the time is not available.
    fn get_explicit_passphrase_time(&self) -> Time;

    /// Asynchronously sets the passphrase that is used for encryption.
    fn set_encryption_passphrase(&mut self, passphrase: &str);

    /// Asynchronously decrypts the pending keys with `passphrase`. Returns false
    /// immediately if the passphrase cannot decrypt the locally cached encrypted
    /// keys, and true otherwise. Must not be called when no passphrase is required.
    #[must_use]
    fn set_decryption_passphrase(&mut self, passphrase: &str) -> bool;
}
