// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/trusted_vault/chrome_sync_enrollment_handler.{h,cc}`.
//!
//! `ChromeSyncEnrollmentHandler` enrolls the primary account into the
//! `kChromeSync` security domain, when the local storage allows it.
//!
//! The C++ callbacks use `base::Unretained(this)`, and the object owns the
//! requests that call them. Here the state is shared: the handler holds an
//! `Rc`, and the callbacks hold a `Weak`. Dropping the handler drops the
//! ongoing requests, so no callback runs afterwards, as in C++.
//!
//! The C++ `crypto::RandBytesAsVector` reads the operating system's random
//! source, which no crate of this port has. The random source is therefore a
//! parameter of the constructor, of type [`SecureRandom`].

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskId;
use components_safe_browsing_s7::trusted_vault_histograms::{
    TrustedVaultCanEnrollOutcomeForUma, TrustedVaultEnrollOutcomeForUma,
};
use components_signin_s5::account_info::CoreAccountInfo;
use components_trusted_vault_s1::standalone_trusted_vault_storage::KeyStorage;
use components_trusted_vault_s1::trusted_vault_key_and_version::{
    get_trusted_vault_keys_with_versions, TrustedVaultKeyAndVersion,
};
use components_trusted_vault_s1::trusted_vault_server_constants::SecurityDomainId;
use components_trusted_vault_s2::enrollment_handler::{
    CanEnrollCallback, EnrollCallback, EnrollmentHandler,
};
use components_trusted_vault_s2::securebox::{SecureBoxCrypto, SecureBoxPublicKey};
use components_trusted_vault_s2::trusted_vault_connection::{
    AuthenticationFactorTypeAndRegistrationParams, GaiaPassword, MemberKeysSource,
    Request as ConnectionRequest, TrustedVaultConnection,
    TrustedVaultDownloadPasswordPublicKeyStatus, TrustedVaultKeyRotationStatus,
    TrustedVaultRegistrationStatus,
};
use components_trusted_vault_s3::trusted_vault_request::current_default_task_queue;
use crypto_s1::random::rand_bytes_as_vector;
use third_party_api::crypto::SecureRandom;

/// `kSharedKeyLength`.
const SHARED_KEY_LENGTH: usize = 32;

/// `ChromeSyncEnrollmentHandler::LocalIneligibility`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LocalIneligibility {
    AlreadyEnrolled,
    NoLocalKeys,
}

/// `OngoingCanEnroll`: the state of an in-flight `CanEnroll()` request, which
/// coalesces concurrent calls. Dropping it cancels the request without
/// running `callbacks`.
struct OngoingCanEnroll {
    request: Option<Box<dyn ConnectionRequest>>,
    callbacks: Vec<CanEnrollCallback<TrustedVaultCanEnrollOutcomeForUma>>,
}

/// `OngoingEnroll`: the state of an in-flight `Enroll()` operation. Dropping
/// it cancels the request without running `callback`.
struct OngoingEnroll {
    callback: EnrollCallback<TrustedVaultEnrollOutcomeForUma>,
    request: Option<Box<dyn ConnectionRequest>>,
    has_retried_key_rotation: bool,
}

/// The state shared with the callbacks of the requests.
struct Inner<C: SecureBoxCrypto + 'static> {
    primary_account: CoreAccountInfo,
    storage: Rc<dyn KeyStorage>,
    connection: Rc<RefCell<dyn TrustedVaultConnection<C, AccountInfo = CoreAccountInfo>>>,
    rng: Rc<dyn SecureRandom>,
    ongoing_can_enroll: RefCell<Option<OngoingCanEnroll>>,
    ongoing_enroll: RefCell<Option<OngoingEnroll>>,
}

/// `ChromeSyncEnrollmentHandler`.
///
/// `storage` and `connection` must outlive the handler, as in C++ (they are
/// shared here, so they are kept alive by the handler).
pub struct ChromeSyncEnrollmentHandler<C: SecureBoxCrypto + 'static> {
    inner: Rc<Inner<C>>,
}

impl<C: SecureBoxCrypto + 'static> ChromeSyncEnrollmentHandler<C> {
    /// `ChromeSyncEnrollmentHandler::ChromeSyncEnrollmentHandler`.
    pub fn new(
        primary_account: CoreAccountInfo,
        storage: Rc<dyn KeyStorage>,
        connection: Rc<RefCell<dyn TrustedVaultConnection<C, AccountInfo = CoreAccountInfo>>>,
        rng: Rc<dyn SecureRandom>,
    ) -> Self {
        Self {
            inner: Rc::new(Inner {
                primary_account,
                storage,
                connection,
                rng,
                ongoing_can_enroll: RefCell::new(None),
                ongoing_enroll: RefCell::new(None),
            }),
        }
    }
}

/// `GetCanEnrollOutcomeForUMAFromLocalIneligibility`.
fn can_enroll_outcome_for_local_ineligibility(
    local_ineligibility: LocalIneligibility,
) -> TrustedVaultCanEnrollOutcomeForUma {
    match local_ineligibility {
        LocalIneligibility::AlreadyEnrolled => TrustedVaultCanEnrollOutcomeForUma::AlreadyEnrolled,
        LocalIneligibility::NoLocalKeys => TrustedVaultCanEnrollOutcomeForUma::NoLocalKeys,
    }
}

/// `GetEnrollOutcomeForUMAFromLocalIneligibility`.
fn enroll_outcome_for_local_ineligibility(
    local_ineligibility: LocalIneligibility,
) -> TrustedVaultEnrollOutcomeForUma {
    match local_ineligibility {
        LocalIneligibility::AlreadyEnrolled => TrustedVaultEnrollOutcomeForUma::AlreadyEnrolled,
        LocalIneligibility::NoLocalKeys => TrustedVaultEnrollOutcomeForUma::NoLocalKeys,
    }
}

/// `FulfillCanEnrollWithFailure`: posts the callback to the current task queue.
fn fulfill_can_enroll_with_failure(
    callback: CanEnrollCallback<TrustedVaultCanEnrollOutcomeForUma>,
    outcome: TrustedVaultCanEnrollOutcomeForUma,
) -> TaskId {
    current_default_task_queue().post(move || callback(false, outcome))
}

/// `FulfillEnrollWithFailure`: posts the callback with an empty key and
/// version -1 to the current task queue.
fn fulfill_enroll_with_failure(
    callback: EnrollCallback<TrustedVaultEnrollOutcomeForUma>,
    outcome: TrustedVaultEnrollOutcomeForUma,
) -> TaskId {
    current_default_task_queue().post(move || callback(&[], -1, outcome))
}

/// `GetLocalIneligibility`: why the local storage does not allow enrollment,
/// or `None` if the local prerequisites are met.
///
/// ChromeSync enrollment is only possible if the security domain is in the
/// pre-enrollment state according to local storage: keys are not empty, and
/// there is no non-constant key. This does not check whether the local device
/// itself is registered.
fn get_local_ineligibility<C: SecureBoxCrypto + 'static>(
    inner: &Inner<C>,
) -> Option<LocalIneligibility> {
    let gaia = &inner.primary_account.gaia;
    if inner
        .storage
        .has_non_constant_key(gaia, SecurityDomainId::ChromeSync)
    {
        return Some(LocalIneligibility::AlreadyEnrolled);
    }
    if inner
        .storage
        .get_vault_keys(gaia, SecurityDomainId::ChromeSync)
        .is_empty()
    {
        return Some(LocalIneligibility::NoLocalKeys);
    }
    None
}

