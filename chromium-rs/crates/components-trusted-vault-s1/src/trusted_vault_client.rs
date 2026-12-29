// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/trusted_vault/trusted_vault_client.h`: the interface
//! of the trusted vault client.
//!
//! `CoreAccountInfo` is not in a crate yet, so the trait takes it as the
//! associated type `AccountInfo`. Callbacks are boxed `FnOnce` values, and
//! observers are `Rc`s, as in `chromium_base::observers::ObserverList`.

use std::rc::Rc;

use google_apis_gaia_s1::gaia_id::GaiaId;

use crate::trusted_vault_key_and_version::TrustedVaultKeyAndVersion;

/// `TrustedVaultUserActionTriggerForUMA`. The values are recorded in UMA, so
/// they must not be renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum TrustedVaultUserActionTriggerForUma {
    Settings = 0,
    ProfileMenu = 1,
    Notification = 2,
    NewTabPageInfobar = 3,
    PasswordManagerErrorMessage = 4,
    AccountMenu = 5,
    PasswordManagerSettings = 6,
    PasswordManagerKeyboardAccessory = 7,
    PasskeyUnlockProfileMenu = 8,
    PasskeyBootstrappingFlow = 9,
    PasswordSavePrompt = 10,
    GpmSettingsPasskeyPromoCard = 11,
    PasskeyUnlockAppMenu = 12,
    PasswordAutofillDropdown = 13,
}

/// `TrustedVaultUserActionTriggerForUMA::kMaxValue`.
pub const TRUSTED_VAULT_USER_ACTION_TRIGGER_FOR_UMA_MAX_VALUE: TrustedVaultUserActionTriggerForUma =
    TrustedVaultUserActionTriggerForUma::PasswordAutofillDropdown;

/// Callback with the keys of a security domain.
pub type FetchKeysCallback = Box<dyn FnOnce(&[TrustedVaultKeyAndVersion])>;

/// Callback with a result.
pub type BoolCallback = Box<dyn FnOnce(bool)>;

/// Callback with a result and the staleness of the local keys.
pub type IsEnrolledCallback = Box<dyn FnOnce(bool, Staleness)>;

/// Callback with a public key and a version.
pub type EnrollCallback = Box<dyn FnOnce(&[u8], i32)>;

/// `TrustedVaultClient::Staleness`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Staleness {
    Fresh,
    Stale,
    Unknown,
}

/// `TrustedVaultClient::Observer`.
pub trait TrustedVaultClientObserver {
    fn on_trusted_vault_keys_changed(&self, trigger: Option<TrustedVaultUserActionTriggerForUma>);

    fn on_trusted_vault_recoverability_changed(&self);
}

/// `TrustedVaultClient`: the interface that the browser uses for trusted vault
/// keys and enrollment.
pub trait TrustedVaultClient {
    /// `CoreAccountInfo`.
    type AccountInfo;

    fn add_observer(&mut self, observer: &Rc<dyn TrustedVaultClientObserver>);

    fn remove_observer(&mut self, observer: &Rc<dyn TrustedVaultClientObserver>);

    fn fetch_keys(&mut self, account_info: &Self::AccountInfo, cb: FetchKeysCallback);

    fn mark_local_keys_as_stale(&mut self, account_info: &Self::AccountInfo, cb: BoolCallback);

    fn store_keys(
        &mut self,
        gaia_id: &GaiaId,
        keys: &[Vec<u8>],
        last_key_version: i32,
        trigger: Option<TrustedVaultUserActionTriggerForUma>,
    );

    fn get_is_recoverability_degraded(
        &mut self,
        account_info: &Self::AccountInfo,
        cb: BoolCallback,
    );

    fn add_trusted_recovery_method(
        &mut self,
        gaia_id: &GaiaId,
        public_key: &[u8],
        method_type_hint: i32,
        cb: BoolCallback,
    );

    fn is_enrolled(&mut self, account_info: &Self::AccountInfo, cb: IsEnrolledCallback);

    fn can_enroll(&mut self, account_info: &Self::AccountInfo, cb: BoolCallback);

    fn enroll(&mut self, account_info: &Self::AccountInfo, cb: EnrollCallback);

    fn clear_local_data_for_account(&mut self, account_info: &Self::AccountInfo);
}
