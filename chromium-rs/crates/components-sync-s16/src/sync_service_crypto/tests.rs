// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/service/sync_service_crypto_unittest.cc`: the 43
//! `TEST_F` cases of `SyncServiceCrypto`, with the fakes of [`super::test_support`].

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TestClock, TimeDelta};
use chromium_proto::components::sync::protocol::encryption::EncryptedData;
use components_signin_s5::account_info::CoreAccountInfo;
use components_sync_base_2::data_type::encryptable_user_types;
use components_sync_s1::base::custom_passphrase_bootstrap_token::CustomPassphraseBootstrapToken;
use components_sync_s1::base::passphrase_enums::PassphraseType;
use components_sync_s1::base::time::time_to_proto_time;
use components_sync_s1::engine::sync_encryption_handler::SyncEncryptionHandlerObserver;
use components_sync_s3::model::crypto::key_derivation_params::KeyDerivationParams;
use components_sync_s3::service::data_type_encryption_handler::DataTypeEncryptionHandler;
use components_trusted_vault_s1::trusted_vault_client::{
    TrustedVaultClientObserver, TrustedVaultUserActionTriggerForUma,
};
use google_apis_gaia_s1::gaia_id::GaiaId;

use super::test_support::{
    account_with_gaia, create_bootstrap_token, create_verifier, make_encrypted_data,
    test_encryptor, AddKeysBehavior, Call, DelegateCounts, FakeClient, FakeEngine, HistogramTester,
    MockDelegate, TestFuture,
};
use super::{
    Delegate, SyncServiceCrypto, SyncTrustedVaultCanEnrollOutcome, SyncTrustedVaultEnrollOutcome,
};

/// `kSyncingAccount`: the account used in most tests.
const SYNCING_ACCOUNT_GAIA: &str = "syncingaccount";
const TEST_PASSPHRASE: &str = "somepassphrase";

/// `kInitialTrustedVaultKeys`: the keys stored on the server for the syncing
/// account at the start of each test.
fn initial_trusted_vault_keys() -> Vec<Vec<u8>> {
    vec![vec![0, 1, 2, 3, 4]]
}

fn pbkdf2() -> KeyDerivationParams {
    KeyDerivationParams::create_for_pbkdf2()
}

fn syncing_account() -> CoreAccountInfo {
    account_with_gaia(SYNCING_ACCOUNT_GAIA)
}

fn syncing_gaia() -> GaiaId {
    GaiaId::new(SYNCING_ACCOUNT_GAIA.to_owned())
}

/// The observer that records the notifications of the client, as the strict
/// mock `MockTrustedVaultClientObserver` does.
#[derive(Default)]
struct RecordingObserver {
    keys_changed: RefCell<Vec<Option<TrustedVaultUserActionTriggerForUma>>>,
    recoverability_changed: Cell<u32>,
}

impl TrustedVaultClientObserver for RecordingObserver {
    fn on_trusted_vault_keys_changed(&self, trigger: Option<TrustedVaultUserActionTriggerForUma>) {
        self.keys_changed.borrow_mut().push(trigger);
    }

    fn on_trusted_vault_recoverability_changed(&self) {
        self.recoverability_changed
            .set(self.recoverability_changed.get() + 1);
    }
}

/// `SyncServiceCryptoTest`: the objects of the fixture, which the tests use.
struct Fixture {
    task_queue: TaskQueue,
    histograms: Histograms,
    clock: TestClock,
    delegate: Rc<MockDelegate>,
    client: FakeClient,
    engine: Rc<RefCell<FakeEngine>>,
    crypto: Rc<SyncServiceCrypto<FakeEngine>>,
}

impl Fixture {
    fn new() -> Self {
        let task_queue = TaskQueue::default();
        let histograms = Histograms::default();
        let clock = TestClock::default();
        let delegate = Rc::new(MockDelegate::default());
        let client = FakeClient::new();
        client.store_keys_on_server(&syncing_gaia(), &initial_trusted_vault_keys());
        let crypto = SyncServiceCrypto::new(
            Rc::clone(&delegate) as Rc<dyn Delegate>,
            client.as_client(),
            Rc::new(task_queue.clone()),
            histograms.clone(),
            Rc::new(clock.clone()),
        );
        crypto.set_encryptor(test_encryptor());
        let engine = Rc::new(RefCell::new(FakeEngine::default()));
        engine.borrow_mut().set_crypto(&crypto);
        Self {
            task_queue,
            histograms,
            clock,
            delegate,
            client,
            engine,
            crypto,
        }
    }

    fn set_sync_engine(&self, account: &CoreAccountInfo) {
        self.crypto
            .set_sync_engine(account, Rc::clone(&self.engine));
    }

    fn histogram_tester(&self) -> HistogramTester {
        HistogramTester::new(&self.histograms)
    }

    fn delegate_counts(&self) -> DelegateCounts {
        self.delegate.counts()
    }

    /// `VerifyAndClearExpectations` of the delegate: the calls since `mark` are
    /// the `expected` ones. Returns the new mark.
    fn verify_delegate(&self, mark: &DelegateCounts, expected: &[(Call, u32)]) -> DelegateCounts {
        let delta = self.delegate.counts().since(mark);
        for (call, count) in expected {
            assert_eq!(call.count(&delta), *count, "the calls of {call:?}");
        }
        self.delegate.counts()
    }

    /// The `add_trusted_vault_decryption_keys` calls, counted.
    fn add_keys_call_count(&self) -> usize {
        self.engine
            .borrow()
            .add_trusted_vault_decryption_keys_calls()
            .len()
    }

    /// Runs the callback that the engine kept from its oldest
    /// `AddTrustedVaultDecryptionKeys` call.
    fn run_pending_add_keys_done(&self) {
        let done = self
            .engine
            .borrow_mut()
            .take_pending_add_keys_done()
            .expect("the engine has a pending AddTrustedVaultDecryptionKeys");
        done();
    }

    /// Runs the callback that the engine kept from its oldest
    /// `SetTrustedVaultEncryptionPassphrase` call.
    fn run_pending_set_tv_passphrase_done(&self, success: bool) {
        let done = self
            .engine
            .borrow_mut()
            .take_pending_set_tv_passphrase_done()
            .expect("the engine has a pending SetTrustedVaultEncryptionPassphrase");
        done(success);
    }

    fn set_add_keys_behavior(&self, behavior: AddKeysBehavior) {
        self.engine.borrow_mut().set_add_keys_behavior(behavior);
    }

    fn set_status_migration_time(&self, time: chromium_base::time::Time) {
        self.engine
            .borrow_mut()
            .status_mut()
            .trusted_vault_debug_info
            .migration_time = Some(time_to_proto_time(time));
    }
}

#[test]
fn should_require_no_user_action() {
    let f = Fixture::new();
    f.set_sync_engine(&CoreAccountInfo::default());
    assert!(!f.crypto.is_passphrase_required());
    assert!(!f.crypto.is_trusted_vault_key_required());
    assert!(f.crypto.is_trusted_vault_key_required_state_known());
    assert!(!f.crypto.is_trusted_vault_recoverability_degraded());
}

#[test]
fn should_set_up_new_custom_passphrase() {
    let f = Fixture::new();
    f.set_sync_engine(&CoreAccountInfo::default());
    assert!(!f.crypto.is_passphrase_required());
    assert!(!f.crypto.is_encrypt_everything_enabled());
    assert_ne!(
        f.crypto.get_passphrase_type(),
        Some(PassphraseType::CustomPassphrase)
    );

    f.crypto.set_encryption_passphrase(TEST_PASSPHRASE);
    assert_eq!(
        f.engine.borrow().set_encryption_passphrase_calls(),
        [TEST_PASSPHRASE]
    );

    // Mimic completion of the procedure in the sync engine.
    f.crypto
        .on_passphrase_type_changed(PassphraseType::CustomPassphrase, f.clock.now());
    // The current implementation notifies observers again upon
    // on_encrypted_types_changed(). This may change in the future.
    f.crypto
        .on_encrypted_types_changed(encryptable_user_types(), true);
    f.crypto
        .on_passphrase_accepted(&CustomPassphraseBootstrapToken::create_fake_for_testing(1));

    assert!(!f.crypto.is_passphrase_required());
    assert!(f.crypto.is_encrypt_everything_enabled());
    assert_eq!(
        f.crypto.get_passphrase_type(),
        Some(PassphraseType::CustomPassphrase)
    );
    let counts = f.delegate_counts();
    assert_eq!(counts.set_encryption_bootstrap_token, 1);
    assert_eq!(counts.crypto_state_changed, 2);
    assert_eq!(counts.reconfigure_data_types_due_to_crypto, 1);
}