/// `CanEnroll`.
fn can_enroll<C: SecureBoxCrypto + 'static>(
    inner: &Rc<Inner<C>>,
    callback: CanEnrollCallback<TrustedVaultCanEnrollOutcomeForUma>,
) {
    if let Some(local_ineligibility) = get_local_ineligibility(inner) {
        fulfill_can_enroll_with_failure(
            callback,
            can_enroll_outcome_for_local_ineligibility(local_ineligibility),
        );
        return;
    }
    {
        let mut slot = inner.ongoing_can_enroll.borrow_mut();
        if let Some(ongoing) = slot.as_mut() {
            ongoing.callbacks.push(callback);
            return;
        }
        *slot = Some(OngoingCanEnroll {
            request: None,
            callbacks: vec![callback],
        });
    }

    let weak = Rc::downgrade(inner);
    let request = inner
        .connection
        .borrow_mut()
        .download_gaia_password_public_key(
            &inner.primary_account,
            Box::new(move |status, public_key: &[u8]| {
                if let Some(inner) = weak.upgrade() {
                    on_gaia_password_public_key_downloaded_for_can_enroll(
                        &inner, status, public_key,
                    );
                }
            }),
        );
    if let Some(ongoing) = inner.ongoing_can_enroll.borrow_mut().as_mut() {
        ongoing.request = Some(request);
    }
}

/// `ChromeSyncEnrollmentHandler::OnGaiaPasswordPublicKeyDownloadedForCanEnroll`.
fn on_gaia_password_public_key_downloaded_for_can_enroll<C: SecureBoxCrypto + 'static>(
    inner: &Rc<Inner<C>>,
    status: TrustedVaultDownloadPasswordPublicKeyStatus,
    public_key: &[u8],
) {
    reset_ongoing_can_enroll_request(inner);

    if let Some(local_ineligibility) = get_local_ineligibility(inner) {
        fulfill_ongoing_can_enroll_with_failure(
            inner,
            can_enroll_outcome_for_local_ineligibility(local_ineligibility),
        );
        return;
    }
    match status {
        TrustedVaultDownloadPasswordPublicKeyStatus::Success => {}
        TrustedVaultDownloadPasswordPublicKeyStatus::NoPublicKey => {
            fulfill_ongoing_can_enroll_with_failure(
                inner,
                TrustedVaultCanEnrollOutcomeForUma::NoEligibleGaiaPassword,
            );
            return;
        }
        TrustedVaultDownloadPasswordPublicKeyStatus::TransientAccessTokenFetchError
        | TrustedVaultDownloadPasswordPublicKeyStatus::PersistentAccessTokenFetchError
        | TrustedVaultDownloadPasswordPublicKeyStatus::PrimaryAccountChangeAccessTokenFetchError
        | TrustedVaultDownloadPasswordPublicKeyStatus::NetworkError
        | TrustedVaultDownloadPasswordPublicKeyStatus::OtherError => {
            fulfill_ongoing_can_enroll_with_failure(
                inner,
                TrustedVaultCanEnrollOutcomeForUma::GaiaPasswordFetchFailed,
            );
            return;
        }
    }
    if SecureBoxPublicKey::<C>::create_by_import(public_key).is_none() {
        fulfill_ongoing_can_enroll_with_failure(
            inner,
            TrustedVaultCanEnrollOutcomeForUma::GaiaPasswordFetchFailed,
        );
        return;
    }

    let ongoing = take_ongoing_can_enroll(inner);
    for callback in ongoing.callbacks {
        callback(true, TrustedVaultCanEnrollOutcomeForUma::Eligible);
    }
}

/// `CHECK(ongoing_can_enroll_.has_value())`, then `reset()` of the request.
fn reset_ongoing_can_enroll_request<C: SecureBoxCrypto + 'static>(inner: &Inner<C>) {
    let request = {
        let mut slot = inner.ongoing_can_enroll.borrow_mut();
        match slot.as_mut() {
            Some(ongoing) => ongoing.request.take(),
            None => panic!("CHECK(ongoing_can_enroll_.has_value())"),
        }
    };
    drop(request);
}

/// Takes the whole `OngoingCanEnroll` out, with `CHECK(has_value())`.
fn take_ongoing_can_enroll<C: SecureBoxCrypto + 'static>(inner: &Inner<C>) -> OngoingCanEnroll {
    let ongoing = inner.ongoing_can_enroll.borrow_mut().take();
    match ongoing {
        Some(ongoing) => ongoing,
        None => panic!("CHECK(ongoing_can_enroll_.has_value())"),
    }
}

/// `FulfillOngoingCanEnrollWithFailure`.
fn fulfill_ongoing_can_enroll_with_failure<C: SecureBoxCrypto + 'static>(
    inner: &Inner<C>,
    outcome: TrustedVaultCanEnrollOutcomeForUma,
) {
    let ongoing = take_ongoing_can_enroll(inner);
    for callback in ongoing.callbacks {
        fulfill_can_enroll_with_failure(callback, outcome);
    }
}

/// `Enroll`.
fn enroll<C: SecureBoxCrypto + 'static>(
    inner: &Rc<Inner<C>>,
    callback: EnrollCallback<TrustedVaultEnrollOutcomeForUma>,
) {
    if let Some(local_ineligibility) = get_local_ineligibility(inner) {
        fulfill_enroll_with_failure(
            callback,
            enroll_outcome_for_local_ineligibility(local_ineligibility),
        );
        return;
    }
    {
        let mut slot = inner.ongoing_enroll.borrow_mut();
        if slot.is_some() {
            drop(slot);
            fulfill_enroll_with_failure(
                callback,
                TrustedVaultEnrollOutcomeForUma::AlreadyInProgress,
            );
            return;
        }
        *slot = Some(OngoingEnroll {
            callback,
            request: None,
            has_retried_key_rotation: false,
        });
    }

    let weak = Rc::downgrade(inner);
    let request = inner
        .connection
        .borrow_mut()
        .download_gaia_password_public_key(
            &inner.primary_account,
            Box::new(move |status, public_key: &[u8]| {
                if let Some(inner) = weak.upgrade() {
                    on_gaia_password_public_key_downloaded_for_enroll(&inner, status, public_key);
                }
            }),
        );
    if let Some(ongoing) = inner.ongoing_enroll.borrow_mut().as_mut() {
        ongoing.request = Some(request);
    }
}

/// `CHECK(ongoing_enroll_.has_value())`, then `reset()` of the request.
fn reset_ongoing_enroll_request<C: SecureBoxCrypto + 'static>(inner: &Inner<C>) {
    let request = {
        let mut slot = inner.ongoing_enroll.borrow_mut();
        match slot.as_mut() {
            Some(ongoing) => ongoing.request.take(),
            None => panic!("CHECK(ongoing_enroll_.has_value())"),
        }
    };
    drop(request);
}

