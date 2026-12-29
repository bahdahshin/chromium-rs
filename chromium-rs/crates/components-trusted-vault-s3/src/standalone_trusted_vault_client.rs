// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/trusted_vault/standalone_trusted_vault_client.{h,cc}`.
//!
//! `StandaloneTrustedVaultClient` is the per-security-domain client. It hands
//! every call to the shared frontend, and it forwards the frontend's change
//! notifications to its observers.
//!
//! `StandaloneTrustedVaultFrontend` is in `standalone_trusted_vault_frontend.h`,
//! which no crate has, and its `.cc` is in no slice. Only the methods that the
//! client calls are taken, as the trait [`StandaloneTrustedVaultFrontend`].

use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;
use components_signin_s5::account_info::CoreAccountInfo;
use components_trusted_vault_s1::trusted_vault_client::{
    BoolCallback, EnrollCallback, FetchKeysCallback, IsEnrolledCallback, TrustedVaultClient,
    TrustedVaultClientObserver, TrustedVaultUserActionTriggerForUma,
};
use components_trusted_vault_s1::trusted_vault_key_and_version::TrustedVaultKeyAndVersion;
use components_trusted_vault_s1::trusted_vault_server_constants::SecurityDomainId;
use google_apis_gaia_s1::gaia_id::GaiaId;

/// `GetLastAddedRecoveryMethodPublicKeyForTesting`'s callback.
pub type PublicKeyCallback = Box<dyn FnOnce(&[u8])>;

/// The part of `StandaloneTrustedVaultClient` that the frontend calls to route
/// notifications: `NotifyTrustedVaultKeysChanged` and
/// `NotifyRecoverabilityDegradedChanged`.
pub trait ClientNotifications {
    /// `NotifyTrustedVaultKeysChanged`.
    fn notify_trusted_vault_keys_changed(
        &self,
        trigger: Option<TrustedVaultUserActionTriggerForUma>,
    );

    /// `NotifyRecoverabilityDegradedChanged`.
    fn notify_recoverability_degraded_changed(&self);
}

/// `StandaloneTrustedVaultFrontend`, as far as the client needs it. The
/// frontend is shared by the clients of all security domains.
pub trait StandaloneTrustedVaultFrontend {
    /// `RegisterClient`: the frontend routes the notifications of
    /// `security_domain` to `client`.
    fn register_client(
        &self,
        security_domain: SecurityDomainId,
        client: Weak<dyn ClientNotifications>,
    );

    /// `UnregisterClient`. `client` is compared by identity.
    fn unregister_client(
        &self,
        security_domain: SecurityDomainId,
        client: &Weak<dyn ClientNotifications>,
    );

    /// `FetchKeys`.
    fn fetch_keys(
        &self,
        account_info: &CoreAccountInfo,
        security_domain: SecurityDomainId,
        cb: FetchKeysCallback,
    );

    /// `StoreKeys`.
    fn store_keys(
        &self,
        gaia_id: &GaiaId,
        security_domain: SecurityDomainId,
        keys: &[Vec<u8>],
        last_key_version: i32,
        trigger: Option<TrustedVaultUserActionTriggerForUma>,
    );

    /// `MarkLocalKeysAsStale`.
    fn mark_local_keys_as_stale(
        &self,
        account_info: &CoreAccountInfo,
        security_domain: SecurityDomainId,
        cb: BoolCallback,
    );

    /// `GetIsRecoverabilityDegraded`.
    fn get_is_recoverability_degraded(
        &self,
        account_info: &CoreAccountInfo,
        security_domain: SecurityDomainId,
        cb: BoolCallback,
    );

    /// `AddTrustedRecoveryMethod`.
    fn add_trusted_recovery_method(
        &self,
        gaia_id: &GaiaId,
        security_domain: SecurityDomainId,
        public_key: &[u8],
        method_type_hint: i32,
        cb: BoolCallback,
    );

    /// `IsEnrolled`.
    fn is_enrolled(
        &self,
        account_info: &CoreAccountInfo,
        security_domain: SecurityDomainId,
        cb: IsEnrolledCallback,
    );

    /// `CanEnroll`.
    fn can_enroll(
        &self,
        account_info: &CoreAccountInfo,
        security_domain: SecurityDomainId,
        cb: BoolCallback,
    );

    /// `Enroll`.
    fn enroll(
        &self,
        account_info: &CoreAccountInfo,
        security_domain: SecurityDomainId,
        cb: EnrollCallback,
    );

    /// `ClearLocalDataForAccount`.
    fn clear_local_data_for_account(
        &self,
        account_info: &CoreAccountInfo,
        security_domain: SecurityDomainId,
    );

    /// `WaitForIdleForTesting`.
    fn wait_for_idle_for_testing(&self, cb: Box<dyn FnOnce()>);

    /// `GetLastAddedRecoveryMethodPublicKeyForTesting`.
    fn get_last_added_recovery_method_public_key_for_testing(&self, callback: PublicKeyCallback);
}

/// The observers, shared with the notification target that the frontend holds.
struct Notifier {
    observer_list: Rc<ObserverList<dyn TrustedVaultClientObserver>>,
}

impl ClientNotifications for Notifier {
    fn notify_trusted_vault_keys_changed(
        &self,
        trigger: Option<TrustedVaultUserActionTriggerForUma>,
    ) {
        self.observer_list
            .notify(|observer| observer.on_trusted_vault_keys_changed(trigger));
    }

    fn notify_recoverability_degraded_changed(&self) {
        self.observer_list
            .notify(|observer| observer.on_trusted_vault_recoverability_changed());
    }
}

