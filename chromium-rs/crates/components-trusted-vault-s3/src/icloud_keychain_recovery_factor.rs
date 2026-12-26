// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/trusted_vault/icloud_keychain_recovery_factor.{h,cc}`.
//!
//! The C++ class uses the iCloud Keychain through `ICloudRecoveryKey`, which is
//! in `icloud_recovery_key_mac.h` and exists only on macOS. Here the keychain is
//! the trait [`ICloudRecoveryKeyStore`]. The security domain connection is the
//! trait [`TrustedVaultThrottlingConnection`], whose header no crate has.
//!
//! `LocalRecoveryFactor` is not implemented. Its `LocalRecoveryFactorType` has
//! no `kICloudKeychain` value on this platform, so the methods are inherent
//! methods of [`ICloudKeychainRecoveryFactor`], with the factor type passed in.
//!
//! The C++ runs callbacks through `BindPostTaskToCurrentDefault`. Those are
//! posted to [`current_default_task_queue`]. Requests and keychain operations
//! are cancelled or ignored when their ongoing entry is removed, as the
//! C++ `WeakPtr` does.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_proto::components::trusted_vault::proto::vault::SecurityDomainMember_MemberType;
use components_metrics_s4::local_recovery_factor::{
    AttemptRecoveryCallback, RecoveryStatus, RegisterCallback,
};
use components_metrics_s4::trusted_vault_histograms::TrustedVaultRecoveryFactorRegistrationStateForUma as RegistrationStateForUma;
use components_signin_s5::account_info::CoreAccountInfo;
use components_trusted_vault_s1::features::TRUSTED_VAULT_CLEAR_LOCAL_STATE_ON_RESET;
use components_trusted_vault_s1::standalone_trusted_vault_storage::{
    KeyStorage, RecoveryFactorRegistrationStorage,
};
use components_trusted_vault_s1::trusted_vault_key_and_version::get_trusted_vault_keys_with_versions;
use components_trusted_vault_s1::trusted_vault_server_constants::SecurityDomainId;
use components_trusted_vault_s2::securebox::{
    SecureBoxCrypto, SecureBoxKeyPair, SecureBoxPrivateKey,
};
use components_trusted_vault_s2::trusted_vault_connection::{
    AuthenticationFactorTypeAndRegistrationParams, AuthenticationFactorsRegistrationState,
    DownloadAuthenticationFactorsRegistrationStateResult, ICloudKeychain, MemberKeys,
    MemberKeysSource, Request, TrustedVaultConnection, TrustedVaultRegistrationStatus,
};
use components_trusted_vault_s2::trusted_vault_crypto::decrypt_trusted_vault_wrapped_key;

use crate::trusted_vault_histograms::{
    record_trusted_vault_download_keys_status, TrustedVaultDownloadKeysStatusForUma as UmaStatus,
};
use crate::trusted_vault_request::current_default_task_queue;

/// `kICloudKeychainRecoveryKeyAccessGroupSuffix`.
const ICLOUD_KEYCHAIN_RECOVERY_KEY_ACCESS_GROUP_SUFFIX: &str = ".com.google.common.folsom";

/// `GetLocalRecoveryFactorNameForUma(kICloudKeychain)`, used in histogram names.
const ICLOUD_KEYCHAIN_FACTOR_NAME_FOR_UMA: &str = "ICloudKeychain";

/// A callback that gets the result of `ICloudRecoveryKey::Create`.
pub type CreateCallback<C> = Box<dyn FnOnce(Option<Box<ICloudRecoveryKey<C>>>)>;

/// A callback that gets the result of `ICloudRecoveryKey::Retrieve`.
pub type RetrieveCallback<C> = Box<dyn FnOnce(Vec<Box<ICloudRecoveryKey<C>>>)>;

/// `ICloudRecoveryKey` (icloud_recovery_key_mac.h): a key pair stored in the
/// iCloud Keychain. Its ID is the export of its public key.
pub struct ICloudRecoveryKey<C: SecureBoxCrypto> {
    key: SecureBoxKeyPair<C>,
    id: Vec<u8>,
}

impl<C: SecureBoxCrypto> ICloudRecoveryKey<C> {
    /// The C++ private constructor.
    pub fn new(key: SecureBoxKeyPair<C>) -> Self {
        let id = key.public_key().export_to_bytes();
        Self { key, id }
    }

    /// `key()`.
    pub fn key(&self) -> &SecureBoxKeyPair<C> {
        &self.key
    }