#[test]
fn should_expose_passphrase_required() {
    let f = Fixture::new();
    f.set_sync_engine(&CoreAccountInfo::default());
    assert!(!f.crypto.is_passphrase_required());
    assert_eq!(f.client.fetch_count(), 0);

    // Mimic the engine determining that a passphrase is required.
    let mark = f.delegate_counts();
    f.crypto.on_passphrase_required(create_verifier(
        &pbkdf2(),
        make_encrypted_data(TEST_PASSPHRASE, &pbkdf2()),
    ));
    assert!(f.crypto.is_passphrase_required());
    let mark = f.verify_delegate(&mark, &[(Call::Reconfigure, 1)]);

    // Entering the wrong passphrase should be rejected.
    assert!(!f.crypto.set_decryption_passphrase("wrongpassphrase"));
    assert!(f.crypto.is_passphrase_required());
    assert!(f
        .engine
        .borrow()
        .set_decryption_passphrase_calls()
        .is_empty());
    let mark = f.verify_delegate(&mark, &[(Call::Reconfigure, 0)]);

    // Entering the correct passphrase should be accepted.
    f.engine.borrow_mut().set_accept_decryption_passphrase(true);
    // The current implementation issues two reconfigurations: one immediately
    // after checking the passphrase in the UI thread and a second time later
    // when the engine confirms with OnPassphraseAccepted().
    assert!(f.crypto.set_decryption_passphrase(TEST_PASSPHRASE));
    assert!(!f.crypto.is_passphrase_required());
    assert_eq!(
        f.engine.borrow().set_decryption_passphrase_calls(),
        [TEST_PASSPHRASE]
    );
    f.verify_delegate(
        &mark,
        &[(Call::Reconfigure, 2), (Call::SetBootstrapToken, 1)],
    );
}

#[test]
fn should_handle_keystore_keys_required() {
    let f = Fixture::new();
    f.set_sync_engine(&CoreAccountInfo::default());
    assert!(!f.crypto.is_passphrase_required());
    assert!(!f.crypto.has_crypto_error());

    // Mimic the engine determining that keystore keys are required.
    let mark = f.delegate_counts();
    f.crypto.on_keystore_keys_required();
    assert!(!f.crypto.is_passphrase_required());
    assert!(f.crypto.has_crypto_error());
    let mark = f.verify_delegate(&mark, &[(Call::Reconfigure, 1)]);

    // Mimic the engine confirming that keystore keys are accepted.
    f.crypto.on_keystore_keys_accepted();
    assert!(!f.crypto.is_passphrase_required());
    assert!(!f.crypto.has_crypto_error());
    f.verify_delegate(&mark, &[(Call::Reconfigure, 1)]);
}

#[test]
fn should_handle_keystore_keys_accepted_after_passphrase_required() {
    let f = Fixture::new();
    f.set_sync_engine(&CoreAccountInfo::default());
    assert!(!f.crypto.is_passphrase_required());
    assert!(!f.crypto.has_crypto_error());

    // Mimic the engine determining that a passphrase is required (half-migrated
    // keystore state).
    f.crypto
        .on_passphrase_required(create_verifier(&pbkdf2(), EncryptedData::default()));
    assert!(f.crypto.is_passphrase_required());
    assert!(f.crypto.has_crypto_error());
    assert_eq!(f.delegate_counts().reconfigure_data_types_due_to_crypto, 1);

    // Mimic the engine confirming that keystore keys are accepted (resolving the
    // encryption). This shouldn't happen in real scenarios where the user was
    // actually in a half-migrated state, but it is technically reachable so it
    // is reasonable to expect that the crypto error would be resolved in this
    // case too.
    f.crypto.on_keystore_keys_accepted();
    assert!(!f.crypto.is_passphrase_required());
    assert!(!f.crypto.has_crypto_error());
    assert_eq!(f.delegate_counts().reconfigure_data_types_due_to_crypto, 2);
}

// Regression test for crbug.com/1306831.
#[test]
fn should_store_bootstrap_token_before_reconfiguring_data_types() {
    let f = Fixture::new();
    f.set_sync_engine(&CoreAccountInfo::default());
    assert!(!f.crypto.is_passphrase_required());

    f.crypto.on_passphrase_required(create_verifier(
        &pbkdf2(),
        make_encrypted_data(TEST_PASSPHRASE, &pbkdf2()),
    ));
    assert!(f.crypto.is_passphrase_required());
    f.delegate.take_events();

    // Entering the correct passphrase should be accepted.
    f.engine.borrow_mut().set_accept_decryption_passphrase(true);
    // Order of SetEncryptionBootstrapToken() and
    // ReconfigureDataTypesDueToCrypto() (assuming passphrase is not required
    // upon reconfiguration) is important as clients rely on this to detect
    // whether GetExplicitPassphraseDecryptionNigoriKey() can be called.
    assert!(f.crypto.set_decryption_passphrase(TEST_PASSPHRASE));
    assert_eq!(
        f.delegate.take_events(),
        [
            "SetEncryptionBootstrapToken",
            "ReconfigureDataTypesDueToCrypto",
            "ReconfigureDataTypesDueToCrypto",
        ]
    );
}

#[test]
fn should_setup_decryption_with_bootstrap_token() {
    let f = Fixture::new();
    f.set_sync_engine(&CoreAccountInfo::default());
    assert!(!f.crypto.is_passphrase_required());

    // Mimic passphrase stored in bootstrap token.
    f.delegate
        .set_bootstrap_token(create_bootstrap_token(TEST_PASSPHRASE, &pbkdf2()));

    // Mimic the engine determining that a passphrase is required. Decryption
    // is set with the bootstrap token, without waiting till the user enters the
    // passphrase.
    f.crypto.on_passphrase_required(create_verifier(
        &pbkdf2(),
        make_encrypted_data(TEST_PASSPHRASE, &pbkdf2()),
    ));
    // The passphrase-required state should have been automatically resolved via
    // the bootstrap token.
    assert!(!f.crypto.is_passphrase_required());
    assert_eq!(f.engine.borrow().set_decryption_bootstrap_token_calls(), 1);
    assert_eq!(f.delegate_counts().set_encryption_bootstrap_token, 1);
}

#[test]
fn should_setup_decryption_with_bootstrap_token_upon_engine_initialization() {
    let f = Fixture::new();
    assert!(!f.crypto.is_passphrase_required());

    // Mimic passphrase stored in bootstrap token.
    f.delegate
        .set_bootstrap_token(create_bootstrap_token(TEST_PASSPHRASE, &pbkdf2()));

    // Mimic the engine determining that a passphrase is required. Note that
    // `crypto_` isn't yet aware of engine initialization - this is a legitimate
    // scenario.
    f.crypto.on_passphrase_required(create_verifier(
        &pbkdf2(),
        make_encrypted_data(TEST_PASSPHRASE, &pbkdf2()),
    ));
    assert!(f.crypto.is_passphrase_required());
    assert_eq!(f.engine.borrow().set_decryption_bootstrap_token_calls(), 0);

    // Mimic completion of engine initialization, now decryption key from
    // bootstrap token should be populated to the engine.
    f.set_sync_engine(&CoreAccountInfo::default());
    assert_eq!(f.engine.borrow().set_decryption_bootstrap_token_calls(), 1);
    assert!(!f.crypto.is_passphrase_required());
}

