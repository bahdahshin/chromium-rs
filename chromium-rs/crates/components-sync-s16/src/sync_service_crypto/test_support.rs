// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test-only stand-ins for the collaborators of `SyncServiceCrypto`, as used by
//! `components/sync/service/sync_service_crypto_unittest.cc`:
//!
//! - [`FakeClient`] is `trusted_vault::FakeTrustedVaultClient`, with the
//!   [`FakeServer`] behind it. Its observers are called by the fake outside of
//!   its own calls, as the production client does, and its callbacks may run
//!   before a call returns, as the C++ fake's do.
//! - [`MockDelegate`] is the `SyncServiceCrypto::Delegate` mock. It keeps the
//!   counts of the calls, which the C++ `EXPECT_CALL`s check.
//! - [`FakeEngine`] is `MockSyncEngine`. It records the calls, and it holds the
//!   completion callbacks until the test runs them, or runs them at once where
//!   the C++ `ON_CALL` does.
//! - [`TestFuture`] is `base::test::TestFuture`.
//! - [`HistogramTester`] is `base::HistogramTester`.
//!
//! The Nigori keys are real: they are derived with `crypto_s1`'s reference
//! primitives. The encryptor has a cipher that the tests never use, because the
//! delegate that encrypts the bootstrap token is a mock.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::rc::{Rc, Weak};
use std::sync::Arc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::TestClock;
use chromium_proto::components::sync::protocol::encryption::EncryptedData;
use chromium_proto::components::sync::protocol::nigori_specifics::NigoriKey;
use components_password_manager_s3::required_passphrase_verifier_impl::RequiredPassphraseVerifierImpl;
use components_services_s1::os_crypt_async::common::encryptor::{Cipher, Encryptor};
use components_signin_s5::account_info::CoreAccountInfo;
use components_sync_s1::base::custom_passphrase_bootstrap_token::CustomPassphraseBootstrapToken;
use components_sync_s1::base::passphrase_enums::PassphraseType;
use components_sync_s2::engine::sync_status::SyncStatus;
use components_sync_s3::engine::required_passphrase_verifier::RequiredPassphraseVerifier;
use components_sync_s3::model::crypto::key_derivation_params::KeyDerivationParams;
use components_sync_s3::model::crypto::nigori::{Nigori as S3Nigori, NigoriPassKey};
use components_sync_s4::nigori::nigori_key_bag::{Nigori, NigoriFactory};
use components_trusted_vault_s1::trusted_vault_client::{
    BoolCallback, EnrollCallback, FetchKeysCallback, IsEnrolledCallback, Staleness,
    TrustedVaultClient, TrustedVaultClientObserver, TrustedVaultUserActionTriggerForUma,
};
use components_trusted_vault_s1::trusted_vault_key_and_version::{
    get_trusted_vault_keys_with_versions, TrustedVaultKeyAndVersion,
};
use crypto_s1::reference::ReferencePrimitives;
use google_apis_gaia_s1::gaia_id::GaiaId;
use third_party_api::crypto::SecureRandom;

use super::{CryptoSyncEngine, Delegate, SyncEncryptionHandlerObserver, SyncServiceCrypto};

/// The size of the shared key that the fake client makes on enrollment.
const SHARED_KEY_LENGTH: usize = 32;

/// `CustomPassphraseBootstrapToken` of `passphrase`, as the sync engine exports
/// it (`CreateBootstrapToken` of the C++ tests).
pub(crate) fn create_bootstrap_token(
    passphrase: &str,
    derivation_params: &KeyDerivationParams,
) -> CustomPassphraseBootstrapToken {
    let env = Env::default();
    let nigori = S3Nigori::create_by_derivation_for_testing(
        &env.primitives,
        &env.histograms,
        &env.clock,
        derivation_params,
        passphrase.as_bytes(),
    );
    let (encryption_key, mac_key) = nigori.export_keys();
    CustomPassphraseBootstrapToken::from_proto(NigoriKey {
        encryption_key: Some(encryption_key),
        mac_key: Some(mac_key),
        ..NigoriKey::default()
    })
}

/// `MakeEncryptedData` of the C++ tests: the data that `passphrase` decrypts.
pub(crate) fn make_encrypted_data(
    passphrase: &str,
    derivation_params: &KeyDerivationParams,
) -> EncryptedData {
    let factory = TestFactory::new();
    let nigori = factory
        .create_by_derivation(derivation_params, passphrase.as_bytes())
        .expect("the test factory derives every key");
    EncryptedData {
        key_name: Some(nigori.get_key_name()),
        blob: Some(nigori.encrypt(b"test")),
        ..EncryptedData::default()
    }
}

/// `CreateVerifier` of the C++ tests: the verifier of the pending keys, which
/// also accepts a bootstrap token.
pub(crate) fn create_verifier(
    derivation_params: &KeyDerivationParams,
    pending_keys: EncryptedData,
) -> Box<Box<dyn RequiredPassphraseVerifier>> {
    let verifier = RequiredPassphraseVerifierImpl::new(
        Rc::new(TestFactory::new()),
        derivation_params.clone(),
        pending_keys,
        /*allow_bootstrap_token=*/ true,
    );
    Box::new(Box::new(verifier))
}