    /// `id()`.
    pub fn id(&self) -> &[u8] {
        &self.id
    }
}

/// The keychain operations of `ICloudRecoveryKey::Create` and
/// `ICloudRecoveryKey::Retrieve`. Each calls its callback later, as the
/// keychain worker does.
pub trait ICloudRecoveryKeyStore<C: SecureBoxCrypto> {
    /// `ICloudRecoveryKey::Create`. The callback gets `None` if the key could
    /// not be created.
    fn create(
        &self,
        security_domain_id: SecurityDomainId,
        keychain_access_group: &str,
        callback: CreateCallback<C>,
    );

    /// `ICloudRecoveryKey::Retrieve`: all keys in the iCloud Keychain.
    fn retrieve(
        &self,
        security_domain_id: SecurityDomainId,
        keychain_access_group: &str,
        callback: RetrieveCallback<C>,
    );
}

/// The `TrustedVaultThrottlingConnection` of trusted_vault_throttling_connection.h
/// (a header that no crate has).
pub trait TrustedVaultThrottlingConnection<C: SecureBoxCrypto>: TrustedVaultConnection<C> {
    /// `AreRequestsThrottled`: true if the last failed request time means that
    /// requests should be throttled now.
    fn are_requests_throttled(
        &mut self,
        account_info: &Self::AccountInfo,
        domain: SecurityDomainId,
    ) -> bool;

    /// `RecordFailedRequestForThrottling`.
    fn record_failed_request_for_throttling(
        &mut self,
        account_info: &Self::AccountInfo,
        domain: SecurityDomainId,
    );
}

/// The collaborators of [`ICloudKeychainRecoveryFactor`]. The C++ constructor
/// CHECKs that the three pointers are not null; here they are not optional.
pub struct ICloudKeychainDependencies<C: SecureBoxCrypto + 'static, F: Copy + 'static> {
    /// The prefix of the keychain access group, from the app.
    pub icloud_keychain_access_group_prefix: String,
    /// `LocalRecoveryFactorType::kICloudKeychain` for the storage.
    pub factor_type: F,
    pub registration_storage:
        Rc<RefCell<dyn RecoveryFactorRegistrationStorage<LocalRecoveryFactorType = F>>>,
    pub key_storage: Rc<dyn KeyStorage>,
    pub key_store: Rc<dyn ICloudRecoveryKeyStore<C>>,
    /// The connection is borrowed while one of its methods runs, so it must
    /// call the callbacks of those methods later, not inside the call, as the
    /// C++ connection does. A callback that runs inside the call would find the
    /// connection borrowed and panic.
    pub connection:
        Rc<RefCell<dyn TrustedVaultThrottlingConnection<C, AccountInfo = CoreAccountInfo>>>,
    /// The C++ reads the global `FeatureList` at each call. Here the caller
    /// passes it.
    pub features: Rc<FeatureList>,
    pub primary_account: CoreAccountInfo,
}

/// `ICloudKeychainRecoveryFactor::OngoingRecovery`. Dropping it cancels its
/// request and invalidates its callbacks through `token`.
struct OngoingRecovery {
    callback: AttemptRecoveryCallback,
    request: Option<Box<dyn Request>>,
    token: Rc<()>,
}

/// `ICloudKeychainRecoveryFactor::OngoingRegistration`.
struct OngoingRegistration {
    callback: RegisterCallback,
    request: Option<Box<dyn Request>>,
    token: Rc<()>,
}

#[derive(Default)]
struct Ongoing {
    recoveries: BTreeMap<SecurityDomainId, OngoingRecovery>,
    registrations: BTreeMap<SecurityDomainId, OngoingRegistration>,
}

/// The state shared by the factor and the callbacks it gives away. The
/// callbacks hold a `Weak` to it, so they do nothing once the factor is gone.
struct Inner<C: SecureBoxCrypto + 'static, F: Copy + 'static> {
    this: Weak<Inner<C, F>>,
    icloud_keychain_access_group: String,
    factor_type: F,
    registration_storage:
        Rc<RefCell<dyn RecoveryFactorRegistrationStorage<LocalRecoveryFactorType = F>>>,
    key_storage: Rc<dyn KeyStorage>,
    key_store: Rc<dyn ICloudRecoveryKeyStore<C>>,
    connection: Rc<RefCell<dyn TrustedVaultThrottlingConnection<C, AccountInfo = CoreAccountInfo>>>,
    features: Rc<FeatureList>,
    primary_account: CoreAccountInfo,
    ongoing: RefCell<Ongoing>,
}