/// Takes the whole `OngoingEnroll` out, with `CHECK(has_value())`.
fn take_ongoing_enroll<C: SecureBoxCrypto + 'static>(inner: &Inner<C>) -> OngoingEnroll {
    let ongoing = inner.ongoing_enroll.borrow_mut().take();
    match ongoing {
        Some(ongoing) => ongoing,
        None => panic!("CHECK(ongoing_enroll_.has_value())"),
    }
}

/// `FulfillOngoingEnrollWithFailure`.
fn fulfill_ongoing_enroll_with_failure<C: SecureBoxCrypto + 'static>(
    inner: &Inner<C>,
    outcome: TrustedVaultEnrollOutcomeForUma,
) {
    let OngoingEnroll { callback, .. } = take_ongoing_enroll(inner);
    fulfill_enroll_with_failure(callback, outcome);
}

/// `OnGaiaPasswordPublicKeyDownloadedForEnroll`.
fn on_gaia_password_public_key_downloaded_for_enroll<C: SecureBoxCrypto + 'static>(
    inner: &Rc<Inner<C>>,
    status: TrustedVaultDownloadPasswordPublicKeyStatus,
    public_key: &[u8],
) {
    reset_ongoing_enroll_request(inner);

    if let Some(local_ineligibility) = get_local_ineligibility(inner) {
        fulfill_ongoing_enroll_with_failure(
            inner,
            enroll_outcome_for_local_ineligibility(local_ineligibility),
        );
        return;
    }
    match status {
        TrustedVaultDownloadPasswordPublicKeyStatus::Success => {}
        TrustedVaultDownloadPasswordPublicKeyStatus::NoPublicKey => {
            fulfill_ongoing_enroll_with_failure(
                inner,
                TrustedVaultEnrollOutcomeForUma::NoEligibleGaiaPassword,
            );
            return;
        }
        TrustedVaultDownloadPasswordPublicKeyStatus::TransientAccessTokenFetchError
        | TrustedVaultDownloadPasswordPublicKeyStatus::PersistentAccessTokenFetchError
        | TrustedVaultDownloadPasswordPublicKeyStatus::PrimaryAccountChangeAccessTokenFetchError
        | TrustedVaultDownloadPasswordPublicKeyStatus::NetworkError
        | TrustedVaultDownloadPasswordPublicKeyStatus::OtherError => {
            fulfill_ongoing_enroll_with_failure(
                inner,
                TrustedVaultEnrollOutcomeForUma::GaiaPasswordFetchFailed,
            );
            return;
        }
    }
    let Some(imported_public_key) = SecureBoxPublicKey::<C>::create_by_import(public_key) else {
        fulfill_ongoing_enroll_with_failure(
            inner,
            TrustedVaultEnrollOutcomeForUma::GaiaPasswordFetchFailed,
        );
        return;
    };

    let vault_keys = inner
        .storage
        .get_vault_keys(&inner.primary_account.gaia, SecurityDomainId::ChromeSync);
    assert!(!vault_keys.is_empty(), "CHECK(!vault_keys.empty())");
    let last_key_version = inner
        .storage
        .get_last_key_version(&inner.primary_account.gaia, SecurityDomainId::ChromeSync);

    let weak = Rc::downgrade(inner);
    let request = inner
        .connection
        .borrow_mut()
        .register_authentication_factor(
            &inner.primary_account,
            SecurityDomainId::ChromeSync,
            &MemberKeysSource::TrustedVaultKeys(get_trusted_vault_keys_with_versions(
                &vault_keys,
                last_key_version,
            )),
            &imported_public_key,
            AuthenticationFactorTypeAndRegistrationParams::GaiaPassword(GaiaPassword),
            Box::new(move |status, unused_epoch| {
                if let Some(inner) = weak.upgrade() {
                    on_gaia_password_registered_for_enroll(&inner, status, unused_epoch);
                }
            }),
        );
    if let Some(ongoing) = inner.ongoing_enroll.borrow_mut().as_mut() {
        ongoing.request = Some(request);
    }
}

/// `OnGaiaPasswordRegisteredForEnroll`.
fn on_gaia_password_registered_for_enroll<C: SecureBoxCrypto + 'static>(
    inner: &Rc<Inner<C>>,
    status: TrustedVaultRegistrationStatus,
    _unused_epoch: i32,
) {
    reset_ongoing_enroll_request(inner);

    match status {
        // These states are never reported by
        // `TrustedVaultConnection::RegisterAuthenticationFactor`.
        TrustedVaultRegistrationStatus::RegistrationNotAttempted
        | TrustedVaultRegistrationStatus::RegistrationCancelled => {
            panic!("NOTREACHED()");
        }
        TrustedVaultRegistrationStatus::Success
        | TrustedVaultRegistrationStatus::AlreadyRegistered => {}
        TrustedVaultRegistrationStatus::LocalDataObsolete => {
            fulfill_ongoing_enroll_with_failure(
                inner,
                TrustedVaultEnrollOutcomeForUma::LocalDataObsolete,
            );
            return;
        }
        TrustedVaultRegistrationStatus::TransientAccessTokenFetchError
        | TrustedVaultRegistrationStatus::PersistentAccessTokenFetchError
        | TrustedVaultRegistrationStatus::PrimaryAccountChangeAccessTokenFetchError
        | TrustedVaultRegistrationStatus::NetworkError
        | TrustedVaultRegistrationStatus::SecurityDomainCreationNotAllowed
        | TrustedVaultRegistrationStatus::OtherError => {
            fulfill_ongoing_enroll_with_failure(
                inner,
                TrustedVaultEnrollOutcomeForUma::GaiaPasswordRegistrationFailed,
            );
            return;
        }
    }
    if let Some(local_ineligibility) = get_local_ineligibility(inner) {
        fulfill_ongoing_enroll_with_failure(
            inner,
            enroll_outcome_for_local_ineligibility(local_ineligibility),
        );
        return;
    }
    let new_shared_key = rand_bytes_as_vector(&*inner.rng, SHARED_KEY_LENGTH);
    rotate_shared_key_for_enroll(inner, &new_shared_key);
}

/// `RotateSharedKeyForEnroll`.
fn rotate_shared_key_for_enroll<C: SecureBoxCrypto + 'static>(
    inner: &Rc<Inner<C>>,
    new_shared_key: &[u8],
) {
    let vault_keys = inner
        .storage
        .get_vault_keys(&inner.primary_account.gaia, SecurityDomainId::ChromeSync);
    let Some(last_key) = vault_keys.last() else {
        panic!("CHECK(!vault_keys.empty())");
    };
    let last_key_version = inner
        .storage
        .get_last_key_version(&inner.primary_account.gaia, SecurityDomainId::ChromeSync);

    let weak = Rc::downgrade(inner);
    let owned_new_shared_key = new_shared_key.to_vec();
    let request = inner.connection.borrow_mut().rotate_shared_key(
        &inner.primary_account,
        SecurityDomainId::ChromeSync,
        &TrustedVaultKeyAndVersion::new(last_key.clone(), last_key_version),
        new_shared_key,
        Box::new(move |status, new_key_version| {
            if let Some(inner) = weak.upgrade() {
                on_key_rotated_for_enroll(&inner, owned_new_shared_key, status, new_key_version);
            }
        }),
    );
    if let Some(ongoing) = inner.ongoing_enroll.borrow_mut().as_mut() {
        ongoing.request = Some(request);
    }
}