/// `StandaloneTrustedVaultClient`. It is registered with the frontend while it
/// exists, and unregistered when it is dropped.
pub struct StandaloneTrustedVaultClient {
    security_domain: SecurityDomainId,
    frontend: Rc<dyn StandaloneTrustedVaultFrontend>,
    observer_list: Rc<ObserverList<dyn TrustedVaultClientObserver>>,
    // Held here so that the frontend's Weak stays valid.
    notifier: Rc<Notifier>,
}

impl StandaloneTrustedVaultClient {
    /// `StandaloneTrustedVaultClient(SecurityDomainId, frontend)`: registers
    /// the client with `frontend`.
    pub fn new(
        security_domain: SecurityDomainId,
        frontend: Rc<dyn StandaloneTrustedVaultFrontend>,
    ) -> Self {
        let observer_list = Rc::new(ObserverList::default());
        let notifier = Rc::new(Notifier {
            observer_list: observer_list.clone(),
        });
        let notifications = Rc::downgrade(&notifier) as Weak<dyn ClientNotifications>;
        frontend.register_client(security_domain, notifications);
        Self {
            security_domain,
            frontend,
            observer_list,
            notifier,
        }
    }

    /// `NotifyTrustedVaultKeysChanged`, which the frontend calls through
    /// [`ClientNotifications`].
    pub fn notify_trusted_vault_keys_changed(
        &self,
        trigger: Option<TrustedVaultUserActionTriggerForUma>,
    ) {
        self.notifier.notify_trusted_vault_keys_changed(trigger);
    }

    /// `NotifyRecoverabilityDegradedChanged`.
    pub fn notify_recoverability_degraded_changed(&self) {
        self.notifier.notify_recoverability_degraded_changed();
    }

    /// `WaitForIdleForTesting`: runs `cb` when the backend becomes idle.
    pub fn wait_for_idle_for_testing(&self, cb: Box<dyn FnOnce()>) {
        self.frontend.wait_for_idle_for_testing(cb);
    }

    /// `GetLastAddedRecoveryMethodPublicKeyForTesting`.
    pub fn get_last_added_recovery_method_public_key_for_testing(
        &self,
        callback: PublicKeyCallback,
    ) {
        self.frontend
            .get_last_added_recovery_method_public_key_for_testing(callback);
    }
}

impl Drop for StandaloneTrustedVaultClient {
    /// `~StandaloneTrustedVaultClient`.
    fn drop(&mut self) {
        let notifications = Rc::downgrade(&self.notifier) as Weak<dyn ClientNotifications>;
        self.frontend
            .unregister_client(self.security_domain, &notifications);
    }
}

/// `VerifyKeysSortedAndRun`: checks that the keys are sorted by version, then
/// runs `cb`. A failed `CHECK` is a panic.
///
/// # Panics
///
/// Panics if `keys` is not sorted by version, as the C++ `CHECK` does.
fn verify_keys_sorted_and_run(cb: FetchKeysCallback, keys: &[TrustedVaultKeyAndVersion]) {
    assert!(
        keys.is_sorted_by_key(|key| key.version),
        "keys must be sorted by version"
    );
    cb(keys);
}

impl TrustedVaultClient for StandaloneTrustedVaultClient {
    type AccountInfo = CoreAccountInfo;

    fn add_observer(&mut self, observer: &Rc<dyn TrustedVaultClientObserver>) {
        self.observer_list.add(observer);
    }

    fn remove_observer(&mut self, observer: &Rc<dyn TrustedVaultClientObserver>) {
        self.observer_list.remove(observer);
    }

    fn fetch_keys(&mut self, account_info: &CoreAccountInfo, cb: FetchKeysCallback) {
        self.frontend.fetch_keys(
            account_info,
            self.security_domain,
            Box::new(move |keys: &[TrustedVaultKeyAndVersion]| {
                verify_keys_sorted_and_run(cb, keys)
            }),
        );
    }

    fn store_keys(
        &mut self,
        gaia_id: &GaiaId,
        keys: &[Vec<u8>],
        last_key_version: i32,
        trigger: Option<TrustedVaultUserActionTriggerForUma>,
    ) {
        self.frontend.store_keys(
            gaia_id,
            self.security_domain,
            keys,
            last_key_version,
            trigger,
        );
    }

    fn mark_local_keys_as_stale(&mut self, account_info: &CoreAccountInfo, cb: BoolCallback) {
        self.frontend
            .mark_local_keys_as_stale(account_info, self.security_domain, cb);
    }

    fn get_is_recoverability_degraded(&mut self, account_info: &CoreAccountInfo, cb: BoolCallback) {
        self.frontend
            .get_is_recoverability_degraded(account_info, self.security_domain, cb);
    }

    fn add_trusted_recovery_method(
        &mut self,
        gaia_id: &GaiaId,
        public_key: &[u8],
        method_type_hint: i32,
        cb: BoolCallback,
    ) {
        self.frontend.add_trusted_recovery_method(
            gaia_id,
            self.security_domain,
            public_key,
            method_type_hint,
            cb,
        );
    }

    fn is_enrolled(&mut self, account_info: &CoreAccountInfo, cb: IsEnrolledCallback) {
        // The C++ `CHECK(cb)` cannot fail: a `Box` is never null.
        self.frontend
            .is_enrolled(account_info, self.security_domain, cb);
    }

    fn can_enroll(&mut self, account_info: &CoreAccountInfo, cb: BoolCallback) {
        self.frontend
            .can_enroll(account_info, self.security_domain, cb);
    }

    fn enroll(&mut self, account_info: &CoreAccountInfo, cb: EnrollCallback) {
        self.frontend.enroll(account_info, self.security_domain, cb);
    }

    fn clear_local_data_for_account(&mut self, account_info: &CoreAccountInfo) {
        self.frontend
            .clear_local_data_for_account(account_info, self.security_domain);
    }
}