/// `ICloudKeychainRecoveryFactor`.
pub struct ICloudKeychainRecoveryFactor<C: SecureBoxCrypto + 'static, F: Copy + 'static> {
    inner: Rc<Inner<C, F>>,
}

/// `DecryptTrustedVaultWrappedKeys`: all keys, or `None` if one fails.
fn decrypt_trusted_vault_wrapped_keys<C: SecureBoxCrypto>(
    private_key: &SecureBoxPrivateKey<C>,
    member_keys: &[MemberKeys],
) -> Option<Vec<Vec<u8>>> {
    let mut decrypted_keys = Vec::with_capacity(member_keys.len());
    for member_key in member_keys {
        decrypted_keys.push(decrypt_trusted_vault_wrapped_key(
            private_key,
            &member_key.wrapped_key,
        )?);
    }
    Some(decrypted_keys)
}

/// The largest key version of `member_keys`, or 0 if there are none.
fn last_vault_key_version(member_keys: &[MemberKeys]) -> i32 {
    member_keys
        .iter()
        .map(|member_key| member_key.version)
        .max()
        .unwrap_or(0)
}

fn recovery_member_types() -> BTreeSet<SecurityDomainMember_MemberType> {
    BTreeSet::from([SecurityDomainMember_MemberType::MEMBER_TYPE_ICLOUD_KEYCHAIN])
}

impl<C: SecureBoxCrypto + 'static, F: Copy + 'static> Inner<C, F> {
    /// The callbacks' guard: the factor must be alive, and the ongoing entry
    /// that made the callback must still exist.
    fn live_inner(this: &Weak<Self>, token: &Weak<()>) -> Option<Rc<Self>> {
        let inner = this.upgrade()?;
        token.upgrade()?;
        Some(inner)
    }

    fn force_strong_read(&self) -> bool {
        self.features
            .is_enabled(&TRUSTED_VAULT_CLEAR_LOCAL_STATE_ON_RESET)
    }

    fn is_registered(&self, security_domain_id: SecurityDomainId) -> bool {
        self.registration_storage
            .borrow()
            .is_recovery_factor_registered(
                &self.primary_account.gaia,
                security_domain_id,
                self.factor_type,
            )
    }

    fn set_registered(&self, security_domain_id: SecurityDomainId, registered: bool) {
        self.registration_storage
            .borrow_mut()
            .set_recovery_factor_registered(
                &self.primary_account.gaia,
                security_domain_id,
                self.factor_type,
                registered,
            );
    }

    fn set_last_registration_returned_local_data_obsolete(
        &self,
        security_domain_id: SecurityDomainId,
        obsolete: bool,
    ) {
        self.registration_storage
            .borrow_mut()
            .set_last_registration_returned_local_data_obsolete(
                &self.primary_account.gaia,
                security_domain_id,
                obsolete,
            );
    }

    fn record_download_keys_status(&self, security_domain_id: SecurityDomainId, status: UmaStatus) {
        record_trusted_vault_download_keys_status(
            ICLOUD_KEYCHAIN_FACTOR_NAME_FOR_UMA,
            security_domain_id,
            status,
        );
    }

    /// `FulfillRecoveryWithFailure`: records the status and posts the callback.
    fn fulfill_recovery_with_failure(
        &self,
        security_domain_id: SecurityDomainId,
        status_for_uma: UmaStatus,
        callback: AttemptRecoveryCallback,
    ) {
        self.record_download_keys_status(security_domain_id, status_for_uma);
        current_default_task_queue().post(move || {
            callback(security_domain_id, RecoveryStatus::Failure, &[], 0);
        });
    }

    /// `FulfillOngoingRecoveryWithFailure`. The entry is removed, and its request
    /// cancelled, before the callback is posted.
    fn fulfill_ongoing_recovery_with_failure(
        &self,
        security_domain_id: SecurityDomainId,
        status_for_uma: UmaStatus,
    ) {
        let removed = self
            .ongoing
            .borrow_mut()
            .recoveries
            .remove(&security_domain_id);
        let Some(OngoingRecovery {
            callback,
            request,
            token: _,
        }) = removed
        else {
            return;
        };
        drop(request);
        self.fulfill_recovery_with_failure(security_domain_id, status_for_uma, callback);
    }