/// `OnKeyRotatedForEnroll`.
fn on_key_rotated_for_enroll<C: SecureBoxCrypto + 'static>(
    inner: &Rc<Inner<C>>,
    new_shared_key: Vec<u8>,
    status: TrustedVaultKeyRotationStatus,
    new_key_version: i32,
) {
    reset_ongoing_enroll_request(inner);

    if let Some(local_ineligibility) = get_local_ineligibility(inner) {
        fulfill_ongoing_enroll_with_failure(
            inner,
            enroll_outcome_for_local_ineligibility(local_ineligibility),
        );
        return;
    }

    // Adding a new recovery factor right before key rotation can trigger
    // asynchronous member cleanup on the backend, which may race with listing
    // security domain members in RotateSharedKey and cause a membership
    // mismatch (HTTP 400). Retry the rotation once if this happens.
    let retry = {
        let mut slot = inner.ongoing_enroll.borrow_mut();
        match slot.as_mut() {
            Some(ongoing)
                if status == TrustedVaultKeyRotationStatus::MembershipMismatch
                    && !ongoing.has_retried_key_rotation =>
            {
                ongoing.has_retried_key_rotation = true;
                true
            }
            _ => false,
        }
    };
    if retry {
        rotate_shared_key_for_enroll(inner, &new_shared_key);
        return;
    }

    match status {
        TrustedVaultKeyRotationStatus::Success => {
            let OngoingEnroll {
                callback,
                has_retried_key_rotation,
                ..
            } = take_ongoing_enroll(inner);
            let outcome = if has_retried_key_rotation {
                TrustedVaultEnrollOutcomeForUma::SuccessAfterRetry
            } else {
                TrustedVaultEnrollOutcomeForUma::Success
            };
            callback(&new_shared_key, new_key_version, outcome);
        }
        TrustedVaultKeyRotationStatus::LocalDataObsolete => {
            fulfill_ongoing_enroll_with_failure(
                inner,
                TrustedVaultEnrollOutcomeForUma::LocalDataObsolete,
            );
        }
        TrustedVaultKeyRotationStatus::MembershipMismatch
        | TrustedVaultKeyRotationStatus::EmptySecurityDomain
        | TrustedVaultKeyRotationStatus::TransientAccessTokenFetchError
        | TrustedVaultKeyRotationStatus::PersistentAccessTokenFetchError
        | TrustedVaultKeyRotationStatus::PrimaryAccountChangeAccessTokenFetchError
        | TrustedVaultKeyRotationStatus::NetworkError
        | TrustedVaultKeyRotationStatus::KeyProofsVerificationFailed
        | TrustedVaultKeyRotationStatus::OtherError => {
            fulfill_ongoing_enroll_with_failure(
                inner,
                TrustedVaultEnrollOutcomeForUma::KeyRotationFailed,
            );
        }
    }
}