/// The `CoreAccountInfo` of the account used in most tests.
pub(crate) fn account_with_gaia(gaia: &str) -> CoreAccountInfo {
    CoreAccountInfo {
        gaia: GaiaId::new(gaia.to_owned()),
        ..CoreAccountInfo::default()
    }
}

/// Test-only cipher. The tests never encrypt or decrypt data with the
/// encryptor: the bootstrap token is encrypted by the mock delegate.
struct UnusedCipher;

impl Cipher for UnusedCipher {
    fn aes_256_gcm_seal(&self, _key: &[u8], _nonce: &[u8], _plaintext: &[u8]) -> Vec<u8> {
        unreachable!("the tests do not encrypt with the encryptor")
    }

    fn aes_256_gcm_open(&self, _key: &[u8], _nonce: &[u8], _ciphertext: &[u8]) -> Option<Vec<u8>> {
        unreachable!("the tests do not decrypt with the encryptor")
    }

    fn aes_128_cbc_encrypt(&self, _key: &[u8], _iv: &[u8], _plaintext: &[u8]) -> Vec<u8> {
        unreachable!("the tests do not encrypt with the encryptor")
    }

    fn aes_128_cbc_decrypt(&self, _key: &[u8], _iv: &[u8], _ciphertext: &[u8]) -> Option<Vec<u8>> {
        unreachable!("the tests do not decrypt with the encryptor")
    }

    fn random_bytes(&self, out: &mut [u8]) {
        out.fill(0);
    }
}

/// The encryptor of the tests. It has no keys, and its cipher is never used.
pub(crate) fn test_encryptor() -> Rc<Encryptor> {
    Rc::new(Encryptor::empty(Arc::new(UnusedCipher)))
}

/// A random source that counts.
#[derive(Default)]
struct CountingRandom(Cell<u8>);

impl SecureRandom for CountingRandom {
    fn fill(&self, out: &mut [u8]) {
        for byte in out {
            let next = self.0.get().wrapping_add(1);
            self.0.set(next);
            *byte = next;
        }
    }
}

/// The primitives, the clock and the feature list of the Nigori keys.
struct Env {
    primitives: ReferencePrimitives,
    rng: CountingRandom,
    clock: TestClock,
    features: FeatureList,
    histograms: Histograms,
}

impl Default for Env {
    fn default() -> Self {
        Self {
            primitives: ReferencePrimitives,
            rng: CountingRandom::default(),
            clock: TestClock::default(),
            features: FeatureList::default(),
            histograms: Histograms::default(),
        }
    }
}

/// The Nigori keys of the tests, as derived by the reference primitives.
struct TestNigori {
    nigori: S3Nigori,
    env: Rc<Env>,
}

impl Nigori for TestNigori {
    fn get_key_name(&self) -> String {
        self.nigori.get_key_name(&self.env.primitives)
    }

    fn export_keys(&self) -> (Vec<u8>, Vec<u8>) {
        self.nigori.export_keys()
    }

    fn encrypt(&self, value: &[u8]) -> String {
        self.nigori.encrypt(
            &self.env.features,
            &self.env.primitives,
            &self.env.rng,
            value,
        )
    }

    fn decrypt(&self, encrypted: &str, decrypted: &mut Vec<u8>) -> bool {
        self.nigori
            .decrypt(&self.env.primitives, encrypted, decrypted)
    }
}

/// Makes the [`TestNigori`] keys.
struct TestFactory {
    env: Rc<Env>,
}

impl TestFactory {
    fn new() -> Self {
        Self {
            env: Rc::new(Env::default()),
        }
    }
}

impl NigoriFactory for TestFactory {
    type Nigori = TestNigori;

    fn create_by_derivation(
        &self,
        key_derivation_params: &KeyDerivationParams,
        password: &[u8],
    ) -> Option<TestNigori> {
        let nigori = S3Nigori::create_by_derivation(
            NigoriPassKey::for_testing(),
            &self.env.primitives,
            &self.env.histograms,
            &self.env.clock,
            key_derivation_params,
            password,
        );
        Some(TestNigori {
            nigori,
            env: self.env.clone(),
        })
    }

    fn create_by_import(&self, encryption_key: &[u8], mac_key: &[u8]) -> Option<TestNigori> {
        S3Nigori::create_by_import(NigoriPassKey::for_testing(), encryption_key, mac_key).map(
            |nigori| TestNigori {
                nigori,
                env: self.env.clone(),
            },
        )
    }
}

/// `FakeTrustedVaultClient::FakeServer`: the keys and the recovery methods that
/// the server holds for each account.
#[derive(Default)]
pub(crate) struct FakeServer {
    keys_by_gaia: BTreeMap<String, Vec<Vec<u8>>>,
    recovery_methods_by_gaia: BTreeMap<String, Vec<(Vec<u8>, i32)>>,
}

impl FakeServer {
    /// `StoreKeysOnServer`.
    fn store_keys_on_server(&mut self, gaia_id: &GaiaId, keys: &[Vec<u8>]) {
        self.keys_by_gaia
            .insert(gaia_id.as_str().to_owned(), keys.to_vec());
    }

    /// `RequestRotatedKeysFromServer`: the latest keys of the account, if they
    /// contain `key_known_by_client`. Otherwise no keys.
    fn request_rotated_keys_from_server(
        &self,
        gaia_id: &GaiaId,
        key_known_by_client: &[u8],
    ) -> Vec<Vec<u8>> {
        let Some(latest_keys) = self.keys_by_gaia.get(gaia_id.as_str()) else {
            return Vec::new();
        };
        if !latest_keys
            .iter()
            .any(|key| key.as_slice() == key_known_by_client)
        {
            return Vec::new();
        }
        latest_keys.clone()
    }