#[test]
fn should_ignore_not_matching_bootstrap_token() {
    let f = Fixture::new();
    f.set_sync_engine(&CoreAccountInfo::default());
    assert!(!f.crypto.is_passphrase_required());

    f.delegate
        .set_bootstrap_token(create_bootstrap_token("wrongpassphrase", &pbkdf2()));

    // Mimic the engine determining that a passphrase is required. There should
    // be no attempt to populate the wrong key to the engine.
    let mark = f.delegate_counts();
    f.crypto.on_passphrase_required(create_verifier(
        &pbkdf2(),
        make_encrypted_data(TEST_PASSPHRASE, &pbkdf2()),
    ));
    assert!(f.crypto.is_passphrase_required());
    assert_eq!(f.engine.borrow().set_decryption_bootstrap_token_calls(), 0);
    assert!(f
        .engine
        .borrow()
        .set_decryption_passphrase_calls()
        .is_empty());
    let mark = f.verify_delegate(&mark, &[(Call::Reconfigure, 1)]);

    // Entering the correct passphrase should be accepted.
    f.engine.borrow_mut().set_accept_decryption_passphrase(true);
    assert!(f.crypto.set_decryption_passphrase(TEST_PASSPHRASE));
    assert!(!f.crypto.is_passphrase_required());
    f.verify_delegate(
        &mark,
        &[(Call::Reconfigure, 2), (Call::SetBootstrapToken, 1)],
    );
}

#[test]
fn should_ignore_corrupted_bootstrap_token() {
    let f = Fixture::new();
    f.set_sync_engine(&CoreAccountInfo::default());
    assert!(!f.crypto.is_passphrase_required());

    f.delegate
        .set_bootstrap_token(CustomPassphraseBootstrapToken::default());

    // Mimic the engine determining that a passphrase is required. There should
    // be no attempt to populate the wrong key to the engine.
    let mark = f.delegate_counts();
    f.crypto.on_passphrase_required(create_verifier(
        &pbkdf2(),
        make_encrypted_data(TEST_PASSPHRASE, &pbkdf2()),
    ));
    assert!(f.crypto.is_passphrase_required());
    assert_eq!(f.engine.borrow().set_decryption_bootstrap_token_calls(), 0);
    assert!(f
        .engine
        .borrow()
        .set_decryption_passphrase_calls()
        .is_empty());
    let mark = f.verify_delegate(&mark, &[(Call::Reconfigure, 1)]);

    // Entering the correct passphrase should be accepted.
    f.engine.borrow_mut().set_accept_decryption_passphrase(true);
    assert!(f.crypto.set_decryption_passphrase(TEST_PASSPHRASE));
    assert!(!f.crypto.is_passphrase_required());
    f.verify_delegate(
        &mark,
        &[(Call::Reconfigure, 2), (Call::SetBootstrapToken, 1)],
    );
}

#[test]
fn should_read_valid_trusted_vault_keys_from_client_before_initialization() {
    let f = Fixture::new();
    // Cache the initial keys into the client prior to engine initialization.
    f.client.mimic_key_retrieval_by_user(&syncing_gaia(), None);

    let mark = f.delegate_counts();
    assert!(!f.crypto.is_trusted_vault_key_required());

    // OnTrustedVaultKeyRequired() called during initialization of the sync
    // engine (i.e. before SetSyncEngine()).
    f.crypto.on_trusted_vault_key_required();

    // Trusted vault keys should be fetched only after the engine initialization
    // is completed.
    assert_eq!(f.client.fetch_count(), 0);
    f.set_sync_engine(&syncing_account());

    // While there is an ongoing fetch, there should be no user action required.
    assert_eq!(f.client.fetch_count(), 1);
    assert!(!f.crypto.is_trusted_vault_key_required());

    assert!(f.client.complete_all_pending_requests());
    assert_eq!(
        f.engine.borrow().add_trusted_vault_decryption_keys_calls(),
        [initial_trusted_vault_keys()]
    );
    assert_eq!(f.engine.borrow().pending_add_keys_done_count(), 1);
    assert!(!f.crypto.is_trusted_vault_key_required());

    // Mimic completion of the engine.
    f.crypto.on_trusted_vault_key_accepted();
    f.run_pending_add_keys_done();
    assert!(!f.crypto.is_trusted_vault_key_required());
    assert_eq!(f.client.fetch_count(), 1);
    assert_eq!(f.client.keys_marked_as_stale_count(), 0);
    assert_eq!(f.client.server_request_count(), 0);
    f.verify_delegate(&mark, &[(Call::Reconfigure, 1)]);
}

#[test]
fn should_record_trusted_vault_add_keys_successfully_histogram() {
    let new_keys = vec![vec![2, 3, 4, 5]];
    let f = Fixture::new();
    let histogram_tester = f.histogram_tester();

    // Cache the initial keys into the client prior to engine initialization. The
    // initial keys do not match the Nigori keys, so the engine continues to
    // think trusted vault keys are required until `new_keys` are provided.
    f.client.mimic_key_retrieval_by_user(&syncing_gaia(), None);

    // The engine replies with OnTrustedVaultKeyAccepted() only if `new_keys`
    // are provided.
    f.set_add_keys_behavior(AddKeysBehavior::AcceptIfEqual(new_keys.clone()));

    // Mimic initialization of the engine where trusted vault keys are needed and
    // the initial keys are fetched, which are insufficient, and hence
    // IsTrustedVaultKeyRequired() is exposed.
    f.set_sync_engine(&syncing_account());
    f.crypto.on_trusted_vault_key_required();
    // Note that this initial attempt involves two fetches, where both return the
    // initial keys.
    assert!(f.client.complete_all_pending_requests());
    assert!(f.client.complete_all_pending_requests());
    assert!(f.crypto.is_trusted_vault_key_required());

    // Mimic server-side key reset and a new retrieval with a user action trigger.
    f.client.store_keys_on_server(&syncing_gaia(), &new_keys);
    f.client.mimic_key_retrieval_by_user(
        &syncing_gaia(),
        Some(TrustedVaultUserActionTriggerForUma::Settings),
    );

    assert!(f.client.complete_all_pending_requests());

    // Now, the relevant histogram for the specified trigger should have been
    // emitted.
    histogram_tester.expect_unique_sample(
        "Sync.TrustedVaultAddKeysSuccessfully",
        TrustedVaultUserActionTriggerForUma::Settings as i64,
        1,
    );
}

#[test]
fn should_read_valid_trusted_vault_keys_from_client_after_initialization() {
    let f = Fixture::new();
    // Cache the initial keys into the client prior to engine initialization.
    f.client.mimic_key_retrieval_by_user(&syncing_gaia(), None);

    let mark = f.delegate_counts();
    assert!(!f.crypto.is_trusted_vault_key_required());

    // Mimic the initialization of the sync engine, without trusted vault keys
    // being required.
    f.set_sync_engine(&syncing_account());
    assert_eq!(f.client.fetch_count(), 0);

    // Later on, mimic trusted vault keys being required (e.g. remote Nigori
    // update), which should trigger a fetch.
    f.crypto.on_trusted_vault_key_required();
    assert_eq!(f.client.fetch_count(), 1);

    // While there is an ongoing fetch, there should be no user action required.
    assert!(!f.crypto.is_trusted_vault_key_required());

    // Mimic completion of the fetch.
    assert!(f.client.complete_all_pending_requests());
    assert_eq!(
        f.engine.borrow().add_trusted_vault_decryption_keys_calls(),
        [initial_trusted_vault_keys()]
    );
    assert_eq!(f.engine.borrow().pending_add_keys_done_count(), 1);
    assert!(!f.crypto.is_trusted_vault_key_required());

    // Mimic completion of the engine.
    f.crypto.on_trusted_vault_key_accepted();
    f.run_pending_add_keys_done();
    assert!(!f.crypto.is_trusted_vault_key_required());
    assert_eq!(f.client.fetch_count(), 1);
    assert_eq!(f.client.keys_marked_as_stale_count(), 0);
    assert_eq!(f.client.server_request_count(), 0);
    f.verify_delegate(&mark, &[(Call::Reconfigure, 1)]);
}