impl<C: SecureBoxCrypto + 'static> EnrollmentHandler for ChromeSyncEnrollmentHandler<C> {
    type CanEnrollOutcome = TrustedVaultCanEnrollOutcomeForUma;
    type EnrollOutcome = TrustedVaultEnrollOutcomeForUma;

    fn can_enroll(&mut self, callback: CanEnrollCallback<Self::CanEnrollOutcome>) {
        can_enroll(&self.inner, callback);
    }

    fn enroll(&mut self, callback: EnrollCallback<Self::EnrollOutcome>) {
        enroll(&self.inner, callback);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::{BTreeSet, HashMap, VecDeque};
    use std::rc::Rc;

    use chromium_base::task::TaskQueue;
    use chromium_proto::components::trusted_vault::proto::vault::SecurityDomainMember_MemberType;
    use components_trusted_vault_s1::standalone_trusted_vault_server_constants::get_constant_trusted_vault_key;
    use components_trusted_vault_s2::securebox::{
        AeadAlgorithm, SecureBoxCrypto, SecureBoxPublicKey,
    };
    use components_trusted_vault_s2::trusted_vault_connection::{
        AuthenticationFactorTypeAndRegistrationParams,
        DownloadAuthenticationFactorsRegistrationStateCallback,
        DownloadGaiaPasswordPublicKeyCallback, DownloadNewKeysCallback,
        DownloadProductKeysCallback, DownloadSecurityDomainStateCallback,
        RegisterAuthenticationFactorCallback, Request as ConnectionRequest,
        RotateSharedKeyCallback, TrustedVaultConnection, UploadProductKeyCallback,
    };
    use components_trusted_vault_s3::trusted_vault_request::current_default_task_queue;
    use google_apis_gaia_s1::gaia_id::GaiaId;
    use third_party_api::crypto::SecureRandom;

    use super::*;

    /// `SecureBoxCrypto` for these tests. A public key is its 32-byte
    /// coordinate, and its X9.62 point is `0x04, x, x`. Only the import and the
    /// export of public keys are used by the enrollment handler, so the other
    /// functions are not called.
    struct FakeCrypto;

    impl SecureBoxCrypto for FakeCrypto {
        type PrivateKey = [u8; 32];
        type PublicKey = [u8; 32];

        fn generate_ec_p256() -> Self::PrivateKey {
            unreachable!("not used by the enrollment tests")
        }
        fn private_key_from_ec_p256_scalar(_scalar: &[u8]) -> Option<Self::PrivateKey> {
            unreachable!("not used by the enrollment tests")
        }
        fn private_key_is_ec_p256(_key: &Self::PrivateKey) -> bool {
            unreachable!("not used by the enrollment tests")
        }
        fn private_key_to_ec_p256_scalar(_key: &Self::PrivateKey) -> [u8; 32] {
            unreachable!("not used by the enrollment tests")
        }
        fn public_key_from_private_key(_key: &Self::PrivateKey) -> Self::PublicKey {
            unreachable!("not used by the enrollment tests")
        }
        fn public_key_from_ec_p256_point(point: &[u8]) -> Option<Self::PublicKey> {
            if point.len() != 65 || point.first() != Some(&0x04) {
                return None;
            }
            let (x, y) = (&point[1..33], &point[33..65]);
            if x != y || x.iter().all(|&byte| byte == 0) {
                return None;
            }
            x.try_into().ok()
        }
        fn public_key_is_ec_p256(_key: &Self::PublicKey) -> bool {
            true
        }
        fn public_key_to_uncompressed_x962_point(key: &Self::PublicKey) -> Vec<u8> {
            let mut point = vec![0x04];
            point.extend_from_slice(key);
            point.extend_from_slice(key);
            point
        }
        fn ecdh_p256(_public_key: &Self::PublicKey, _private_key: &Self::PrivateKey) -> [u8; 32] {
            unreachable!("not used by the enrollment tests")
        }
        fn hkdf_sha256_aes128_key(_key_material: &[u8], _salt: &[u8], _info: &[u8]) -> [u8; 16] {
            unreachable!("not used by the enrollment tests")
        }
        fn random_bytes(_length: usize) -> Vec<u8> {
            unreachable!("not used by the enrollment tests")
        }
        fn aead_seal(
            _algorithm: AeadAlgorithm,
            _key: &[u8],
            _plaintext: &[u8],
            _nonce: &[u8],
            _additional_data: &[u8],
        ) -> Vec<u8> {
            unreachable!("not used by the enrollment tests")
        }
        fn aead_open(
            _algorithm: AeadAlgorithm,
            _key: &[u8],
            _ciphertext: &[u8],
            _nonce: &[u8],
            _additional_data: &[u8],
        ) -> Option<Vec<u8>> {
            unreachable!("not used by the enrollment tests")
        }
        fn hmac_sha256(_key: &[u8], _data: &[u8]) -> [u8; 32] {
            unreachable!("not used by the enrollment tests")
        }
        fn hmac_sha256_verify(_key: &[u8], _data: &[u8], _mac: &[u8; 32]) -> bool {
            unreachable!("not used by the enrollment tests")
        }
    }

    /// `SecureRandom` with fixed bytes.
    struct FakeRandom;

    impl SecureRandom for FakeRandom {
        fn fill(&self, out: &mut [u8]) {
            for (index, byte) in out.iter_mut().enumerate() {
                *byte = index as u8;
            }
        }
    }

    /// `LocalDomainsStorage`, in memory. The tests use one account, so the keys
    /// are kept per security domain.
    #[derive(Clone, Default)]
    struct StoredKeys {
        keys: Vec<Vec<u8>>,
        last_key_version: i32,
        keys_marked_as_stale: bool,
    }

    #[derive(Default)]
    struct FakeKeyStorage {
        domains: RefCell<HashMap<SecurityDomainId, StoredKeys>>,
    }

    impl FakeKeyStorage {
        fn stored(&self, domain: SecurityDomainId) -> StoredKeys {
            self.domains
                .borrow()
                .get(&domain)
                .cloned()
                .unwrap_or_default()
        }

        fn store_vault_keys(
            &self,
            domain: SecurityDomainId,
            keys: &[Vec<u8>],
            last_key_version: i32,
        ) {
            let mut domains = self.domains.borrow_mut();
            let entry = domains.entry(domain).or_default();
            entry.keys = keys.to_vec();
            entry.last_key_version = last_key_version;
        }
    }

    impl KeyStorage for FakeKeyStorage {
        fn get_vault_keys(&self, _gaia_id: &GaiaId, domain: SecurityDomainId) -> Vec<Vec<u8>> {
            self.stored(domain).keys
        }

        fn get_last_key_version(&self, _gaia_id: &GaiaId, domain: SecurityDomainId) -> i32 {
            self.stored(domain).last_key_version
        }

        fn set_vault_keys(
            &mut self,
            _gaia_id: &GaiaId,
            domain: SecurityDomainId,
            keys: &[Vec<u8>],
            last_key_version: i32,
        ) {
            self.store_vault_keys(domain, keys, last_key_version);
        }

        fn get_keys_marked_as_stale_by_consumer(
            &self,
            _gaia_id: &GaiaId,
            domain: SecurityDomainId,
        ) -> bool {
            self.stored(domain).keys_marked_as_stale
        }

        fn set_keys_marked_as_stale_by_consumer(
            &mut self,
            _gaia_id: &GaiaId,
            domain: SecurityDomainId,
            keys_marked_as_stale: bool,
        ) {
            self.domains
                .borrow_mut()
                .entry(domain)
                .or_default()
                .keys_marked_as_stale = keys_marked_as_stale;
        }

        fn has_non_constant_key(&self, _gaia_id: &GaiaId, domain: SecurityDomainId) -> bool {
            let constant_key = get_constant_trusted_vault_key();
            self.stored(domain)
                .keys
                .iter()
                .any(|key| *key != constant_key)
        }
    }

    #[derive(Default)]
    struct FakeConnectionState {
        download_callbacks: VecDeque<DownloadGaiaPasswordPublicKeyCallback>,
        register_callbacks: VecDeque<RegisterAuthenticationFactorCallback>,
        rotate_callbacks: VecDeque<RotateSharedKeyCallback>,
        download_calls: usize,
        /// The keys of each `RegisterAuthenticationFactor` call.
        registered_keys: Vec<Vec<TrustedVaultKeyAndVersion>>,
        /// The exported public key of each `RegisterAuthenticationFactor` call.
        registered_public_keys: Vec<Vec<u8>>,
        /// The last key and the new key of each `RotateSharedKey` call.
        rotate_calls: Vec<(TrustedVaultKeyAndVersion, Vec<u8>)>,
    }

    /// The `TrustedVaultConnection` of the tests. It keeps the callbacks of the
    /// requests, so that the test answers them in turn.
    #[derive(Clone, Default)]
    struct FakeConnection {
        state: Rc<RefCell<FakeConnectionState>>,
    }

    struct FakeRequest;

    impl ConnectionRequest for FakeRequest {}

    impl TrustedVaultConnection<FakeCrypto> for FakeConnection {
        type AccountInfo = CoreAccountInfo;

        fn register_authentication_factor(
            &mut self,
            _account_info: &CoreAccountInfo,
            _security_domain: SecurityDomainId,
            member_keys_source: &MemberKeysSource,
            authentication_factor_public_key: &SecureBoxPublicKey<FakeCrypto>,
            _authentication_factor_type_and_registration_params: AuthenticationFactorTypeAndRegistrationParams,
            callback: RegisterAuthenticationFactorCallback,
        ) -> Box<dyn ConnectionRequest> {
            let mut state = self.state.borrow_mut();
            if let MemberKeysSource::TrustedVaultKeys(keys) = member_keys_source {
                state.registered_keys.push(keys.clone());
            }
            state
                .registered_public_keys
                .push(authentication_factor_public_key.export_to_bytes());
            state.register_callbacks.push_back(callback);
            Box::new(FakeRequest)
        }

        fn register_local_device_without_keys(
            &mut self,
            _account_info: &CoreAccountInfo,
            _security_domain: SecurityDomainId,
            _device_public_key: &SecureBoxPublicKey<FakeCrypto>,
            _callback: RegisterAuthenticationFactorCallback,
        ) -> Box<dyn ConnectionRequest> {
            unreachable!("not used by the enrollment handler")
        }

        fn reregister_local_device(
            &mut self,
            _account_info: &CoreAccountInfo,
            _security_domain: SecurityDomainId,
            _trusted_vault_keys: &[TrustedVaultKeyAndVersion],
            _device_public_key: &SecureBoxPublicKey<FakeCrypto>,
            _callback: RegisterAuthenticationFactorCallback,
        ) -> Box<dyn ConnectionRequest> {
            unreachable!("not used by the enrollment handler")
        }

        fn download_new_keys(
            &mut self,
            _account_info: &CoreAccountInfo,
            _security_domain: SecurityDomainId,
            _known_trusted_vault_keys: &[TrustedVaultKeyAndVersion],
            _device_key_pair: Box<
                components_trusted_vault_s2::securebox::SecureBoxKeyPair<FakeCrypto>,
            >,
            _callback: DownloadNewKeysCallback,
        ) -> Box<dyn ConnectionRequest> {
            unreachable!("not used by the enrollment handler")
        }

        fn download_security_domain_state(
            &mut self,
            _account_info: &CoreAccountInfo,
            _security_domain: SecurityDomainId,
            _callback: DownloadSecurityDomainStateCallback,
        ) -> Box<dyn ConnectionRequest> {
            unreachable!("not used by the enrollment handler")
        }

        fn download_gaia_password_public_key(
            &mut self,
            _account_info: &CoreAccountInfo,
            callback: DownloadGaiaPasswordPublicKeyCallback,
        ) -> Box<dyn ConnectionRequest> {
            let mut state = self.state.borrow_mut();
            state.download_calls += 1;
            state.download_callbacks.push_back(callback);
            Box::new(FakeRequest)
        }

        fn rotate_shared_key(
            &mut self,
            _account_info: &CoreAccountInfo,
            _security_domain: SecurityDomainId,
            last_trusted_vault_key_and_version: &TrustedVaultKeyAndVersion,
            new_trusted_vault_key: &[u8],
            callback: RotateSharedKeyCallback,
        ) -> Box<dyn ConnectionRequest> {
            let mut state = self.state.borrow_mut();
            state.rotate_calls.push((
                last_trusted_vault_key_and_version.clone(),
                new_trusted_vault_key.to_vec(),
            ));
            state.rotate_callbacks.push_back(callback);
            Box::new(FakeRequest)
        }

        fn download_authentication_factors_registration_state(
            &mut self,
            _account_info: &CoreAccountInfo,
            _security_domain: SecurityDomainId,
            _callback: DownloadAuthenticationFactorsRegistrationStateCallback<FakeCrypto>,
            _keep_alive_callback: Box<dyn FnMut()>,
        ) -> Box<dyn ConnectionRequest> {
            unreachable!("not used by the enrollment handler")
        }

        fn download_authentication_factors_registration_state_filtered(
            &mut self,
            _account_info: &CoreAccountInfo,
            _security_domain: SecurityDomainId,
            _recovery_factor_filter: BTreeSet<SecurityDomainMember_MemberType>,
            _force_strong_read: bool,
            _callback: DownloadAuthenticationFactorsRegistrationStateCallback<FakeCrypto>,
            _keep_alive_callback: Box<dyn FnMut()>,
        ) -> Box<dyn ConnectionRequest> {
            unreachable!("not used by the enrollment handler")
        }

        fn download_product_keys(
            &mut self,
            _account_info: &CoreAccountInfo,
            _product_name: &str,
            _domain_keys: &[TrustedVaultKeyAndVersion],
            _callback: DownloadProductKeysCallback,
        ) -> Box<dyn ConnectionRequest> {
            unreachable!("not used by the enrollment handler")
        }

        fn upload_product_key(
            &mut self,
            _account_info: &CoreAccountInfo,
            _product_name: &str,
            _wrapping_domain_key: &TrustedVaultKeyAndVersion,
            _product_key: &[u8],
            _callback: UploadProductKeyCallback,
        ) -> Box<dyn ConnectionRequest> {
            unreachable!("not used by the enrollment handler")
        }
    }

    type CanEnrollResult = (bool, TrustedVaultCanEnrollOutcomeForUma);
    type EnrollResult = (Vec<u8>, i32, TrustedVaultEnrollOutcomeForUma);
    /// What a callback stored, as `base::test::TestFuture` keeps it.
    type Slot<T> = Rc<RefCell<Option<T>>>;

    fn new_slot<T>() -> Slot<T> {
        Rc::new(RefCell::new(None))
    }

    /// `future.Get()`: runs the due tasks first, since failures are posted.
    fn take<T>(slot: &Slot<T>) -> Option<T> {
        current_default_task_queue().run_until_idle();
        slot.borrow_mut().take()
    }

    fn can_enroll_callback(
        slot: &Slot<CanEnrollResult>,
    ) -> CanEnrollCallback<TrustedVaultCanEnrollOutcomeForUma> {
        let slot = slot.clone();
        Box::new(move |enrolled, outcome| *slot.borrow_mut() = Some((enrolled, outcome)))
    }

    fn enroll_callback(
        slot: &Slot<EnrollResult>,
    ) -> EnrollCallback<TrustedVaultEnrollOutcomeForUma> {
        let slot = slot.clone();
        Box::new(move |key, version, outcome| {
            *slot.borrow_mut() = Some((key.to_vec(), version, outcome));
        })
    }

    /// `ChromeSyncEnrollmentHandlerTest`: one account, a fake connection and an
    /// in-memory storage.
    struct Harness {
        queue: &'static TaskQueue,
        storage: Rc<FakeKeyStorage>,
        connection: FakeConnection,
        account: CoreAccountInfo,
        handler: Option<ChromeSyncEnrollmentHandler<FakeCrypto>>,
    }

    fn valid_public_key() -> Vec<u8> {
        FakeCrypto::public_key_to_uncompressed_x962_point(&[0x11; 32])
    }

    fn constant_key() -> Vec<u8> {
        get_constant_trusted_vault_key()
    }

    impl Harness {
        fn new() -> Self {
            let storage = Rc::new(FakeKeyStorage::default());
            let connection = FakeConnection::default();
            let account = CoreAccountInfo {
                gaia: GaiaId::new("user".to_string()),
                email: "user@gmail.com".to_string(),
                ..Default::default()
            };
            let shared_connection: Rc<
                RefCell<dyn TrustedVaultConnection<FakeCrypto, AccountInfo = CoreAccountInfo>>,
            > = Rc::new(RefCell::new(connection.clone()));
            let handler = ChromeSyncEnrollmentHandler::new(
                account.clone(),
                storage.clone(),
                shared_connection,
                Rc::new(FakeRandom),
            );
            Self {
                queue: current_default_task_queue(),
                storage,
                connection,
                account,
                handler: Some(handler),
            }
        }

        fn store_constant_keys(&self, last_key_version: i32) {
            self.storage.store_vault_keys(
                SecurityDomainId::ChromeSync,
                &[constant_key()],
                last_key_version,
            );
        }

        /// Runs the tasks that are due, as the callbacks of a failure are posted.
        fn run(&self) {
            self.queue.run_until_idle();
        }

        fn handler(&mut self) -> &mut ChromeSyncEnrollmentHandler<FakeCrypto> {
            self.handler.as_mut().expect("the handler is alive")
        }

        fn can_enroll(&mut self) -> Slot<CanEnrollResult> {
            let slot = new_slot();
            self.handler().can_enroll(can_enroll_callback(&slot));
            slot
        }

        fn enroll(&mut self) -> Slot<EnrollResult> {
            let slot = new_slot();
            self.handler().enroll(enroll_callback(&slot));
            slot
        }

        fn download_calls(&self) -> usize {
            self.connection.state.borrow().download_calls
        }

        fn next_download(&self) -> DownloadGaiaPasswordPublicKeyCallback {
            let callback = self
                .connection
                .state
                .borrow_mut()
                .download_callbacks
                .pop_front();
            callback.expect("a download is in flight")
        }

        fn next_register(&self) -> RegisterAuthenticationFactorCallback {
            let callback = self
                .connection
                .state
                .borrow_mut()
                .register_callbacks
                .pop_front();
            callback.expect("a registration is in flight")
        }

        fn next_rotate(&self) -> RotateSharedKeyCallback {
            let callback = self
                .connection
                .state
                .borrow_mut()
                .rotate_callbacks
                .pop_front();
            callback.expect("a rotation is in flight")
        }

        fn register_count(&self) -> usize {
            self.connection.state.borrow().registered_public_keys.len()
        }
    }

    #[test]
    fn should_return_true_if_conditions_are_satisfied() {
        let mut h = Harness::new();
        h.store_constant_keys(1);
        let slot = h.can_enroll();
        let download = h.next_download();
        download(
            TrustedVaultDownloadPasswordPublicKeyStatus::Success,
            &valid_public_key(),
        );

        assert_eq!(
            take(&slot),
            Some((true, TrustedVaultCanEnrollOutcomeForUma::Eligible))
        );
        assert_eq!(h.download_calls(), 1);
        assert_eq!(h.connection.state.borrow().download_calls, 1);
        assert_eq!(h.account.gaia, GaiaId::new("user".to_string()));
    }

    #[test]
    fn should_return_false_if_preconditions_not_met() {
        let mut h = Harness::new();

        // No keys in storage.
        let slot = h.can_enroll();
        h.run();
        assert_eq!(
            take(&slot),
            Some((false, TrustedVaultCanEnrollOutcomeForUma::NoLocalKeys))
        );

        // Non-constant key in storage.
        h.storage
            .store_vault_keys(SecurityDomainId::ChromeSync, &[vec![1, 2, 3]], 1);
        let slot = h.can_enroll();
        h.run();
        assert_eq!(
            take(&slot),
            Some((false, TrustedVaultCanEnrollOutcomeForUma::AlreadyEnrolled))
        );
        assert_eq!(h.download_calls(), 0);
    }

    #[test]
    fn should_coalesce_concurrent_can_enroll_requests() {
        let mut h = Harness::new();
        h.store_constant_keys(1);
        let slot1 = h.can_enroll();
        let slot2 = h.can_enroll();

        let download = h.next_download();
        download(
            TrustedVaultDownloadPasswordPublicKeyStatus::Success,
            &valid_public_key(),
        );

        let eligible = Some((true, TrustedVaultCanEnrollOutcomeForUma::Eligible));
        assert_eq!(take(&slot1), eligible);
        assert_eq!(take(&slot2), eligible);
        assert_eq!(h.download_calls(), 1);
    }

    #[test]
    fn should_return_false_if_download_fails_or_invalid() {
        let mut h = Harness::new();
        h.store_constant_keys(1);

        // No Gaia password public key on the server.
        let slot = h.can_enroll();
        let download = h.next_download();
        download(
            TrustedVaultDownloadPasswordPublicKeyStatus::NoPublicKey,
            &[],
        );
        assert_eq!(
            take(&slot),
            Some((
                false,
                TrustedVaultCanEnrollOutcomeForUma::NoEligibleGaiaPassword
            ))
        );

        // Network error.
        let slot = h.can_enroll();
        let download = h.next_download();
        download(
            TrustedVaultDownloadPasswordPublicKeyStatus::NetworkError,
            &[],
        );
        assert_eq!(
            take(&slot),
            Some((
                false,
                TrustedVaultCanEnrollOutcomeForUma::GaiaPasswordFetchFailed
            ))
        );

        // Invalid public key bytes.
        let slot = h.can_enroll();
        let download = h.next_download();
        download(
            TrustedVaultDownloadPasswordPublicKeyStatus::Success,
            &[1, 2, 3],
        );
        assert_eq!(
            take(&slot),
            Some((
                false,
                TrustedVaultCanEnrollOutcomeForUma::GaiaPasswordFetchFailed
            ))
        );
    }

    #[test]
    fn should_abort_can_enroll_on_destruction() {
        let mut h = Harness::new();
        h.store_constant_keys(1);
        let slot = h.can_enroll();
        assert_eq!(h.download_calls(), 1);

        h.handler = None;
        h.run();
        assert_eq!(take(&slot), None);
    }

    #[test]
    fn should_enroll() {
        let mut h = Harness::new();
        let constant_key_version = 5;
        let new_key_version = 6;
        h.store_constant_keys(constant_key_version);

        let slot = h.enroll();
        let download = h.next_download();
        download(
            TrustedVaultDownloadPasswordPublicKeyStatus::Success,
            &valid_public_key(),
        );

        let register = h.next_register();
        {
            let state = h.connection.state.borrow();
            assert_eq!(
                state.registered_keys,
                vec![vec![TrustedVaultKeyAndVersion::new(
                    constant_key(),
                    constant_key_version
                )]]
            );
            assert_eq!(state.registered_public_keys, vec![valid_public_key()]);
        }
        register(
            TrustedVaultRegistrationStatus::Success,
            constant_key_version,
        );

        let rotate = h.next_rotate();
        {
            let state = h.connection.state.borrow();
            assert_eq!(state.rotate_calls.len(), 1);
            assert_eq!(
                state.rotate_calls[0].0,
                TrustedVaultKeyAndVersion::new(constant_key(), constant_key_version)
            );
            assert_eq!(state.rotate_calls[0].1.len(), 32);
        }
        let rotated_key = h.connection.state.borrow().rotate_calls[0].1.clone();
        rotate(TrustedVaultKeyRotationStatus::Success, new_key_version);

        assert_eq!(
            take(&slot),
            Some((
                rotated_key,
                new_key_version,
                TrustedVaultEnrollOutcomeForUma::Success
            ))
        );
    }

    #[test]
    fn should_reject_concurrent_enroll_while_in_flight() {
        let mut h = Harness::new();
        let constant_key_version = 5;
        let new_key_version = 6;
        h.store_constant_keys(constant_key_version);

        let slot1 = h.enroll();
        let slot2 = h.enroll();
        h.run();

        // The second call fails at once, without disrupting the first.
        assert_eq!(
            take(&slot2),
            Some((
                Vec::new(),
                -1,
                TrustedVaultEnrollOutcomeForUma::AlreadyInProgress
            ))
        );

        let download = h.next_download();
        download(
            TrustedVaultDownloadPasswordPublicKeyStatus::Success,
            &valid_public_key(),
        );
        let register = h.next_register();
        register(
            TrustedVaultRegistrationStatus::Success,
            constant_key_version,
        );
        let rotate = h.next_rotate();
        rotate(TrustedVaultKeyRotationStatus::Success, new_key_version);

        let (key, version, outcome) = take(&slot1).expect("the first enroll finished");
        assert_eq!(key.len(), 32);
        assert_eq!(version, new_key_version);
        assert_eq!(outcome, TrustedVaultEnrollOutcomeForUma::Success);
    }

    #[test]
    fn should_fail_enroll_if_local_prerequisites_not_met_or_lost_mid_flight() {
        let mut h = Harness::new();

        // No keys stored initially.
        let slot = h.enroll();
        h.run();
        assert_eq!(
            take(&slot),
            Some((Vec::new(), -1, TrustedVaultEnrollOutcomeForUma::NoLocalKeys))
        );

        h.store_constant_keys(5);
        let slot = h.enroll();
        let download = h.next_download();

        // A non-constant key is stored while the download is in flight.
        h.storage
            .store_vault_keys(SecurityDomainId::ChromeSync, &[vec![1, 2, 3]], 2);
        download(
            TrustedVaultDownloadPasswordPublicKeyStatus::Success,
            &valid_public_key(),
        );

        assert_eq!(h.register_count(), 0);
        assert_eq!(
            take(&slot),
            Some((
                Vec::new(),
                -1,
                TrustedVaultEnrollOutcomeForUma::AlreadyEnrolled
            ))
        );
    }

    #[test]
    fn should_fail_enroll_on_no_eligible_gaia_password_or_local_data_obsolete() {
        let mut h = Harness::new();
        h.store_constant_keys(5);

        // The server responds with NoPublicKey.
        let slot = h.enroll();
        let download = h.next_download();
        download(
            TrustedVaultDownloadPasswordPublicKeyStatus::NoPublicKey,
            &[],
        );
        assert_eq!(
            take(&slot),
            Some((
                Vec::new(),
                -1,
                TrustedVaultEnrollOutcomeForUma::NoEligibleGaiaPassword
            ))
        );

        // RegisterAuthenticationFactor responds with LocalDataObsolete.
        let slot = h.enroll();
        let download = h.next_download();
        download(
            TrustedVaultDownloadPasswordPublicKeyStatus::Success,
            &valid_public_key(),
        );
        let register = h.next_register();
        register(TrustedVaultRegistrationStatus::LocalDataObsolete, 0);
        assert_eq!(
            take(&slot),
            Some((
                Vec::new(),
                -1,
                TrustedVaultEnrollOutcomeForUma::LocalDataObsolete
            ))
        );

        // RotateSharedKey responds with LocalDataObsolete.
        let slot = h.enroll();
        let download = h.next_download();
        download(
            TrustedVaultDownloadPasswordPublicKeyStatus::Success,
            &valid_public_key(),
        );
        let register = h.next_register();
        register(TrustedVaultRegistrationStatus::Success, 5);
        let rotate = h.next_rotate();
        rotate(TrustedVaultKeyRotationStatus::LocalDataObsolete, 0);
        assert_eq!(
            take(&slot),
            Some((
                Vec::new(),
                -1,
                TrustedVaultEnrollOutcomeForUma::LocalDataObsolete
            ))
        );
    }

    #[test]
    fn should_retry_key_rotation_on_membership_mismatch_and_succeed() {
        let mut h = Harness::new();
        let constant_key_version = 5;
        let new_key_version = 6;
        h.store_constant_keys(constant_key_version);

        let slot = h.enroll();
        let download = h.next_download();
        download(
            TrustedVaultDownloadPasswordPublicKeyStatus::Success,
            &valid_public_key(),
        );
        let register = h.next_register();
        register(
            TrustedVaultRegistrationStatus::Success,
            constant_key_version,
        );

        // The first attempt returns MembershipMismatch; the second succeeds.
        let rotate1 = h.next_rotate();
        rotate1(TrustedVaultKeyRotationStatus::MembershipMismatch, 0);
        assert!(slot.borrow().is_none());
        let rotate2 = h.next_rotate();
        rotate2(TrustedVaultKeyRotationStatus::Success, new_key_version);

        let (key, version, outcome) = take(&slot).expect("the enroll finished");
        assert_eq!(key.len(), 32);
        assert_eq!(version, new_key_version);
        assert_eq!(outcome, TrustedVaultEnrollOutcomeForUma::SuccessAfterRetry);
        assert_eq!(h.connection.state.borrow().rotate_calls.len(), 2);
    }

    #[test]
    fn should_fail_when_key_rotation_retry_also_fails() {
        let mut h = Harness::new();
        let constant_key_version = 5;
        h.store_constant_keys(constant_key_version);

        let slot = h.enroll();
        let download = h.next_download();
        download(
            TrustedVaultDownloadPasswordPublicKeyStatus::Success,
            &valid_public_key(),
        );
        let register = h.next_register();
        register(
            TrustedVaultRegistrationStatus::Success,
            constant_key_version,
        );

        let rotate1 = h.next_rotate();
        rotate1(TrustedVaultKeyRotationStatus::MembershipMismatch, 0);
        assert!(slot.borrow().is_none());
        let rotate2 = h.next_rotate();
        rotate2(TrustedVaultKeyRotationStatus::MembershipMismatch, 0);

        assert_eq!(
            take(&slot),
            Some((
                Vec::new(),
                -1,
                TrustedVaultEnrollOutcomeForUma::KeyRotationFailed
            ))
        );
    }

    #[test]
    fn should_fail_enroll_when_steps_fail() {
        let mut h = Harness::new();
        let constant_key_version = 5;
        h.store_constant_keys(constant_key_version);

        // DownloadGaiaPasswordPublicKey fails.
        let slot = h.enroll();
        let download = h.next_download();
        download(
            TrustedVaultDownloadPasswordPublicKeyStatus::NetworkError,
            &[],
        );
        assert_eq!(
            take(&slot),
            Some((
                Vec::new(),
                -1,
                TrustedVaultEnrollOutcomeForUma::GaiaPasswordFetchFailed
            ))
        );

        // Invalid public key bytes.
        let slot = h.enroll();
        let download = h.next_download();
        download(
            TrustedVaultDownloadPasswordPublicKeyStatus::Success,
            &[1, 2, 3],
        );
        assert_eq!(
            take(&slot),
            Some((
                Vec::new(),
                -1,
                TrustedVaultEnrollOutcomeForUma::GaiaPasswordFetchFailed
            ))
        );

        // RegisterAuthenticationFactor fails.
        let slot = h.enroll();
        let download = h.next_download();
        download(
            TrustedVaultDownloadPasswordPublicKeyStatus::Success,
            &valid_public_key(),
        );
        let register = h.next_register();
        register(TrustedVaultRegistrationStatus::NetworkError, 0);
        assert_eq!(
            take(&slot),
            Some((
                Vec::new(),
                -1,
                TrustedVaultEnrollOutcomeForUma::GaiaPasswordRegistrationFailed
            ))
        );

        // RotateSharedKey fails with a non-retryable error.
        let slot = h.enroll();
        let download = h.next_download();
        download(
            TrustedVaultDownloadPasswordPublicKeyStatus::Success,
            &valid_public_key(),
        );
        let register = h.next_register();
        register(
            TrustedVaultRegistrationStatus::Success,
            constant_key_version,
        );
        let rotate = h.next_rotate();
        rotate(TrustedVaultKeyRotationStatus::NetworkError, 0);
        assert_eq!(
            take(&slot),
            Some((
                Vec::new(),
                -1,
                TrustedVaultEnrollOutcomeForUma::KeyRotationFailed
            ))
        );
    }

    #[test]
    fn should_abort_enroll_on_destruction() {
        let mut h = Harness::new();
        h.store_constant_keys(1);

        let slot = h.enroll();
        assert_eq!(h.download_calls(), 1);

        h.handler = None;
        h.run();
        assert_eq!(take(&slot), None);
    }
}