    /// `AddRecoveryMethod`.
    fn add_recovery_method(&mut self, gaia_id: &GaiaId, public_key: &[u8], method_type_hint: i32) {
        self.recovery_methods_by_gaia
            .entry(gaia_id.as_str().to_owned())
            .or_default()
            .push((public_key.to_vec(), method_type_hint));
    }

    /// `GetRecoveryMethods`: whether the account has any recovery method.
    fn has_recovery_methods(&self, gaia_id: &GaiaId) -> bool {
        self.recovery_methods_by_gaia
            .get(gaia_id.as_str())
            .is_some_and(|methods| !methods.is_empty())
    }
}

/// The keys of one account, as the client caches them.
#[derive(Default)]
struct CachedKeysPerUser {
    marked_as_stale: bool,
    keys: Vec<TrustedVaultKeyAndVersion>,
}

/// A notification to the observers of the client.
#[derive(Clone, Copy)]
enum Notification {
    KeysChanged(Option<TrustedVaultUserActionTriggerForUma>),
    RecoverabilityChanged,
}

/// The state of [`FakeClient`].
struct FakeState {
    /// For the responses that run later and must check the client is alive.
    self_weak: Weak<RefCell<FakeState>>,
    server: FakeServer,
    cached_keys: BTreeMap<String, CachedKeysPerUser>,
    observers: Vec<Rc<dyn TrustedVaultClientObserver>>,
    /// Notifications that the observers receive once the client call returns.
    pending_notifications: VecDeque<Notification>,
    /// Responses to the calls that complete later, in order.
    pending_responses: Vec<Box<dyn FnOnce()>>,
    fetch_count: i32,
    keys_marked_as_stale_count: i32,
    /// Never incremented, as in the C++ fake.
    server_request_count: i32,
    get_is_recoverability_degraded_call_count: i32,
    is_enrolled_call_count: i32,
    can_enroll_call_count: i32,
    enroll_call_count: i32,
    is_recovery_method_required: bool,
    add_trusted_recovery_method_success: bool,
    is_enrolled: bool,
    is_enrolled_staleness: Staleness,
    can_enroll: bool,
    enroll_success: bool,
    /// Makes the shared keys of the enrollments, which are not random here.
    enrolled_keys_count: u8,
}

impl FakeState {
    /// `FakeTrustedVaultClient::StoreKeys`. The observers are notified later,
    /// outside of the client call, if the keys changed.
    fn store_keys_inner(
        &mut self,
        gaia_id: &GaiaId,
        keys: &[Vec<u8>],
        last_key_version: i32,
        trigger: Option<TrustedVaultUserActionTriggerForUma>,
    ) {
        let cached = self
            .cached_keys
            .entry(gaia_id.as_str().to_owned())
            .or_default();
        let keys_changed = cached.keys.len() != keys.len()
            || cached
                .keys
                .iter()
                .zip(keys)
                .any(|(cached_key, key)| cached_key.key.as_slice() != key.as_slice());
        cached.keys = get_trusted_vault_keys_with_versions(keys, last_key_version);
        cached.marked_as_stale = false;
        if keys_changed {
            self.pending_notifications
                .push_back(Notification::KeysChanged(trigger));
        }
    }
}

/// Runs the notifications that are queued, in order, to the observers. No
/// borrow of the state is held while an observer runs.
fn flush_notifications(state: &RefCell<FakeState>) {
    loop {
        let next = state.borrow_mut().pending_notifications.pop_front();
        let Some(notification) = next else {
            return;
        };
        let observers = state.borrow().observers.clone();
        for observer in observers {
            match notification {
                Notification::KeysChanged(trigger) => {
                    observer.on_trusted_vault_keys_changed(trigger);
                }
                Notification::RecoverabilityChanged => {
                    observer.on_trusted_vault_recoverability_changed();
                }
            }
        }
    }
}

/// The outcome of the stale branch of `FetchKeys`.
enum StaleFetch {
    /// The callback gets these keys.
    Deliver(Vec<TrustedVaultKeyAndVersion>),
    /// The server has newer keys, which the client stores before the callback.
    Rotated(Vec<Vec<u8>>),
}

/// `FakeTrustedVaultClient::CompleteStaleFetchKeys`: the fetch that was issued
/// after the keys were marked as stale.
fn complete_stale_fetch_keys(
    state: &Rc<RefCell<FakeState>>,
    gaia_id: &GaiaId,
    callback: FetchKeysCallback,
) {
    let outcome = {
        let mut guard = state.borrow_mut();
        let FakeState {
            server,
            cached_keys,
            ..
        } = &mut *guard;
        let cached = cached_keys.entry(gaia_id.as_str().to_owned()).or_default();
        if cached.keys.is_empty() {
            StaleFetch::Deliver(Vec::new())
        } else if !cached.marked_as_stale {
            StaleFetch::Deliver(cached.keys.clone())
        } else {
            let known = cached
                .keys
                .last()
                .map(|key| key.key.clone())
                .unwrap_or_default();
            let rotated = server.request_rotated_keys_from_server(gaia_id, &known);
            if rotated.is_empty() {
                cached.keys.clear();
                cached.marked_as_stale = false;
                StaleFetch::Deliver(Vec::new())
            } else {
                StaleFetch::Rotated(rotated)
            }
        }
    };
    // The callback runs without a borrow of the state.
    match outcome {
        StaleFetch::Deliver(keys) => callback(&keys),
        StaleFetch::Rotated(rotated) => {
            let last_key_version = i32::try_from(rotated.len()).unwrap_or(i32::MAX);
            let keys = get_trusted_vault_keys_with_versions(&rotated, last_key_version);
            state
                .borrow_mut()
                .store_keys_inner(gaia_id, &rotated, last_key_version, None);
            flush_notifications(state);
            callback(&keys);
        }
    }
}