    /// `FulfillRegistrationWithFailure`: posts the callback.
    fn fulfill_registration_with_failure(
        &self,
        security_domain_id: SecurityDomainId,
        status: TrustedVaultRegistrationStatus,
        callback: RegisterCallback,
    ) {
        current_default_task_queue().post(move || {
            callback(security_domain_id, status, 0, true);
        });
    }

    /// `FulfillOngoingRegistrationWithFailure`.
    fn fulfill_ongoing_registration_with_failure(
        &self,
        security_domain_id: SecurityDomainId,
        status: TrustedVaultRegistrationStatus,
    ) {
        let removed = self
            .ongoing
            .borrow_mut()
            .registrations
            .remove(&security_domain_id);
        let Some(OngoingRegistration {
            callback,
            request,
            token: _,
        }) = removed
        else {
            return;
        };
        drop(request);
        self.fulfill_registration_with_failure(security_domain_id, status, callback);
    }

    /// Whether an ongoing recovery exists, and its token.
    fn recovery_token(&self, security_domain_id: SecurityDomainId) -> Option<Weak<()>> {
        self.ongoing
            .borrow()
            .recoveries
            .get(&security_domain_id)
            .map(|entry| Rc::downgrade(&entry.token))
    }

    /// Whether an ongoing registration exists, and its token.
    fn registration_token(&self, security_domain_id: SecurityDomainId) -> Option<Weak<()>> {
        self.ongoing
            .borrow()
            .registrations
            .get(&security_domain_id)
            .map(|entry| Rc::downgrade(&entry.token))
    }

    /// Stores the request of the ongoing recovery. A request for an entry that
    /// is gone is dropped, which cancels it.
    fn set_recovery_request(
        &self,
        security_domain_id: SecurityDomainId,
        request: Box<dyn Request>,
    ) {
        let (replaced, unused) = {
            let mut ongoing = self.ongoing.borrow_mut();
            let result = match ongoing.recoveries.get_mut(&security_domain_id) {
                Some(entry) => (entry.request.replace(request), None),
                None => (None, Some(request)),
            };
            result
        };
        drop(replaced);
        drop(unused);
    }

    /// Clears the request of the ongoing recovery, and returns whether the entry
    /// exists. The request is dropped after the borrow ends.
    fn reset_recovery_request(&self, security_domain_id: SecurityDomainId) -> bool {
        let (found, old) = {
            let mut ongoing = self.ongoing.borrow_mut();
            let result = match ongoing.recoveries.get_mut(&security_domain_id) {
                Some(entry) => (true, entry.request.take()),
                None => (false, None),
            };
            result
        };
        drop(old);
        found
    }

    fn set_registration_request(
        &self,
        security_domain_id: SecurityDomainId,
        request: Box<dyn Request>,
    ) {
        let (replaced, unused) = {
            let mut ongoing = self.ongoing.borrow_mut();
            let result = match ongoing.registrations.get_mut(&security_domain_id) {
                Some(entry) => (entry.request.replace(request), None),
                None => (None, Some(request)),
            };
            result
        };
        drop(replaced);
        drop(unused);
    }

    fn reset_registration_request(&self, security_domain_id: SecurityDomainId) -> bool {
        let (found, old) = {
            let mut ongoing = self.ongoing.borrow_mut();
            let result = match ongoing.registrations.get_mut(&security_domain_id) {
                Some(entry) => (true, entry.request.take()),
                None => (false, None),
            };
            result
        };
        drop(old);
        found
    }

    /// `AttemptRecovery`.
    fn attempt_recovery(&self, security_domain_id: SecurityDomainId, cb: AttemptRecoveryCallback) {
        if self
            .key_storage
            .has_non_constant_key(&self.primary_account.gaia, security_domain_id)
        {
            // iCloud Keychain is only used to recover keys if there were no
            // non-constant keys available previously.
            self.fulfill_recovery_with_failure(
                security_domain_id,
                UmaStatus::KeyProofVerificationNotSupported,
                cb,
            );
            return;
        }
        if self
            .ongoing
            .borrow()
            .recoveries
            .contains_key(&security_domain_id)
        {
            // Cancel the ongoing request before starting a new one.
            self.fulfill_ongoing_recovery_with_failure(security_domain_id, UmaStatus::Aborted);
        }
        let token = Rc::new(());
        let token_weak = Rc::downgrade(&token);
        let replaced = self.ongoing.borrow_mut().recoveries.insert(
            security_domain_id,
            OngoingRecovery {
                callback: cb,
                request: None,
                token,
            },
        );
        drop(replaced);
        let this = self.this.clone();
        self.key_store.retrieve(
            security_domain_id,
            &self.icloud_keychain_access_group,
            Box::new(move |local_icloud_keys| {
                let Some(inner) = Self::live_inner(&this, &token_weak) else {
                    return;
                };
                inner.on_icloud_keys_retrieved_for_recovery(security_domain_id, local_icloud_keys);
            }),
        );
    }