#[test]
fn should_read_no_trusted_vault_keys_from_client_after_initialization() {
    let f = Fixture::new();
    let mark = f.delegate_counts();
    assert!(!f.crypto.is_trusted_vault_key_required());

    // Mimic the initialization of the sync engine, without trusted vault keys
    // being required. The client has no keys.
    f.set_sync_engine(&syncing_account());
    assert_eq!(f.client.fetch_count(), 0);
    assert_eq!(f.client.server_request_count(), 0);

    // Later on, mimic trusted vault keys being required (e.g. remote Nigori
    // update), which should trigger a fetch.
    f.crypto.on_trusted_vault_key_required();
    assert_eq!(f.client.fetch_count(), 1);

    // While there is an ongoing fetch, there should be no user action required.
    assert!(!f.crypto.is_trusted_vault_key_required());

    // Mimic completion of the fetch, which should lead to a reconfiguration.
    assert!(f.client.complete_all_pending_requests());
    assert!(f.crypto.is_trusted_vault_key_required());
    assert_eq!(f.client.fetch_count(), 1);
    assert_eq!(f.client.server_request_count(), 0);
    assert_eq!(f.client.keys_marked_as_stale_count(), 0);
    f.verify_delegate(&mark, &[(Call::Reconfigure, 1)]);
    assert!(f
        .engine
        .borrow()
        .add_trusted_vault_decryption_keys_calls()
        .is_empty());
}

#[test]
fn should_read_invalid_trusted_vault_keys_from_client() {
    let f = Fixture::new();
    // Cache the initial keys into the client prior to engine initialization. The
    // initial keys do not match the Nigori keys, so the engine continues to
    // think trusted vault keys are required.
    f.client.mimic_key_retrieval_by_user(&syncing_gaia(), None);
    // The engine keeps the callback of AddTrustedVaultDecryptionKeys.
    f.set_add_keys_behavior(AddKeysBehavior::Stash);
    assert!(!f.crypto.is_trusted_vault_key_required());

    // Mimic the initialization of the sync engine, without trusted vault keys
    // being required.
    f.set_sync_engine(&syncing_account());
    assert_eq!(f.client.fetch_count(), 0);
    assert_eq!(f.client.server_request_count(), 0);

    // Later on, mimic trusted vault keys being required (e.g. remote Nigori
    // update), which should trigger a fetch.
    f.crypto.on_trusted_vault_key_required();
    assert_eq!(f.client.fetch_count(), 1);

    // While there is an ongoing fetch, there should be no user action required.
    assert!(!f.crypto.is_trusted_vault_key_required());

    // Mimic completion of the client.
    assert!(f.client.complete_all_pending_requests());
    assert_eq!(f.add_keys_call_count(), 1);
    assert_eq!(
        f.engine.borrow().add_trusted_vault_decryption_keys_calls(),
        [initial_trusted_vault_keys()]
    );
    assert_eq!(f.engine.borrow().pending_add_keys_done_count(), 1);
    assert!(!f.crypto.is_trusted_vault_key_required());

    // Mimic completion of the engine, without OnTrustedVaultKeyAccepted().
    f.run_pending_add_keys_done();

    // The keys should be marked as stale, and a second fetch attempt started.
    assert!(!f.crypto.is_trusted_vault_key_required());
    assert_eq!(f.client.keys_marked_as_stale_count(), 1);
    assert_eq!(f.client.fetch_count(), 2);

    // Mimic completion of the client for the second pass.
    assert!(f.client.complete_all_pending_requests());
    assert_eq!(f.add_keys_call_count(), 2);
    assert_eq!(
        f.engine.borrow().add_trusted_vault_decryption_keys_calls()[1],
        initial_trusted_vault_keys()
    );
    assert_eq!(f.engine.borrow().pending_add_keys_done_count(), 1);

    // Mimic completion of the engine, without OnTrustedVaultKeyAccepted(), for
    // the second pass.
    let mark = f.delegate_counts();
    f.run_pending_add_keys_done();

    assert!(f.crypto.is_trusted_vault_key_required());
    assert_eq!(f.client.keys_marked_as_stale_count(), 2);
    assert_eq!(f.client.fetch_count(), 2);
    f.verify_delegate(&mark, &[(Call::Reconfigure, 1)]);
}

// Similar to ShouldReadInvalidTrustedVaultKeysFromClient but in this case the
// client is able to follow a key rotation as part of the second fetch attempt.
#[test]
fn should_follow_key_rotation_due_to_second_fetch() {
    let rotated_keys = vec![vec![0, 1, 2, 3, 4], vec![2, 3, 4, 5]];

    let f = Fixture::new();
    // Cache the initial keys into the client prior to engine initialization. The
    // initial keys do not match the Nigori keys, so the engine continues to
    // think trusted vault keys are required until `rotated_keys` are provided.
    f.client.mimic_key_retrieval_by_user(&syncing_gaia(), None);

    // Mimic server-side key rotation, in a way that the rotated keys are a
    // continuation of the initial keys, so the client can follow it silently.
    f.client
        .store_keys_on_server(&syncing_gaia(), &rotated_keys);

    // The engine replies with OnTrustedVaultKeyAccepted() only if
    // `rotated_keys` are provided.
    f.set_add_keys_behavior(AddKeysBehavior::AcceptIfEqual(rotated_keys.clone()));

    // Mimic initialization of the engine where trusted vault keys are needed and
    // the initial keys are fetched as part of the first fetch.
    f.set_sync_engine(&syncing_account());
    f.crypto.on_trusted_vault_key_required();
    assert_eq!(f.client.fetch_count(), 1);

    // While there is an ongoing fetch (first attempt), there should be no user
    // action required.
    assert!(!f.crypto.is_trusted_vault_key_required());

    // The keys fetched in the first attempt are insufficient and should be
    // marked as stale. In addition, a second fetch should be triggered.
    assert!(f.client.complete_all_pending_requests());
    assert_eq!(f.client.keys_marked_as_stale_count(), 1);
    assert_eq!(f.client.fetch_count(), 2);

    // While there is an ongoing fetch (second attempt), there should be no user
    // action required.
    assert!(!f.crypto.is_trusted_vault_key_required());

    // Because `rotated_keys` is a continuation of the initial keys, the server
    // delivers the new keys to the client, which notifies its observers.
    let observer = Rc::new(RecordingObserver::default());
    let observer_dyn: Rc<dyn TrustedVaultClientObserver> = observer.clone();
    f.client.add_observer(&observer_dyn);
    let mark = f.delegate_counts();
    assert!(f.client.complete_all_pending_requests());
    assert_eq!(*observer.keys_changed.borrow(), [None]);
    assert_eq!(observer.recoverability_changed.get(), 0);
    f.client.remove_observer(&observer_dyn);
    assert!(!f.crypto.is_trusted_vault_key_required());
    assert_eq!(f.client.keys_marked_as_stale_count(), 1);
    f.verify_delegate(&mark, &[(Call::Reconfigure, 1)]);
}

// The vault initially has no valid keys, leading to IsTrustedVaultKeyRequired().
// Later, the vault gets populated with the keys, which should trigger a fetch
// and eventually resolve the encryption issue.
#[test]
fn should_refetch_trusted_vault_keys_when_change_observed() {
    let new_keys = vec![vec![2, 3, 4, 5]];

    let f = Fixture::new();
    // Cache the initial keys into the client prior to engine initialization. The
    // initial keys do not match the Nigori keys, so the engine continues to
    // think trusted vault keys are required until `new_keys` are provided.
    f.client.mimic_key_retrieval_by_user(&syncing_gaia(), None);

    // The engine replies with OnTrustedVaultKeyAccepted() only if `new_keys` are
    // provided.
    f.set_add_keys_behavior(AddKeysBehavior::AcceptIfEqual(new_keys.clone()));

    // Mimic initialization of the engine where trusted vault keys are needed and
    // the initial keys are fetched, which are insufficient, and hence
    // IsTrustedVaultKeyRequired() is exposed.
    f.set_sync_engine(&syncing_account());
    f.crypto.on_trusted_vault_key_required();
    assert_eq!(f.client.fetch_count(), 1);
    assert!(f.client.complete_all_pending_requests());
    // Note that this initial attempt involves two fetches, where both return the
    // initial keys.
    assert_eq!(f.client.keys_marked_as_stale_count(), 1);
    assert_eq!(f.client.fetch_count(), 2);
    assert!(f.client.complete_all_pending_requests());
    assert_eq!(f.client.keys_marked_as_stale_count(), 2);
    assert!(f.crypto.is_trusted_vault_key_required());

    // Mimic server-side key reset and a new retrieval.
    f.client.store_keys_on_server(&syncing_gaia(), &new_keys);
    f.client.mimic_key_retrieval_by_user(&syncing_gaia(), None);

    // Key retrieval should have initiated a third fetch.
    assert_eq!(f.client.fetch_count(), 3);
    let mark = f.delegate_counts();
    assert!(f.client.complete_all_pending_requests());
    assert!(!f.crypto.is_trusted_vault_key_required());
    assert_eq!(f.client.keys_marked_as_stale_count(), 2);
    f.verify_delegate(&mark, &[(Call::Reconfigure, 1)]);
}