/// `FakeTrustedVaultClient::CompleteEnroll`: makes a new key version. The
/// observers are notified before the callback runs.
fn complete_enroll(state: &Rc<RefCell<FakeState>>, gaia_id: &GaiaId, callback: EnrollCallback) {
    let outcome = {
        let mut guard = state.borrow_mut();
        if !guard.enroll_success {
            None
        } else {
            guard.enrolled_keys_count = guard.enrolled_keys_count.wrapping_add(1);
            let new_shared_key = vec![guard.enrolled_keys_count; SHARED_KEY_LENGTH];
            let FakeState {
                server,
                cached_keys,
                pending_notifications,
                ..
            } = &mut *guard;
            let cached = cached_keys.entry(gaia_id.as_str().to_owned()).or_default();
            let new_key_version = cached.keys.last().map_or(1, |key| key.version + 1);
            cached.keys.push(TrustedVaultKeyAndVersion::new(
                new_shared_key.clone(),
                new_key_version,
            ));
            cached.marked_as_stale = false;
            let all_keys: Vec<Vec<u8>> = cached.keys.iter().map(|key| key.key.clone()).collect();
            server.store_keys_on_server(gaia_id, &all_keys);
            pending_notifications.push_back(Notification::KeysChanged(None));
            Some((new_shared_key, new_key_version))
        }
    };
    flush_notifications(state);
    match outcome {
        Some((new_shared_key, new_key_version)) => callback(&new_shared_key, new_key_version),
        None => callback(&[], -1),
    }
}

/// `trusted_vault::FakeTrustedVaultClient`: the client of the tests. It is
/// shared, as the crypto object needs it, and the tests use it through this
/// handle.
#[derive(Clone)]
pub(crate) struct FakeClient(Rc<RefCell<FakeState>>);

impl FakeClient {
    /// `FakeTrustedVaultClient()`.
    pub(crate) fn new() -> Self {
        Self(Rc::new_cyclic(|weak| {
            RefCell::new(FakeState {
                self_weak: weak.clone(),
                server: FakeServer::default(),
                cached_keys: BTreeMap::new(),
                observers: Vec::new(),
                pending_notifications: VecDeque::new(),
                pending_responses: Vec::new(),
                fetch_count: 0,
                keys_marked_as_stale_count: 0,
                server_request_count: 0,
                get_is_recoverability_degraded_call_count: 0,
                is_enrolled_call_count: 0,
                can_enroll_call_count: 0,
                enroll_call_count: 0,
                is_recovery_method_required: false,
                add_trusted_recovery_method_success: true,
                is_enrolled: false,
                is_enrolled_staleness: Staleness::Unknown,
                can_enroll: true,
                enroll_success: true,
                enrolled_keys_count: 0,
            })
        }))
    }

    /// The client as the crypto object takes it.
    pub(crate) fn as_client(
        &self,
    ) -> Rc<RefCell<dyn TrustedVaultClient<AccountInfo = CoreAccountInfo>>> {
        self.0.clone()
    }

    /// `server()->StoreKeysOnServer`.
    pub(crate) fn store_keys_on_server(&self, gaia_id: &GaiaId, keys: &[Vec<u8>]) {
        self.0
            .borrow_mut()
            .server
            .store_keys_on_server(gaia_id, keys);
    }

    /// `FakeServer::MimicKeyRetrievalByUser`: the client stores the keys of the
    /// server, as the user retrieved them.
    pub(crate) fn mimic_key_retrieval_by_user(
        &self,
        gaia_id: &GaiaId,
        trigger: Option<TrustedVaultUserActionTriggerForUma>,
    ) {
        let keys = self
            .0
            .borrow()
            .server
            .keys_by_gaia
            .get(gaia_id.as_str())
            .cloned()
            .expect("StoreKeysOnServer() should have been called");
        let last_key_version = i32::try_from(keys.len()).unwrap_or(i32::MAX);
        self.0
            .borrow_mut()
            .store_keys_inner(gaia_id, &keys, last_key_version, trigger);
        flush_notifications(&self.0);
    }

    /// `fetch_count()`.
    pub(crate) fn fetch_count(&self) -> i32 {
        self.0.borrow().fetch_count
    }

    /// `keys_marked_as_stale_count()`.
    pub(crate) fn keys_marked_as_stale_count(&self) -> i32 {
        self.0.borrow().keys_marked_as_stale_count
    }

    /// `server_request_count()`.
    pub(crate) fn server_request_count(&self) -> i32 {
        self.0.borrow().server_request_count
    }