    /// `OnICloudKeysRetrievedForRecovery`.
    fn on_icloud_keys_retrieved_for_recovery(
        &self,
        security_domain_id: SecurityDomainId,
        local_icloud_keys: Vec<Box<ICloudRecoveryKey<C>>>,
    ) {
        if local_icloud_keys.is_empty() {
            self.set_registered(security_domain_id, false);
            self.fulfill_ongoing_recovery_with_failure(
                security_domain_id,
                UmaStatus::DeviceNotRegistered,
            );
            return;
        }
        let throttled = self
            .connection
            .borrow_mut()
            .are_requests_throttled(&self.primary_account, security_domain_id);
        if throttled {
            // Keys download attempt is not possible.
            self.fulfill_ongoing_recovery_with_failure(
                security_domain_id,
                UmaStatus::ThrottledClientSide,
            );
            return;
        }
        let Some(token) = self.recovery_token(security_domain_id) else {
            return;
        };
        let this = self.this.clone();
        let request = self
            .connection
            .borrow_mut()
            .download_authentication_factors_registration_state_filtered(
                &self.primary_account,
                security_domain_id,
                recovery_member_types(),
                self.force_strong_read(),
                Box::new(move |result| {
                    let Some(inner) = Self::live_inner(&this, &token) else {
                        return;
                    };
                    inner.on_recovery_factor_state_downloaded_for_recovery(
                        security_domain_id,
                        local_icloud_keys,
                        result,
                    );
                }),
                Box::new(|| {}),
            );
        self.set_recovery_request(security_domain_id, request);
    }

    /// `OnRecoveryFactorStateDownloadedForRecovery`.
    fn on_recovery_factor_state_downloaded_for_recovery(
        &self,
        security_domain_id: SecurityDomainId,
        local_icloud_keys: Vec<Box<ICloudRecoveryKey<C>>>,
        result: DownloadAuthenticationFactorsRegistrationStateResult<C>,
    ) {
        if !self.reset_recovery_request(security_domain_id) {
            return;
        }
        if matches!(result.state, AuthenticationFactorsRegistrationState::Error) {
            self.connection
                .borrow_mut()
                .record_failed_request_for_throttling(&self.primary_account, security_domain_id);
            self.fulfill_ongoing_recovery_with_failure(security_domain_id, UmaStatus::NetworkError);
            return;
        }
        let mut last_status = UmaStatus::DeviceNotRegistered;
        for recovery_icloud_key in &result.icloud_keys {
            if recovery_icloud_key.member_keys.is_empty() {
                last_status = UmaStatus::MembershipEmpty;
                continue;
            }
            let Some(public_key) = recovery_icloud_key.public_key.as_ref() else {
                last_status = UmaStatus::MembershipCorrupted;
                continue;
            };
            let public_key_bytes = public_key.export_to_bytes();
            let Some(local_icloud_key) = local_icloud_keys
                .iter()
                .find(|key| key.id() == public_key_bytes.as_slice())
            else {
                continue;
            };
            let Some(new_vault_keys) = decrypt_trusted_vault_wrapped_keys(
                local_icloud_key.key().private_key(),
                &recovery_icloud_key.member_keys,
            ) else {
                last_status = UmaStatus::MembershipCorrupted;
                continue;
            };
            // Success: all keys were successfully decrypted.
            self.record_download_keys_status(security_domain_id, UmaStatus::Success);
            let version = last_vault_key_version(&recovery_icloud_key.member_keys);
            self.set_registered(security_domain_id, true);
            let removed = self
                .ongoing
                .borrow_mut()
                .recoveries
                .remove(&security_domain_id);
            if let Some(OngoingRecovery {
                callback,
                request,
                token: _,
            }) = removed
            {
                drop(request);
                callback(
                    security_domain_id,
                    RecoveryStatus::Success,
                    &new_vault_keys,
                    version,
                );
            }
            return;
        }
        // None of the retrieved iCloud Keychain keys is in the security domain.
        // Fail with the last status, which is recorded once per attempt.
        self.set_registered(security_domain_id, false);
        self.fulfill_ongoing_recovery_with_failure(security_domain_id, last_status);
    }