// Same as above but the new keys become available during an ongoing
// FetchKeys() request.
#[test]
fn should_defer_trusted_vault_key_fetching_when_change_observed_while_ongoing_fetch() {
    let new_keys = vec![vec![2, 3, 4, 5]];

    let f = Fixture::new();
    // Cache the initial keys into the client prior to engine initialization. The
    // initial keys do not match the Nigori keys, so the engine continues to
    // think trusted vault keys are required until `new_keys` are provided.
    f.client.mimic_key_retrieval_by_user(&syncing_gaia(), None);

    // The engine replies with OnTrustedVaultKeyAccepted() only if `new_keys` are
    // provided.
    f.set_add_keys_behavior(AddKeysBehavior::AcceptIfEqual(new_keys.clone()));

    // Mimic initialization of the engine where trusted vault keys are needed and
    // the initial keys are in the process of being fetched.
    f.set_sync_engine(&syncing_account());
    f.crypto.on_trusted_vault_key_required();
    assert_eq!(f.client.fetch_count(), 1);
    assert!(!f.crypto.is_trusted_vault_key_required());

    // While there is an ongoing fetch, mimic server-side key reset and a new
    // retrieval.
    f.client.store_keys_on_server(&syncing_gaia(), &new_keys);
    f.client.mimic_key_retrieval_by_user(&syncing_gaia(), None);

    // Because there's already an ongoing fetch, a second one should not have been
    // triggered yet and should be deferred instead.
    assert_eq!(f.client.fetch_count(), 1);

    // As soon as the first fetch completes, the second one (deferred) should be
    // started.
    assert!(f.client.complete_all_pending_requests());
    assert_eq!(f.client.fetch_count(), 2);
    assert!(!f.crypto.is_trusted_vault_key_required());

    // The completion of the second fetch should resolve the encryption issue.
    let mark = f.delegate_counts();
    assert!(f.client.complete_all_pending_requests());
    assert_eq!(f.client.fetch_count(), 2);
    assert!(!f.crypto.is_trusted_vault_key_required());
    f.verify_delegate(&mark, &[(Call::Reconfigure, 1)]);
}

// The engine gets initialized and the vault initially has insufficient keys,
// leading to IsTrustedVaultKeyRequired(). Later, keys are added to the vault
// *twice*, where the later event should be handled as a deferred fetch.
#[test]
fn should_defer_trusted_vault_key_fetching_when_change_observed_while_ongoing_refetch() {
    let latest_keys = vec![vec![2, 2, 2, 2, 2]];

    let f = Fixture::new();
    // The engine replies with OnTrustedVaultKeyAccepted() only if `latest_keys`
    // are provided.
    f.set_add_keys_behavior(AddKeysBehavior::AcceptIfEqual(latest_keys.clone()));

    // Mimic initialization of the engine where trusted vault keys are needed and
    // no keys are fetched from the client, hence IsTrustedVaultKeyRequired() is
    // exposed.
    f.set_sync_engine(&syncing_account());
    f.crypto.on_trusted_vault_key_required();
    assert_eq!(f.client.fetch_count(), 1);
    assert!(f.client.complete_all_pending_requests());
    assert_eq!(f.client.fetch_count(), 1);
    assert_eq!(f.client.keys_marked_as_stale_count(), 0);
    assert!(f.crypto.is_trusted_vault_key_required());

    // Mimic retrieval of keys, leading to a second fetch that returns the initial
    // keys, which are insufficient and should be marked as stale as soon as the
    // fetch completes (later below).
    f.client.mimic_key_retrieval_by_user(&syncing_gaia(), None);
    assert_eq!(f.client.fetch_count(), 2);

    // While the second fetch is ongoing, mimic additional keys being retrieved.
    // Because there's already an ongoing fetch, a third one should not have been
    // triggered yet and should be deferred instead.
    f.client.store_keys_on_server(&syncing_gaia(), &latest_keys);
    f.client.mimic_key_retrieval_by_user(&syncing_gaia(), None);
    assert_eq!(f.client.fetch_count(), 2);

    // As soon as the second fetch completes, the keys should be marked as stale
    // and a third fetch attempt triggered.
    assert!(f.client.complete_all_pending_requests());
    assert_eq!(f.client.keys_marked_as_stale_count(), 1);
    assert_eq!(f.client.fetch_count(), 3);

    // As soon as the third fetch completes, the deferred one is not started.
    assert!(f.client.complete_all_pending_requests());
    assert_eq!(f.client.fetch_count(), 3);
}

#[test]
fn should_not_get_recoverability_if_keystore_passphrase_used() {
    let f = Fixture::new();
    f.client.set_is_recovery_method_required(true);
    f.crypto
        .on_passphrase_type_changed(PassphraseType::KeystorePassphrase, f.clock.now());
    f.set_sync_engine(&CoreAccountInfo::default());
    assert_eq!(
        f.crypto.get_passphrase_type(),
        Some(PassphraseType::KeystorePassphrase)
    );
    assert!(f.crypto.is_trusted_vault_key_required_state_known());
    assert!(!f.crypto.is_trusted_vault_key_required());

    assert_eq!(f.client.get_is_recoverablity_degraded_call_count(), 0);
    assert!(!f.crypto.is_trusted_vault_recoverability_degraded());
}

#[test]
fn should_not_report_degraded_recoverability_upon_initialization() {
    let f = Fixture::new();
    let histogram_tester = f.histogram_tester();
    f.crypto
        .on_passphrase_type_changed(PassphraseType::TrustedVaultPassphrase, f.clock.now());
    f.set_sync_engine(&CoreAccountInfo::default());
    assert!(f.client.complete_all_pending_requests());
    assert_eq!(
        f.crypto.get_passphrase_type(),
        Some(PassphraseType::TrustedVaultPassphrase)
    );
    assert!(f.crypto.is_trusted_vault_key_required_state_known());
    assert!(!f.crypto.is_trusted_vault_key_required());

    assert!(!f.crypto.is_trusted_vault_recoverability_degraded());
    histogram_tester.expect_unique_sample("Sync.TrustedVaultRecoverabilityDegradedOnStartup", 0, 1);
}

#[test]
fn should_report_degraded_recoverability_upon_initialization() {
    let f = Fixture::new();
    // Use a very recent migration time to verify all histograms.
    f.set_status_migration_time(f.clock.now() - TimeDelta::from_secs_f64(3600.0));

    let histogram_tester = f.histogram_tester();
    f.client.set_is_recovery_method_required(true);
    f.crypto
        .on_passphrase_type_changed(PassphraseType::TrustedVaultPassphrase, f.clock.now());
    f.set_sync_engine(&CoreAccountInfo::default());
    assert!(f.client.complete_all_pending_requests());
    assert_eq!(
        f.crypto.get_passphrase_type(),
        Some(PassphraseType::TrustedVaultPassphrase)
    );
    assert!(f.crypto.is_trusted_vault_key_required_state_known());
    assert!(!f.crypto.is_trusted_vault_key_required());

    assert!(f.crypto.is_trusted_vault_recoverability_degraded());
    histogram_tester.expect_unique_sample("Sync.TrustedVaultRecoverabilityDegradedOnStartup", 1, 1);
    histogram_tester.expect_unique_sample(
        "Sync.TrustedVaultRecoverabilityDegradedOnStartup.MigratedLast28Days",
        1,
        1,
    );
    histogram_tester.expect_unique_sample(
        "Sync.TrustedVaultRecoverabilityDegradedOnStartup.MigratedLast7Days",
        1,
        1,
    );
    histogram_tester.expect_unique_sample(
        "Sync.TrustedVaultRecoverabilityDegradedOnStartup.MigratedLast3Days",
        1,
        1,
    );
    histogram_tester.expect_unique_sample(
        "Sync.TrustedVaultRecoverabilityDegradedOnStartup.MigratedLastDay",
        1,
        1,
    );
}