    /// `get_is_recoverablity_degraded_call_count()`.
    pub(crate) fn get_is_recoverablity_degraded_call_count(&self) -> i32 {
        self.0.borrow().get_is_recoverability_degraded_call_count
    }

    /// `can_enroll_call_count()`.
    pub(crate) fn can_enroll_call_count(&self) -> i32 {
        self.0.borrow().can_enroll_call_count
    }

    /// `enroll_call_count()`.
    pub(crate) fn enroll_call_count(&self) -> i32 {
        self.0.borrow().enroll_call_count
    }

    /// `GetStoredKeys`: the keys that the client caches for the account.
    pub(crate) fn get_stored_keys(&self, gaia_id: &GaiaId) -> Vec<Vec<u8>> {
        self.0
            .borrow()
            .cached_keys
            .get(gaia_id.as_str())
            .map(|cached| cached.keys.iter().map(|key| key.key.clone()).collect())
            .unwrap_or_default()
    }

    /// `GetPendingRequestCount`.
    pub(crate) fn get_pending_request_count(&self) -> usize {
        self.0.borrow().pending_responses.len()
    }

    /// `CompleteAllPendingRequests`: runs the responses that were pending, in
    /// order. Returns false if there were none. The responses that the
    /// callbacks make later stay pending.
    pub(crate) fn complete_all_pending_requests(&self) -> bool {
        let batch = {
            let mut state = self.0.borrow_mut();
            if state.pending_responses.is_empty() {
                return false;
            }
            std::mem::take(&mut state.pending_responses)
        };
        for response in batch {
            response();
            flush_notifications(&self.0);
        }
        true
    }

    /// `SetIsRecoveryMethodRequired`: notifies the observers.
    pub(crate) fn set_is_recovery_method_required(&self, required: bool) {
        self.0.borrow_mut().is_recovery_method_required = required;
        self.0
            .borrow_mut()
            .pending_notifications
            .push_back(Notification::RecoverabilityChanged);
        flush_notifications(&self.0);
    }

    /// `SetCanEnroll`.
    pub(crate) fn set_can_enroll(&self, can_enroll: bool) {
        self.0.borrow_mut().can_enroll = can_enroll;
    }

    /// `SetEnrollSuccess`.
    pub(crate) fn set_enroll_success(&self, success: bool) {
        self.0.borrow_mut().enroll_success = success;
    }

    /// Registers an observer, as `ScopedObservation::Observe` does.
    pub(crate) fn add_observer(&self, observer: &Rc<dyn TrustedVaultClientObserver>) {
        self.0.borrow_mut().observers.push(Rc::clone(observer));
    }

    /// Unregisters an observer, as the end of a `ScopedObservation` does.
    pub(crate) fn remove_observer(&self, observer: &Rc<dyn TrustedVaultClientObserver>) {
        self.0
            .borrow_mut()
            .observers
            .retain(|registered| !Rc::ptr_eq(registered, observer));
    }
}

impl TrustedVaultClient for FakeState {
    type AccountInfo = CoreAccountInfo;

    fn add_observer(&mut self, observer: &Rc<dyn TrustedVaultClientObserver>) {
        self.observers.push(Rc::clone(observer));
    }

    fn remove_observer(&mut self, observer: &Rc<dyn TrustedVaultClientObserver>) {
        self.observers
            .retain(|registered| !Rc::ptr_eq(registered, observer));
    }

    fn fetch_keys(&mut self, account_info: &CoreAccountInfo, callback: FetchKeysCallback) {
        self.fetch_count += 1;
        let gaia_id = account_info.gaia.clone();
        let cached = self
            .cached_keys
            .entry(gaia_id.as_str().to_owned())
            .or_default();
        if cached.keys.is_empty() {
            self.pending_responses.push(Box::new(move || callback(&[])));
            return;
        }
        if !cached.marked_as_stale {
            let keys = cached.keys.clone();
            self.pending_responses
                .push(Box::new(move || callback(&keys)));
            return;
        }
        let state = self.self_weak.clone();
        self.pending_responses.push(Box::new(move || {
            if let Some(state) = state.upgrade() {
                complete_stale_fetch_keys(&state, &gaia_id, callback);
            }
        }));
    }

    fn mark_local_keys_as_stale(&mut self, account_info: &CoreAccountInfo, callback: BoolCallback) {
        self.keys_marked_as_stale_count += 1;
        let cached = self
            .cached_keys
            .entry(account_info.gaia.as_str().to_owned())
            .or_default();
        if cached.keys.is_empty() || cached.marked_as_stale {
            callback(false);
            return;
        }
        cached.marked_as_stale = true;
        callback(true);
    }

    fn store_keys(
        &mut self,
        gaia_id: &GaiaId,
        keys: &[Vec<u8>],
        last_key_version: i32,
        trigger: Option<TrustedVaultUserActionTriggerForUma>,
    ) {
        self.store_keys_inner(gaia_id, keys, last_key_version, trigger);
    }

    fn get_is_recoverability_degraded(
        &mut self,
        account_info: &CoreAccountInfo,
        callback: BoolCallback,
    ) {
        self.get_is_recoverability_degraded_call_count += 1;
        let degraded = self.is_recovery_method_required
            && !self.server.has_recovery_methods(&account_info.gaia);
        self.pending_responses
            .push(Box::new(move || callback(degraded)));
    }