    /// `MaybeRegister`.
    fn maybe_register(
        &self,
        security_domain_id: SecurityDomainId,
        cb: RegisterCallback,
    ) -> RegistrationStateForUma {
        if self.is_registered(security_domain_id) {
            self.fulfill_registration_with_failure(
                security_domain_id,
                TrustedVaultRegistrationStatus::RegistrationNotAttempted,
                cb,
            );
            return RegistrationStateForUma::AlreadyRegisteredV1;
        }
        let obsolete = self
            .registration_storage
            .borrow()
            .get_last_registration_returned_local_data_obsolete(
                &self.primary_account.gaia,
                security_domain_id,
            );
        if obsolete {
            // The client already knows that the existing vault keys (or their
            // absence) are not sufficient. Fresh keys should be obtained first.
            self.fulfill_registration_with_failure(
                security_domain_id,
                TrustedVaultRegistrationStatus::RegistrationNotAttempted,
                cb,
            );
            return RegistrationStateForUma::LocalKeysAreStale;
        }
        let throttled = self
            .connection
            .borrow_mut()
            .are_requests_throttled(&self.primary_account, security_domain_id);
        if throttled {
            self.fulfill_registration_with_failure(
                security_domain_id,
                TrustedVaultRegistrationStatus::RegistrationNotAttempted,
                cb,
            );
            return RegistrationStateForUma::ThrottledClientSide;
        }
        if !self
            .key_storage
            .has_non_constant_key(&self.primary_account.gaia, security_domain_id)
        {
            // Registration without non-constant keys isn't supported for iCloud
            // Keychain.
            self.fulfill_registration_with_failure(
                security_domain_id,
                TrustedVaultRegistrationStatus::RegistrationNotAttempted,
                cb,
            );
            return RegistrationStateForUma::RegistrationWithConstantKeyNotSupported;
        }
        // Cancel ongoing requests before starting a new one.
        self.cancel_ongoing_registrations(security_domain_id);
        let token = Rc::new(());
        let token_weak = Rc::downgrade(&token);
        let replaced = self.ongoing.borrow_mut().registrations.insert(
            security_domain_id,
            OngoingRegistration {
                callback: cb,
                request: None,
                token,
            },
        );
        drop(replaced);
        let this = self.this.clone();
        self.key_store.retrieve(
            security_domain_id,
            &self.icloud_keychain_access_group,
            Box::new(move |local_icloud_keys| {
                let Some(inner) = Self::live_inner(&this, &token_weak) else {
                    return;
                };
                inner.on_icloud_keys_retrieved_for_registration(
                    security_domain_id,
                    local_icloud_keys,
                );
            }),
        );
        // We don't know yet whether there is an existing key pair in iCloud
        // Keychain. If there is one that is not registered with the security
        // domain, a new key pair is created anyway, so this is the most
        // appropriate status.
        RegistrationStateForUma::AttemptingRegistrationWithNewKeyPair
    }

    /// `CancelOngoingRegistrations`.
    fn cancel_ongoing_registrations(&self, security_domain_id: SecurityDomainId) {
        let ongoing = self
            .ongoing
            .borrow()
            .registrations
            .contains_key(&security_domain_id);
        if ongoing {
            self.fulfill_ongoing_registration_with_failure(
                security_domain_id,
                TrustedVaultRegistrationStatus::RegistrationCancelled,
            );
        }
    }

    /// `OnICloudKeysRetrievedForRegistration`.
    fn on_icloud_keys_retrieved_for_registration(
        &self,
        security_domain_id: SecurityDomainId,
        local_icloud_keys: Vec<Box<ICloudRecoveryKey<C>>>,
    ) {
        let Some(token) = self.registration_token(security_domain_id) else {
            return;
        };
        if local_icloud_keys.is_empty() {
            // No local iCloud Keychain key. A new one is created and registered.
            let this = self.this.clone();
            self.key_store.create(
                security_domain_id,
                &self.icloud_keychain_access_group,
                Box::new(move |local_icloud_key| {
                    let Some(inner) = Self::live_inner(&this, &token) else {
                        return;
                    };
                    inner.on_icloud_key_created_for_registration(
                        security_domain_id,
                        local_icloud_key,
                    );
                }),
            );
            return;
        }
        let this = self.this.clone();
        let request = self
            .connection
            .borrow_mut()
            .download_authentication_factors_registration_state_filtered(
                &self.primary_account,
                security_domain_id,
                recovery_member_types(),
                self.force_strong_read(),
                Box::new(move |result| {
                    let Some(inner) = Self::live_inner(&this, &token) else {
                        return;
                    };
                    inner.on_recovery_factor_state_downloaded_for_registration(
                        security_domain_id,
                        local_icloud_keys,
                        result,
                    );
                }),
                Box::new(|| {}),
            );
        self.set_registration_request(security_domain_id, request);
    }