#[test]
fn should_report_degraded_recoverability_upon_change() {
    let f = Fixture::new();
    let histogram_tester = f.histogram_tester();
    f.crypto
        .on_passphrase_type_changed(PassphraseType::TrustedVaultPassphrase, f.clock.now());
    f.set_sync_engine(&CoreAccountInfo::default());
    assert!(f.client.complete_all_pending_requests());
    assert_eq!(
        f.crypto.get_passphrase_type(),
        Some(PassphraseType::TrustedVaultPassphrase)
    );
    assert!(f.crypto.is_trusted_vault_key_required_state_known());
    assert!(!f.crypto.is_trusted_vault_key_required());
    assert!(!f.crypto.is_trusted_vault_recoverability_degraded());

    // Changing the state notifies observers and should lead to a change in
    // IsTrustedVaultRecoverabilityDegraded().
    let mark = f.delegate_counts();
    f.client.set_is_recovery_method_required(true);
    assert!(f.client.complete_all_pending_requests());
    assert!(f.crypto.is_trusted_vault_recoverability_degraded());
    f.verify_delegate(&mark, &[(Call::CryptoStateChanged, 1)]);

    // For UMA purposes, only the initial value counts (false).
    histogram_tester.expect_unique_sample("Sync.TrustedVaultRecoverabilityDegradedOnStartup", 0, 1);
}

#[test]
fn should_stop_reporting_degraded_recoverability_upon_change() {
    let f = Fixture::new();
    let histogram_tester = f.histogram_tester();
    f.client.set_is_recovery_method_required(true);
    f.crypto
        .on_passphrase_type_changed(PassphraseType::TrustedVaultPassphrase, f.clock.now());
    f.set_sync_engine(&CoreAccountInfo::default());
    assert!(f.client.complete_all_pending_requests());
    assert_eq!(
        f.crypto.get_passphrase_type(),
        Some(PassphraseType::TrustedVaultPassphrase)
    );
    assert!(f.crypto.is_trusted_vault_key_required_state_known());
    assert!(!f.crypto.is_trusted_vault_key_required());
    assert!(f.crypto.is_trusted_vault_recoverability_degraded());

    // Changing the state notifies observers and should lead to a change in
    // IsTrustedVaultRecoverabilityDegraded().
    let mark = f.delegate_counts();
    f.client.set_is_recovery_method_required(false);
    assert!(f.client.complete_all_pending_requests());
    assert!(!f.crypto.is_trusted_vault_recoverability_degraded());
    f.verify_delegate(&mark, &[(Call::CryptoStateChanged, 1)]);

    // For UMA purposes, only the initial value counts (true).
    histogram_tester.expect_unique_sample("Sync.TrustedVaultRecoverabilityDegradedOnStartup", 1, 1);
}

#[test]
fn should_report_degraded_recoverability_upon_retrieval() {
    let f = Fixture::new();
    let histogram_tester = f.histogram_tester();
    f.client.set_is_recovery_method_required(true);

    // Mimic startup with trusted vault keys being required.
    f.crypto.on_trusted_vault_key_required();
    f.crypto
        .on_passphrase_type_changed(PassphraseType::TrustedVaultPassphrase, f.clock.now());
    f.set_sync_engine(&syncing_account());
    assert!(!f.crypto.is_trusted_vault_key_required_state_known());
    assert!(!f.crypto.is_trusted_vault_recoverability_degraded());

    // Complete the fetching of initial keys (no keys) from the client.
    assert!(f.client.complete_all_pending_requests());
    assert!(f.crypto.is_trusted_vault_key_required_state_known());
    assert!(f.crypto.is_trusted_vault_key_required());
    assert!(!f.crypto.is_trusted_vault_recoverability_degraded());

    // Mimic a successful key retrieval.
    f.set_add_keys_behavior(AddKeysBehavior::Accept);
    f.client.mimic_key_retrieval_by_user(&syncing_gaia(), None);
    assert!(f.client.complete_all_pending_requests());
    assert!(f.crypto.is_trusted_vault_key_required_state_known());
    assert!(!f.crypto.is_trusted_vault_key_required());

    // Complete degraded recoverability refresh, that should be triggered upon
    // successful key retrieval.
    assert!(f.client.complete_all_pending_requests());

    // The recoverability state should be exposed.
    assert!(f.crypto.is_trusted_vault_recoverability_degraded());
    histogram_tester.expect_unique_sample("Sync.TrustedVaultRecoverabilityDegradedOnStartup", 1, 1);
}

#[test]
fn should_clear_degraded_recoverability_if_custom_passphrase_is_set() {
    let f = Fixture::new();
    // Mimic a browser startup in `TrustedVaultPassphrase` with no additional
    // keys required and degraded recoverability state.
    f.client.set_is_recovery_method_required(true);
    f.crypto
        .on_passphrase_type_changed(PassphraseType::TrustedVaultPassphrase, f.clock.now());
    f.set_sync_engine(&CoreAccountInfo::default());
    assert!(f.client.complete_all_pending_requests());
    assert_eq!(
        f.crypto.get_passphrase_type(),
        Some(PassphraseType::TrustedVaultPassphrase)
    );
    assert!(f.crypto.is_trusted_vault_key_required_state_known());
    assert!(!f.crypto.is_trusted_vault_key_required());
    assert!(!f.crypto.is_passphrase_required());
    assert!(f.crypto.is_trusted_vault_recoverability_degraded());

    // Mimic the user setting up a new custom passphrase.
    let mark = f.delegate_counts();
    f.crypto.set_encryption_passphrase(TEST_PASSPHRASE);

    // Mimic completion of the procedure in the sync engine.
    f.crypto
        .on_passphrase_type_changed(PassphraseType::CustomPassphrase, f.clock.now());
    f.crypto
        .on_passphrase_accepted(&CustomPassphraseBootstrapToken::create_fake_for_testing(1));
    assert_eq!(
        f.crypto.get_passphrase_type(),
        Some(PassphraseType::CustomPassphrase)
    );

    // Recoverability should no longer be considered degraded.
    assert!(!f.crypto.is_trusted_vault_recoverability_degraded());
    f.verify_delegate(
        &mark,
        &[(Call::Reconfigure, 1), (Call::CryptoStateChanged, 1)],
    );
}

// Regression test for crbug.com/1475589.
#[test]
fn should_ignore_degraded_recoverability_request_completion_after_reset() {
    let f = Fixture::new();
    f.crypto
        .on_passphrase_type_changed(PassphraseType::TrustedVaultPassphrase, f.clock.now());
    f.set_sync_engine(&CoreAccountInfo::default());
    assert_eq!(
        f.crypto.get_passphrase_type(),
        Some(PassphraseType::TrustedVaultPassphrase)
    );
    assert!(f.crypto.is_trusted_vault_key_required_state_known());
    assert!(!f.crypto.is_trusted_vault_key_required());
    assert!(!f.crypto.is_passphrase_required());
    assert_eq!(f.client.get_pending_request_count(), 1);

    // Reset all in-memory `crypto_` state, including engine pointer. Passphrase
    // type will remain TrustedVaultPassphrase, because it is cached by the
    // delegate.
    f.crypto.reset();
    assert_eq!(
        f.crypto.get_passphrase_type(),
        Some(PassphraseType::TrustedVaultPassphrase)
    );

    // There is an ongoing GetIsRecoverabilityRequest(), mimic its completion.
    // Main expectation: no crashes.
    assert!(f.client.complete_all_pending_requests());
}