    fn add_trusted_recovery_method(
        &mut self,
        gaia_id: &GaiaId,
        public_key: &[u8],
        method_type_hint: i32,
        callback: BoolCallback,
    ) {
        let success = self.add_trusted_recovery_method_success;
        if success {
            self.server
                .add_recovery_method(gaia_id, public_key, method_type_hint);
        }
        callback(success);
        self.pending_notifications
            .push_back(Notification::RecoverabilityChanged);
    }

    fn is_enrolled(&mut self, _account_info: &CoreAccountInfo, callback: IsEnrolledCallback) {
        self.is_enrolled_call_count += 1;
        let (enrolled, staleness) = (self.is_enrolled, self.is_enrolled_staleness);
        self.pending_responses
            .push(Box::new(move || callback(enrolled, staleness)));
    }

    fn can_enroll(&mut self, _account_info: &CoreAccountInfo, callback: BoolCallback) {
        self.can_enroll_call_count += 1;
        let can_enroll = self.can_enroll;
        self.pending_responses
            .push(Box::new(move || callback(can_enroll)));
    }

    fn enroll(&mut self, account_info: &CoreAccountInfo, callback: EnrollCallback) {
        self.enroll_call_count += 1;
        let gaia_id = account_info.gaia.clone();
        let state = self.self_weak.clone();
        self.pending_responses.push(Box::new(move || {
            if let Some(state) = state.upgrade() {
                complete_enroll(&state, &gaia_id, callback);
            }
        }));
    }

    fn clear_local_data_for_account(&mut self, account_info: &CoreAccountInfo) {
        self.cached_keys.remove(account_info.gaia.as_str());
    }
}

/// The delegate of the tests: the mock of `SyncServiceCrypto::Delegate`. Its
/// passphrase type is the one the test set, as the C++ `ON_CALL`s return it.
#[derive(Default)]
pub(crate) struct MockDelegate {
    passphrase_type: Cell<Option<PassphraseType>>,
    bootstrap_token: RefCell<CustomPassphraseBootstrapToken>,
    counts: RefCell<DelegateCounts>,
    /// The calls of the methods that the tests check the order of.
    events: RefCell<Vec<&'static str>>,
}

/// The number of calls of each `Delegate` method.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DelegateCounts {
    pub(crate) crypto_state_changed: u32,
    pub(crate) crypto_required_user_action_changed: u32,
    pub(crate) reconfigure_data_types_due_to_crypto: u32,
    pub(crate) passphrase_type_changed: u32,
    pub(crate) set_encryption_bootstrap_token: u32,
    pub(crate) get_encryption_bootstrap_token: u32,
}

/// The calls of the delegate that a test checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Call {
    CryptoStateChanged,
    Reconfigure,
    SetBootstrapToken,
}

impl Call {
    /// The number of calls of this method in `counts`.
    pub(crate) fn count(self, counts: &DelegateCounts) -> u32 {
        match self {
            Call::CryptoStateChanged => counts.crypto_state_changed,
            Call::Reconfigure => counts.reconfigure_data_types_due_to_crypto,
            Call::SetBootstrapToken => counts.set_encryption_bootstrap_token,
        }
    }
}

impl DelegateCounts {
    /// The counts of the calls made after `before` was taken.
    pub(crate) fn since(&self, before: &DelegateCounts) -> DelegateCounts {
        DelegateCounts {
            crypto_state_changed: self.crypto_state_changed - before.crypto_state_changed,
            crypto_required_user_action_changed: self.crypto_required_user_action_changed
                - before.crypto_required_user_action_changed,
            reconfigure_data_types_due_to_crypto: self.reconfigure_data_types_due_to_crypto
                - before.reconfigure_data_types_due_to_crypto,
            passphrase_type_changed: self.passphrase_type_changed - before.passphrase_type_changed,
            set_encryption_bootstrap_token: self.set_encryption_bootstrap_token
                - before.set_encryption_bootstrap_token,
            get_encryption_bootstrap_token: self.get_encryption_bootstrap_token
                - before.get_encryption_bootstrap_token,
        }
    }
}

impl MockDelegate {
    /// Takes the events recorded so far: the calls of
    /// `SetEncryptionBootstrapToken` and `ReconfigureDataTypesDueToCrypto`.
    pub(crate) fn take_events(&self) -> Vec<&'static str> {
        std::mem::take(&mut *self.events.borrow_mut())
    }

    /// `ON_CALL(GetEncryptionBootstrapToken)`: the token the delegate returns.
    pub(crate) fn set_bootstrap_token(&self, token: CustomPassphraseBootstrapToken) {
        *self.bootstrap_token.borrow_mut() = token;
    }

    /// The counts of the calls so far.
    pub(crate) fn counts(&self) -> DelegateCounts {
        *self.counts.borrow()
    }

    fn count(&self, update: impl FnOnce(&mut DelegateCounts)) {
        update(&mut self.counts.borrow_mut());
    }
}

impl Delegate for MockDelegate {
    fn crypto_state_changed(&self) {
        self.count(|counts| counts.crypto_state_changed += 1);
    }

    fn crypto_required_user_action_changed(&self) {
        self.count(|counts| counts.crypto_required_user_action_changed += 1);
    }

    fn reconfigure_data_types_due_to_crypto(&self) {
        self.count(|counts| counts.reconfigure_data_types_due_to_crypto += 1);
        self.events
            .borrow_mut()
            .push("ReconfigureDataTypesDueToCrypto");
    }