    /// `OnRecoveryFactorStateDownloadedForRegistration`.
    fn on_recovery_factor_state_downloaded_for_registration(
        &self,
        security_domain_id: SecurityDomainId,
        local_icloud_keys: Vec<Box<ICloudRecoveryKey<C>>>,
        result: DownloadAuthenticationFactorsRegistrationStateResult<C>,
    ) {
        if !self.reset_registration_request(security_domain_id) {
            return;
        }
        if matches!(result.state, AuthenticationFactorsRegistrationState::Error) {
            self.connection
                .borrow_mut()
                .record_failed_request_for_throttling(&self.primary_account, security_domain_id);
            self.fulfill_ongoing_registration_with_failure(
                security_domain_id,
                TrustedVaultRegistrationStatus::NetworkError,
            );
            return;
        }
        for recovery_icloud_key in &result.icloud_keys {
            if recovery_icloud_key.member_keys.is_empty() {
                continue;
            }
            let Some(public_key) = recovery_icloud_key.public_key.as_ref() else {
                continue;
            };
            let public_key_bytes = public_key.export_to_bytes();
            let is_local = local_icloud_keys
                .iter()
                .any(|key| key.id() == public_key_bytes.as_slice());
            if is_local {
                self.set_registered(security_domain_id, true);
                let version = last_vault_key_version(&recovery_icloud_key.member_keys);
                let removed = self
                    .ongoing
                    .borrow_mut()
                    .registrations
                    .remove(&security_domain_id);
                if let Some(OngoingRegistration {
                    callback,
                    request,
                    token: _,
                }) = removed
                {
                    drop(request);
                    current_default_task_queue().post(move || {
                        callback(
                            security_domain_id,
                            TrustedVaultRegistrationStatus::AlreadyRegistered,
                            version,
                            true,
                        );
                    });
                }
                return;
            }
        }
        // None of the retrieved iCloud Keychain keys is in the security domain.
        // A new one is created and registered.
        let Some(token) = self.registration_token(security_domain_id) else {
            return;
        };
        let this = self.this.clone();
        self.key_store.create(
            security_domain_id,
            &self.icloud_keychain_access_group,
            Box::new(move |local_icloud_key| {
                let Some(inner) = Self::live_inner(&this, &token) else {
                    return;
                };
                inner.on_icloud_key_created_for_registration(security_domain_id, local_icloud_key);
            }),
        );
    }

    /// `OnICloudKeyCreatedForRegistration`.
    fn on_icloud_key_created_for_registration(
        &self,
        security_domain_id: SecurityDomainId,
        local_icloud_key: Option<Box<ICloudRecoveryKey<C>>>,
    ) {
        let Some(token) = self.registration_token(security_domain_id) else {
            return;
        };
        let Some(local_icloud_key) = local_icloud_key else {
            self.fulfill_ongoing_registration_with_failure(
                security_domain_id,
                TrustedVaultRegistrationStatus::OtherError,
            );
            return;
        };
        let vault_keys = self
            .key_storage
            .get_vault_keys(&self.primary_account.gaia, security_domain_id);
        let last_key_version = self
            .key_storage
            .get_last_key_version(&self.primary_account.gaia, security_domain_id);
        let this = self.this.clone();
        let request = self.connection.borrow_mut().register_authentication_factor(
            &self.primary_account,
            security_domain_id,
            &MemberKeysSource::TrustedVaultKeys(get_trusted_vault_keys_with_versions(
                &vault_keys,
                last_key_version,
            )),
            local_icloud_key.key().public_key(),
            AuthenticationFactorTypeAndRegistrationParams::ICloudKeychain(ICloudKeychain),
            Box::new(move |status, key_version| {
                let Some(inner) = Self::live_inner(&this, &token) else {
                    return;
                };
                inner.on_registered(security_domain_id, status, key_version);
            }),
        );
        self.set_registration_request(security_domain_id, request);
    }