#[test]
fn should_ignore_fetch_keys_completion_after_reset() {
    let f = Fixture::new();
    f.set_sync_engine(&syncing_account());
    f.crypto.on_trusted_vault_key_required();
    assert_eq!(f.client.get_pending_request_count(), 1);
    assert!(!f.crypto.is_trusted_vault_key_required());

    // Reset `crypto_` while `FetchKeys()` is in flight, and mimic a new engine
    // starting initialization so `crypto_` re-enters the fetching state before
    // `SetSyncEngine()` is called.
    f.crypto.reset();
    f.crypto.on_trusted_vault_key_required();
    assert_eq!(f.client.get_pending_request_count(), 1);
    assert!(!f.crypto.is_trusted_vault_key_required());

    // Completing the stale `FetchKeys()` request from before `Reset()` must be a
    // no-op and must not notify the delegate or call the engine.
    let mark = f.delegate_counts();
    assert!(f.client.complete_all_pending_requests());
    assert!(!f.crypto.is_trusted_vault_key_required());
    f.verify_delegate(
        &mark,
        &[(Call::CryptoStateChanged, 0), (Call::Reconfigure, 0)],
    );
    assert!(f
        .engine
        .borrow()
        .add_trusted_vault_decryption_keys_calls()
        .is_empty());
}

#[test]
fn should_delegate_is_trusted_vault_enrollment_possible_to_client() {
    let f = Fixture::new();
    f.set_sync_engine(&syncing_account());

    f.client.set_can_enroll(false);
    {
        let future = TestFuture::new(&f.task_queue);
        f.crypto
            .is_trusted_vault_enrollment_possible(future.callback());
        assert_eq!(f.client.can_enroll_call_count(), 1);
        assert!(!future.is_ready());
        assert!(f.client.complete_all_pending_requests());
        assert_eq!(
            future.get(),
            SyncTrustedVaultCanEnrollOutcome::NotEligibleInClient
        );
    }

    f.client.set_can_enroll(true);
    {
        let future = TestFuture::new(&f.task_queue);
        f.crypto
            .is_trusted_vault_enrollment_possible(future.callback());
        assert_eq!(f.client.can_enroll_call_count(), 2);
        assert!(!future.is_ready());
        assert!(f.client.complete_all_pending_requests());
        assert_eq!(future.get(), SyncTrustedVaultCanEnrollOutcome::Eligible);
    }
}

#[test]
fn should_coalesce_concurrent_is_trusted_vault_enrollment_possible_calls() {
    let f = Fixture::new();
    f.set_sync_engine(&syncing_account());
    f.client.set_can_enroll(true);

    let future1 = TestFuture::new(&f.task_queue);
    let future2 = TestFuture::new(&f.task_queue);
    f.crypto
        .is_trusted_vault_enrollment_possible(future1.callback());
    f.crypto
        .is_trusted_vault_enrollment_possible(future2.callback());
    assert_eq!(f.client.can_enroll_call_count(), 1);
    assert!(!future1.is_ready());
    assert!(!future2.is_ready());

    assert!(f.client.complete_all_pending_requests());
    assert_eq!(future1.get(), SyncTrustedVaultCanEnrollOutcome::Eligible);
    assert_eq!(future2.get(), SyncTrustedVaultCanEnrollOutcome::Eligible);
}

#[test]
fn should_report_trusted_vault_enrollment_not_possible_when_user_action_required() {
    let f = Fixture::new();
    f.set_sync_engine(&syncing_account());
    f.crypto.on_keystore_keys_required();
    f.client.set_can_enroll(true);

    let future = TestFuture::new(&f.task_queue);
    f.crypto
        .is_trusted_vault_enrollment_possible(future.callback());
    assert_eq!(f.client.can_enroll_call_count(), 0);
    assert!(!future.is_ready());
    assert_eq!(
        future.get(),
        SyncTrustedVaultCanEnrollOutcome::CryptoUserActionRequired
    );
}

#[test]
fn should_report_trusted_vault_enrollment_not_possible_when_user_action_becomes_required_while_can_enroll_in_flight(
) {
    let f = Fixture::new();
    f.set_sync_engine(&syncing_account());
    f.client.set_can_enroll(true);

    let future = TestFuture::new(&f.task_queue);
    f.crypto
        .is_trusted_vault_enrollment_possible(future.callback());
    assert_eq!(f.client.can_enroll_call_count(), 1);

    f.crypto.on_keystore_keys_required();
    assert!(f.client.complete_all_pending_requests());
    assert_eq!(
        future.get(),
        SyncTrustedVaultCanEnrollOutcome::CryptoUserActionRequired
    );
}

#[test]
fn should_report_trusted_vault_enrollment_not_possible_when_passphrase_type_changes_while_can_enroll_in_flight(
) {
    let f = Fixture::new();
    f.crypto
        .on_passphrase_type_changed(PassphraseType::KeystorePassphrase, f.clock.now());
    f.set_sync_engine(&syncing_account());
    f.client.set_can_enroll(true);

    let future = TestFuture::new(&f.task_queue);
    f.crypto
        .is_trusted_vault_enrollment_possible(future.callback());
    assert_eq!(f.client.can_enroll_call_count(), 1);

    f.crypto
        .on_passphrase_type_changed(PassphraseType::CustomPassphrase, f.clock.now());
    assert!(f.client.complete_all_pending_requests());
    assert_eq!(
        future.get(),
        SyncTrustedVaultCanEnrollOutcome::NonKeystorePassphrase
    );
}

#[test]
fn should_resolve_is_trusted_vault_enrollment_possible_with_sync_reset_on_reset() {
    let f = Fixture::new();
    f.set_sync_engine(&syncing_account());
    f.client.set_can_enroll(true);

    let future = TestFuture::new(&f.task_queue);
    f.crypto
        .is_trusted_vault_enrollment_possible(future.callback());
    assert_eq!(f.client.can_enroll_call_count(), 1);

    f.crypto.reset();
    assert!(!future.is_ready());
    assert_eq!(future.get(), SyncTrustedVaultCanEnrollOutcome::SyncReset);

    // Completing the stale in-flight client request after `Reset()` must be a
    // safe no-op.
    assert!(f.client.complete_all_pending_requests());
}

#[test]
fn should_enroll_and_set_trusted_vault_encryption_passphrase() {
    let f = Fixture::new();
    f.crypto
        .on_passphrase_type_changed(PassphraseType::KeystorePassphrase, f.clock.now());
    f.set_sync_engine(&syncing_account());
    let initial_recoverability_calls = f.client.get_is_recoverablity_degraded_call_count();

    let enroll_future = TestFuture::new(&f.task_queue);
    f.crypto.enroll_in_trusted_vault(enroll_future.callback());
    assert_eq!(f.client.enroll_call_count(), 1);
    assert!(!enroll_future.is_ready());

    assert!(f.client.complete_all_pending_requests());
    assert_eq!(f.engine.borrow().pending_set_tv_passphrase_done_count(), 1);
    let stored_keys = f.client.get_stored_keys(&syncing_gaia());
    assert_eq!(stored_keys.len(), 1);
    let passed = f
        .engine
        .borrow()
        .set_trusted_vault_encryption_passphrase_calls()
        .to_vec();
    assert_eq!(passed.len(), 1);
    assert!(!passed[0].0.is_empty());
    assert_eq!(passed[0].0, *stored_keys.last().expect("one stored key"));
    assert_eq!(passed[0].1, 1);
    assert!(!enroll_future.is_ready());

    // `OnPassphraseTypeChanged` alone must not prematurely resolve enrollment
    // before `SetTrustedVaultEncryptionPassphrase()` completes.
    f.crypto
        .on_passphrase_type_changed(PassphraseType::TrustedVaultPassphrase, f.clock.now());
    assert!(!enroll_future.is_ready());
    assert_eq!(
        f.client.get_is_recoverablity_degraded_call_count(),
        initial_recoverability_calls
    );

    // Completing `SetTrustedVaultEncryptionPassphrase()` refreshes recoverability
    // and resolves the enrollment callback to `Success`.
    f.run_pending_set_tv_passphrase_done(true);
    assert_eq!(enroll_future.get(), SyncTrustedVaultEnrollOutcome::Success);
    assert_eq!(
        f.client.get_is_recoverablity_degraded_call_count(),
        initial_recoverability_calls + 1
    );
}