    fn passphrase_type_changed(&self, passphrase_type: PassphraseType) {
        self.count(|counts| counts.passphrase_type_changed += 1);
        self.passphrase_type.set(Some(passphrase_type));
    }

    fn get_passphrase_type(&self) -> Option<PassphraseType> {
        self.passphrase_type.get()
    }

    fn set_encryption_bootstrap_token(
        &self,
        _bootstrap_token: &CustomPassphraseBootstrapToken,
        _encryptor: &Encryptor,
    ) {
        self.count(|counts| counts.set_encryption_bootstrap_token += 1);
        self.events.borrow_mut().push("SetEncryptionBootstrapToken");
    }

    fn get_encryption_bootstrap_token(
        &self,
        _encryptor: &Encryptor,
    ) -> CustomPassphraseBootstrapToken {
        self.count(|counts| counts.get_encryption_bootstrap_token += 1);
        self.bootstrap_token.borrow().clone()
    }
}

/// What the fake engine does with `AddTrustedVaultDecryptionKeys`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum AddKeysBehavior {
    /// Keeps the callback until the test runs it.
    Stash,
    /// Accepts the keys if they are `keys`, and then runs the callback.
    AcceptIfEqual(Vec<Vec<u8>>),
    /// Accepts the keys, and then runs the callback.
    Accept,
}

/// The sync engine of the tests: `MockSyncEngine`.
pub(crate) struct FakeEngine {
    /// The crypto object that the engine reports to.
    crypto: Weak<SyncServiceCrypto<FakeEngine>>,
    status: SyncStatus,
    /// The number of `SetEncryptionPassphrase` calls, and the last passphrase.
    set_encryption_passphrase: Vec<String>,
    /// The `SetDecryptionPassphrase` calls.
    set_decryption_passphrase: Vec<String>,
    /// Whether the engine reports the bootstrap token as accepted when a
    /// passphrase is set, as `OnPassphraseAccepted` does in the C++ tests.
    accept_decryption_passphrase: bool,
    set_decryption_bootstrap_token: u32,
    add_keys_behavior: AddKeysBehavior,
    add_trusted_vault_decryption_keys: Vec<Vec<Vec<u8>>>,
    /// Callbacks of `AddTrustedVaultDecryptionKeys` that the test has not run.
    pending_add_keys_done: VecDeque<Box<dyn FnOnce()>>,
    /// The `SetTrustedVaultEncryptionPassphrase` calls: key and version.
    set_trusted_vault_encryption_passphrase: Vec<(Vec<u8>, i32)>,
    /// Callbacks of `SetTrustedVaultEncryptionPassphrase` that the test has not
    /// run.
    pending_set_tv_passphrase_done: VecDeque<Box<dyn FnOnce(bool)>>,
}

impl Default for FakeEngine {
    fn default() -> Self {
        Self {
            crypto: Weak::new(),
            status: SyncStatus::default(),
            set_encryption_passphrase: Vec::new(),
            set_decryption_passphrase: Vec::new(),
            accept_decryption_passphrase: false,
            set_decryption_bootstrap_token: 0,
            add_keys_behavior: AddKeysBehavior::Stash,
            add_trusted_vault_decryption_keys: Vec::new(),
            pending_add_keys_done: VecDeque::new(),
            set_trusted_vault_encryption_passphrase: Vec::new(),
            pending_set_tv_passphrase_done: VecDeque::new(),
        }
    }
}

impl FakeEngine {
    /// Gives the engine the crypto object, which the fake behaviours call.
    pub(crate) fn set_crypto(&mut self, crypto: &Rc<SyncServiceCrypto<FakeEngine>>) {
        self.crypto = Rc::downgrade(crypto);
    }

    /// `ON_CALL(GetDetailedStatus)`: the status that the engine reports.
    pub(crate) fn status_mut(&mut self) -> &mut SyncStatus {
        &mut self.status
    }

    /// `ON_CALL(AddTrustedVaultDecryptionKeys)`.
    pub(crate) fn set_add_keys_behavior(&mut self, behavior: AddKeysBehavior) {
        self.add_keys_behavior = behavior;
    }

    /// `ON_CALL(SetDecryptionPassphrase)`: accepts the bootstrap token.
    pub(crate) fn set_accept_decryption_passphrase(&mut self, accept: bool) {
        self.accept_decryption_passphrase = accept;
    }

    /// The passphrases that were set for the encryption.
    pub(crate) fn set_encryption_passphrase_calls(&self) -> &[String] {
        &self.set_encryption_passphrase
    }

    /// The passphrases that were set for the decryption.
    pub(crate) fn set_decryption_passphrase_calls(&self) -> &[String] {
        &self.set_decryption_passphrase
    }

    /// The number of `SetDecryptionBootstrapToken` calls.
    pub(crate) fn set_decryption_bootstrap_token_calls(&self) -> u32 {
        self.set_decryption_bootstrap_token
    }

    /// The keys that `AddTrustedVaultDecryptionKeys` was called with.
    pub(crate) fn add_trusted_vault_decryption_keys_calls(&self) -> &[Vec<Vec<u8>>] {
        &self.add_trusted_vault_decryption_keys
    }