    /// `OnRegistered`. The callback runs here, as in the C++.
    fn on_registered(
        &self,
        security_domain_id: SecurityDomainId,
        status: TrustedVaultRegistrationStatus,
        key_version: i32,
    ) {
        let removed = self
            .ongoing
            .borrow_mut()
            .registrations
            .remove(&security_domain_id);
        let Some(OngoingRegistration {
            callback,
            request,
            token: _,
        }) = removed
        else {
            return;
        };
        drop(request);
        match status {
            // The C++ marks these with NOTREACHED(). They are not handled here.
            TrustedVaultRegistrationStatus::RegistrationNotAttempted
            | TrustedVaultRegistrationStatus::RegistrationCancelled => {}
            TrustedVaultRegistrationStatus::Success
            | TrustedVaultRegistrationStatus::AlreadyRegistered => {
                // AlreadyRegistered counts as success: it only means that the
                // client did not fully handle a successful device registration.
                self.set_registered(security_domain_id, true);
                self.set_last_registration_returned_local_data_obsolete(security_domain_id, false);
            }
            TrustedVaultRegistrationStatus::LocalDataObsolete
            | TrustedVaultRegistrationStatus::SecurityDomainCreationNotAllowed => {
                self.set_last_registration_returned_local_data_obsolete(security_domain_id, true);
            }
            TrustedVaultRegistrationStatus::TransientAccessTokenFetchError
            | TrustedVaultRegistrationStatus::PersistentAccessTokenFetchError
            | TrustedVaultRegistrationStatus::PrimaryAccountChangeAccessTokenFetchError
            | TrustedVaultRegistrationStatus::NetworkError
            | TrustedVaultRegistrationStatus::OtherError => {}
        }
        callback(security_domain_id, status, key_version, true);
    }
}

impl<C: SecureBoxCrypto + 'static, F: Copy + 'static> ICloudKeychainRecoveryFactor<C, F> {
    /// The C++ constructor.
    pub fn new(dependencies: ICloudKeychainDependencies<C, F>) -> Self {
        let ICloudKeychainDependencies {
            icloud_keychain_access_group_prefix,
            factor_type,
            registration_storage,
            key_storage,
            key_store,
            connection,
            features,
            primary_account,
        } = dependencies;
        let icloud_keychain_access_group = format!(
            "{icloud_keychain_access_group_prefix}{ICLOUD_KEYCHAIN_RECOVERY_KEY_ACCESS_GROUP_SUFFIX}"
        );
        let inner = Rc::new_cyclic(|this| Inner {
            this: this.clone(),
            icloud_keychain_access_group,
            factor_type,
            registration_storage,
            key_storage,
            key_store,
            connection,
            features,
            primary_account,
            ongoing: RefCell::new(Ongoing::default()),
        });
        Self { inner }
    }

    /// `GetRecoveryFactorType`: the factor type given at construction, which is
    /// `kICloudKeychain`.
    pub fn get_recovery_factor_type(&self) -> F {
        self.inner.factor_type
    }

    /// `AttemptRecovery`.
    pub fn attempt_recovery(
        &self,
        security_domain_id: SecurityDomainId,
        cb: AttemptRecoveryCallback,
    ) {
        self.inner.attempt_recovery(security_domain_id, cb);
    }

    /// `IsRegistered`.
    pub fn is_registered(&self, security_domain_id: SecurityDomainId) -> bool {
        self.inner.is_registered(security_domain_id)
    }

    /// `MarkAsNotRegistered`.
    pub fn mark_as_not_registered(&self, security_domain_id: SecurityDomainId) {
        self.inner.set_registered(security_domain_id, false);
    }

    /// `MaybeRegister`.
    pub fn maybe_register(
        &self,
        security_domain_id: SecurityDomainId,
        cb: RegisterCallback,
    ) -> RegistrationStateForUma {
        self.inner.maybe_register(security_domain_id, cb)
    }

    /// `CancelOngoingRegistrations`.
    pub fn cancel_ongoing_registrations(&self, security_domain_id: SecurityDomainId) {
        self.inner.cancel_ongoing_registrations(security_domain_id);
    }
}

impl<C: SecureBoxCrypto + 'static, F: Copy + 'static> Drop for ICloudKeychainRecoveryFactor<C, F> {
    /// `~ICloudKeychainRecoveryFactor`. Dropping the ongoing entries cancels
    /// their requests and invalidates their callbacks, without running them.
    fn drop(&mut self) {
        let ongoing = std::mem::take(&mut *self.inner.ongoing.borrow_mut());
        drop(ongoing);
    }
}