#[test]
fn should_coalesce_concurrent_enroll_in_trusted_vault_calls() {
    let f = Fixture::new();
    f.crypto
        .on_passphrase_type_changed(PassphraseType::KeystorePassphrase, f.clock.now());
    f.set_sync_engine(&syncing_account());

    let future1 = TestFuture::new(&f.task_queue);
    let future2 = TestFuture::new(&f.task_queue);
    f.crypto.enroll_in_trusted_vault(future1.callback());
    f.crypto.enroll_in_trusted_vault(future2.callback());
    assert_eq!(f.client.enroll_call_count(), 1);

    assert!(f.client.complete_all_pending_requests());
    assert_eq!(f.engine.borrow().pending_set_tv_passphrase_done_count(), 1);

    let future3 = TestFuture::new(&f.task_queue);
    f.crypto.enroll_in_trusted_vault(future3.callback());
    assert_eq!(f.client.enroll_call_count(), 1);
    assert!(!future1.is_ready());
    assert!(!future2.is_ready());
    assert!(!future3.is_ready());

    f.run_pending_set_tv_passphrase_done(true);
    assert_eq!(future1.get(), SyncTrustedVaultEnrollOutcome::Success);
    assert_eq!(future2.get(), SyncTrustedVaultEnrollOutcome::Success);
    assert_eq!(future3.get(), SyncTrustedVaultEnrollOutcome::Success);
}

#[test]
fn should_fail_enroll_when_user_action_required() {
    let f = Fixture::new();
    f.crypto
        .on_passphrase_type_changed(PassphraseType::KeystorePassphrase, f.clock.now());
    f.set_sync_engine(&syncing_account());
    f.crypto.on_keystore_keys_required();

    let future = TestFuture::new(&f.task_queue);
    f.crypto.enroll_in_trusted_vault(future.callback());
    assert_eq!(f.client.enroll_call_count(), 0);
    assert!(!future.is_ready());
    assert_eq!(
        future.get(),
        SyncTrustedVaultEnrollOutcome::CryptoUserActionRequired
    );
    assert_eq!(f.engine.borrow().pending_set_tv_passphrase_done_count(), 0);
}

#[test]
fn should_fail_enroll_when_user_action_becomes_required_while_client_enrollment_in_flight() {
    let f = Fixture::new();
    f.crypto
        .on_passphrase_type_changed(PassphraseType::KeystorePassphrase, f.clock.now());
    f.set_sync_engine(&syncing_account());

    let future = TestFuture::new(&f.task_queue);
    f.crypto.enroll_in_trusted_vault(future.callback());
    assert_eq!(f.client.enroll_call_count(), 1);

    f.crypto.on_keystore_keys_required();
    assert!(f.client.complete_all_pending_requests());
    assert_eq!(
        future.get(),
        SyncTrustedVaultEnrollOutcome::CryptoUserActionRequired
    );
    assert_eq!(f.engine.borrow().pending_set_tv_passphrase_done_count(), 0);
}

#[test]
fn should_fail_enroll_when_passphrase_type_changes_while_client_enrollment_in_flight() {
    let f = Fixture::new();
    f.crypto
        .on_passphrase_type_changed(PassphraseType::KeystorePassphrase, f.clock.now());
    f.set_sync_engine(&syncing_account());

    let future = TestFuture::new(&f.task_queue);
    f.crypto.enroll_in_trusted_vault(future.callback());
    assert_eq!(f.client.enroll_call_count(), 1);

    f.crypto
        .on_passphrase_type_changed(PassphraseType::CustomPassphrase, f.clock.now());
    assert!(f.client.complete_all_pending_requests());
    assert_eq!(
        future.get(),
        SyncTrustedVaultEnrollOutcome::NonKeystorePassphrase
    );
    assert_eq!(f.engine.borrow().pending_set_tv_passphrase_done_count(), 0);
}

#[test]
fn should_fail_enroll_when_client_enrollment_fails() {
    let f = Fixture::new();
    f.crypto
        .on_passphrase_type_changed(PassphraseType::KeystorePassphrase, f.clock.now());
    f.set_sync_engine(&syncing_account());
    f.client.set_enroll_success(false);

    let future = TestFuture::new(&f.task_queue);
    f.crypto.enroll_in_trusted_vault(future.callback());
    assert_eq!(f.client.enroll_call_count(), 1);
    assert!(f.client.complete_all_pending_requests());
    assert_eq!(
        future.get(),
        SyncTrustedVaultEnrollOutcome::ClientEnrollmentFailed
    );
    assert_eq!(f.engine.borrow().pending_set_tv_passphrase_done_count(), 0);
}

#[test]
fn should_fail_enroll_when_reset_while_client_enrollment_in_flight() {
    let f = Fixture::new();
    f.crypto
        .on_passphrase_type_changed(PassphraseType::KeystorePassphrase, f.clock.now());
    f.set_sync_engine(&syncing_account());

    let future = TestFuture::new(&f.task_queue);
    f.crypto.enroll_in_trusted_vault(future.callback());
    assert_eq!(f.client.enroll_call_count(), 1);

    f.crypto.reset();
    assert!(!future.is_ready());
    assert_eq!(future.get(), SyncTrustedVaultEnrollOutcome::SyncReset);
    assert!(f.client.complete_all_pending_requests());
    assert_eq!(f.engine.borrow().pending_set_tv_passphrase_done_count(), 0);
}

#[test]
fn should_fail_enroll_when_set_trusted_vault_encryption_passphrase_fails() {
    let f = Fixture::new();
    f.crypto
        .on_passphrase_type_changed(PassphraseType::KeystorePassphrase, f.clock.now());
    f.set_sync_engine(&syncing_account());
    let initial_recoverability_calls = f.client.get_is_recoverablity_degraded_call_count();

    let future = TestFuture::new(&f.task_queue);
    f.crypto.enroll_in_trusted_vault(future.callback());
    assert_eq!(f.client.enroll_call_count(), 1);

    assert!(f.client.complete_all_pending_requests());
    assert_eq!(f.engine.borrow().pending_set_tv_passphrase_done_count(), 1);

    f.run_pending_set_tv_passphrase_done(false);
    assert_eq!(
        future.get(),
        SyncTrustedVaultEnrollOutcome::PassphraseTransitionFailed
    );
    assert_eq!(
        f.client.get_is_recoverablity_degraded_call_count(),
        initial_recoverability_calls
    );
}

#[test]
fn should_fail_enroll_when_reset_while_set_trusted_vault_encryption_passphrase_in_flight() {
    let f = Fixture::new();
    f.crypto
        .on_passphrase_type_changed(PassphraseType::KeystorePassphrase, f.clock.now());
    f.set_sync_engine(&syncing_account());
    let initial_recoverability_calls = f.client.get_is_recoverablity_degraded_call_count();

    let future = TestFuture::new(&f.task_queue);
    f.crypto.enroll_in_trusted_vault(future.callback());
    assert_eq!(f.client.enroll_call_count(), 1);

    assert!(f.client.complete_all_pending_requests());
    assert_eq!(f.engine.borrow().pending_set_tv_passphrase_done_count(), 1);

    f.crypto.reset();
    assert!(!future.is_ready());
    assert_eq!(future.get(), SyncTrustedVaultEnrollOutcome::SyncReset);
    // The engine's callback is dropped by the reset, so it does nothing.
    f.run_pending_set_tv_passphrase_done(true);
    assert_eq!(
        f.client.get_is_recoverablity_degraded_call_count(),
        initial_recoverability_calls
    );
}

// Not a C++ `TEST_F`: covers `is_encrypt_everything_enabled`, which is only
// meaningful once the engine is set (the debug assertion in the crypto state).
#[test]
fn is_encrypt_everything_enabled_tracks_engine_encrypted_types() {
    let f = Fixture::new();
    f.set_sync_engine(&CoreAccountInfo::default());
    assert!(!f.crypto.is_encrypt_everything_enabled());

    f.crypto
        .on_encrypted_types_changed(encryptable_user_types(), true);
    assert!(f.crypto.is_encrypt_everything_enabled());

    f.crypto
        .on_encrypted_types_changed(encryptable_user_types(), false);
    assert!(!f.crypto.is_encrypt_everything_enabled());
}