    /// Takes the callback of the oldest `AddTrustedVaultDecryptionKeys` call
    /// that is not run yet.
    pub(crate) fn take_pending_add_keys_done(&mut self) -> Option<Box<dyn FnOnce()>> {
        self.pending_add_keys_done.pop_front()
    }

    /// The number of `AddTrustedVaultDecryptionKeys` callbacks not run yet.
    pub(crate) fn pending_add_keys_done_count(&self) -> usize {
        self.pending_add_keys_done.len()
    }

    /// The number of `SetTrustedVaultEncryptionPassphrase` callbacks not run yet.
    pub(crate) fn pending_set_tv_passphrase_done_count(&self) -> usize {
        self.pending_set_tv_passphrase_done.len()
    }

    /// Takes the callback of the oldest `SetTrustedVaultEncryptionPassphrase`
    /// call that is not run yet.
    pub(crate) fn take_pending_set_tv_passphrase_done(&mut self) -> Option<Box<dyn FnOnce(bool)>> {
        self.pending_set_tv_passphrase_done.pop_front()
    }

    /// The `SetTrustedVaultEncryptionPassphrase` calls: key and version.
    pub(crate) fn set_trusted_vault_encryption_passphrase_calls(&self) -> &[(Vec<u8>, i32)] {
        &self.set_trusted_vault_encryption_passphrase
    }

    /// The crypto object, which the fake behaviours call. It must be alive.
    fn crypto(&self) -> Rc<SyncServiceCrypto<FakeEngine>> {
        self.crypto
            .upgrade()
            .expect("the crypto object outlives the engine's calls")
    }
}

impl CryptoSyncEngine for FakeEngine {
    fn set_encryption_passphrase(&mut self, passphrase: &str) {
        self.set_encryption_passphrase.push(passphrase.to_owned());
    }

    fn set_trusted_vault_encryption_passphrase(
        &mut self,
        key: &[u8],
        version: i32,
        done_cb: Box<dyn FnOnce(bool)>,
    ) {
        self.set_trusted_vault_encryption_passphrase
            .push((key.to_vec(), version));
        self.pending_set_tv_passphrase_done.push_back(done_cb);
    }

    fn set_decryption_passphrase(&mut self, passphrase: &str) {
        self.set_decryption_passphrase.push(passphrase.to_owned());
        if self.accept_decryption_passphrase {
            self.crypto().on_passphrase_accepted(
                &CustomPassphraseBootstrapToken::create_fake_for_testing(1),
            );
        }
    }

    fn set_decryption_bootstrap_token(
        &mut self,
        _bootstrap_token: &CustomPassphraseBootstrapToken,
    ) {
        self.set_decryption_bootstrap_token += 1;
        self.crypto()
            .on_passphrase_accepted(&CustomPassphraseBootstrapToken::create_fake_for_testing(1));
    }

    fn add_trusted_vault_decryption_keys(&mut self, keys: &[Vec<u8>], done_cb: Box<dyn FnOnce()>) {
        self.add_trusted_vault_decryption_keys.push(keys.to_vec());
        match &self.add_keys_behavior {
            AddKeysBehavior::Stash => self.pending_add_keys_done.push_back(done_cb),
            AddKeysBehavior::AcceptIfEqual(expected) => {
                if keys == expected.as_slice() {
                    self.crypto().on_trusted_vault_key_accepted();
                }
                done_cb();
            }
            AddKeysBehavior::Accept => {
                self.crypto().on_trusted_vault_key_accepted();
                done_cb();
            }
        }
    }

    fn get_detailed_status(&self) -> &SyncStatus {
        &self.status
    }
}

/// `base::test::TestFuture`: the value that a callback delivers, which the
/// test waits for. [`TestFuture::get`] runs the posted tasks first.
pub(crate) struct TestFuture<T> {
    value: Rc<RefCell<Option<T>>>,
    queue: TaskQueue,
}

impl<T: 'static> TestFuture<T> {
    pub(crate) fn new(queue: &TaskQueue) -> Self {
        Self {
            value: Rc::new(RefCell::new(None)),
            queue: queue.clone(),
        }
    }

    /// A callback that delivers the value to this future.
    pub(crate) fn callback(&self) -> Box<dyn FnOnce(T)> {
        let value = Rc::clone(&self.value);
        Box::new(move |result| {
            *value.borrow_mut() = Some(result);
        })
    }

    /// `IsReady`.
    pub(crate) fn is_ready(&self) -> bool {
        self.value.borrow().is_some()
    }

    /// `Get`: runs the posted tasks, then takes the value. It panics if no value
    /// arrives, as the C++ test would hang.
    pub(crate) fn get(&self) -> T {
        self.queue.run_until_idle();
        self.value.borrow_mut().take().expect("the future is ready")
    }
}

/// `base::HistogramTester`: checks the samples of the histograms that the test
/// records.
pub(crate) struct HistogramTester {
    histograms: Histograms,
}

impl HistogramTester {
    pub(crate) fn new(histograms: &Histograms) -> Self {
        Self {
            histograms: histograms.clone(),
        }
    }

    /// `ExpectUniqueSample`: the histogram has exactly `count` samples, all of
    /// them `sample`.
    pub(crate) fn expect_unique_sample(&self, name: &str, sample: i64, count: usize) {
        assert_eq!(
            self.histograms.samples(name),
            vec![sample; count],
            "the samples of {name}"
        );
    }
}
