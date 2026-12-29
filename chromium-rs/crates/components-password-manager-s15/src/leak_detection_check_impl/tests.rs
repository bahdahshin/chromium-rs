// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `leak_detection_check_impl_unittest.cc`. Each C++ `TEST_P` runs with
//! the parameter `false` (signed out) and `true` (signed in).
//!
//! The identity manager, the network request and the commutative cipher are
//! fakes. The clock is a `TestClock`: the C++ test hook
//! `ScopedMockElapsedTimersForTest` (1337 ms for every timer) is reproduced by
//! advancing the clock by 1337 ms before each timed callback runs.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TestClock, TimeDelta};
use components_autofill_s6::components::password_manager::core::browser::leak_detection::leak_detection_types::{
    IsLeaked, LeakDetectionError,
};
use components_password_manager_s1::browser::password_string::PasswordString;
use components_password_manager_s2::browser::leak_detection::leak_detection_check::{
    LeakDetectionCallback, LeakDetectionCheck,
};
use components_password_manager_s2::browser::leak_detection::single_lookup_response::SingleLookupResponse;
use components_password_manager_s3::encryption_utils::{
    canonicalize_username, cipher_encrypt_with_key, cipher_re_encrypt, scrypt_hash_username_and_password,
    CommutativeCipher, CommutativeCipherLibrary,
};
use components_password_manager_s4::browser::password_form::PasswordForm;
use components_password_manager_s5::leak_detection::leak_detection_request_factory::{
    LeakDetectionRequestFactory, LeakDetectionRequestInterface, LookupSingleLeakCallback,
};
use components_password_manager_s7::password_manager_client::LeakDetectionInitiator;
use components_password_manager_s9::leak_detection_request_utils::{
    AnalyzeResponseResult, IdentityManagerForLeakDetection, LookupSingleLeakPayload,
};
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_signin_s5::access_token_fetcher::{Mode, TokenCallback};
use components_signin_s5::account_info::CoreAccountInfo;
use crypto_s1::reference::ReferencePrimitives;
use crypto_s1::sha2::sha256_hash_string;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;
use net_base_s2::net_error_list::ERR_FAILED;

use super::{LeakDetectionCheckDeps, LeakDetectionCheckImpl, LeakDetectionIdentityManager};

const TEST_EMAIL: &str = "user@gmail.com";
const USERNAME: &str = "USERNAME@gmail.com";
const PASSWORD: &str = "password123";
const EXAMPLE_COM: &str = "https://example.com";
const API_KEY: &str = "api_key";
const ACCESS_TOKEN: &str = "access_token";
/// `ScopedMockElapsedTimersForTest::kMockElapsedTime`.
const MOCK_ELAPSED_MS: i64 = 1337;
const OBTAIN_ACCESS_TOKEN_TIME: &str = "PasswordManager.LeakDetection.ObtainAccessTokenTime";
const RECEIVE_SINGLE_LEAK_RESPONSE_TIME: &str =
    "PasswordManager.LeakDetection.ReceiveSingleLeakResponseTime";
const ANALYZE_SINGLE_LEAK_RESPONSE_RESULT: &str =
    "PasswordManager.LeakDetection.AnalyzeSingleLeakResponseResult";
/// The hash prefix of `kUsername`, which the tests expect in the payload.
const USERNAME_HASH_PREFIX: [u8; 4] = [0xBD, 0x74, 0xA9, 0x00];

/// The marker byte that starts every ciphertext of the fake cipher.
const MARKER: u8 = 0x04;
/// The size of one block of the fake cipher. A ciphertext body holds whole
/// blocks, as an encoded curve point has a fixed size.
const BLOCK: usize = 32;

/// A fake for `ECCommutativeCipher`. It is not the elliptic-curve cipher: the
/// body is XORed with a keystream derived from the key, so layers of different
/// keys commute and a layer with the same key removes it. Input whose body is
/// not a whole number of blocks fails to decrypt, as trailing bytes fail with
/// the real cipher.
struct FakeCipher {
    key: Vec<u8>,
}

impl FakeCipher {
    fn xor_keystream(&self, body: &[u8]) -> Vec<u8> {
        let primitives = ReferencePrimitives;
        let mut out = Vec::with_capacity(body.len());
        for (block_index, chunk) in body.chunks(BLOCK).enumerate() {
            let mut input = self.key.clone();
            input.extend_from_slice(&(block_index as u64).to_le_bytes());
            let stream = sha256_hash_string(&primitives, &input);
            out.extend(chunk.iter().zip(stream.iter()).map(|(byte, k)| byte ^ k));
        }
        out
    }

    fn transform(&self, input: &[u8]) -> Option<Vec<u8>> {
        let (&marker, body) = input.split_first()?;
        if marker != MARKER || body.len() % BLOCK != 0 {
            return None;
        }
        let mut out = vec![MARKER];
        out.extend(self.xor_keystream(body));
        Some(out)
    }
}

impl CommutativeCipher for FakeCipher {
    fn encrypt(&self, plaintext: &[u8]) -> Option<Vec<u8>> {
        let mut out = vec![MARKER];
        out.extend(self.xor_keystream(plaintext));
        Some(out)
    }

    fn re_encrypt(&self, already_encrypted: &[u8]) -> Option<Vec<u8>> {
        self.transform(already_encrypted)
    }

    fn decrypt(&self, ciphertext: &[u8]) -> Option<Vec<u8>> {
        self.transform(ciphertext)
    }

    fn private_key_bytes(&self) -> Vec<u8> {
        self.key.clone()
    }
}

/// The library of the fake: keys are the hashes of a counter.
#[derive(Default)]
struct FakeLibrary {
    counter: Cell<u64>,
}

impl CommutativeCipherLibrary for FakeLibrary {
    fn create_with_new_key(&self) -> Option<Box<dyn CommutativeCipher>> {
        let count = self.counter.get() + 1;
        self.counter.set(count);
        let key = sha256_hash_string(&ReferencePrimitives, &count.to_le_bytes());
        Some(Box::new(FakeCipher { key }))
    }

    fn create_from_key(&self, key: &[u8]) -> Option<Box<dyn CommutativeCipher>> {
        Some(Box::new(FakeCipher { key: key.to_vec() }))
    }
}

/// `signin::IdentityManager` with one account. The token request is kept in
/// `pending_token` until the test answers it.
struct FakeIdentityManager {
    /// The consent of the primary account, if there is one.
    consent: Cell<Option<ConsentLevel>>,
    account: CoreAccountInfo,
    pending_token: RefCell<Option<TokenCallback>>,
}

impl FakeIdentityManager {
    fn new(consent: Option<ConsentLevel>) -> Self {
        Self {
            consent: Cell::new(consent),
            account: CoreAccountInfo {
                account_id: CoreAccountId::from_email(TEST_EMAIL),
                ..CoreAccountInfo::default()
            },
            pending_token: RefCell::new(None),
        }
    }

    /// `WaitForAccessTokenRequestIfNecessaryAndRespondWithToken`.
    fn respond_with_token(&self, token: &str) {
        let callback = self.pending_token.borrow_mut().take().unwrap();
        callback(
            GoogleServiceAuthError::auth_error_none(),
            AccessTokenInfo::new(token.to_string(), components_time_max(), String::new()),
        );
    }

    /// `WaitForAccessTokenRequestIfNecessaryAndRespondWithError`.
    fn respond_with_error(&self, error: GoogleServiceAuthError) {
        let callback = self.pending_token.borrow_mut().take().unwrap();
        callback(error, AccessTokenInfo::default());
    }
}

/// The far future, which `base::Time::Max()` stands for.
fn components_time_max() -> chromium_base::time::Time {
    chromium_base::time::Time::from_time_t(i64::MAX / 2)
}

impl IdentityManagerForLeakDetection for FakeIdentityManager {
    type Fetcher = ();

    fn get_primary_account_info(&self, _consent: ConsentLevel) -> CoreAccountInfo {
        // A sync account is also a sign-in account.
        if self.consent.get().is_some() {
            self.account.clone()
        } else {
            CoreAccountInfo::default()
        }
    }

    fn get_accounts_with_refresh_tokens(&self) -> Vec<CoreAccountInfo> {
        if self.consent.get().is_some() {
            vec![self.account.clone()]
        } else {
            Vec::new()
        }
    }

    fn create_access_token_fetcher_for_account(
        &self,
        _account_id: CoreAccountId,
        _consumer_id: OAuthConsumerId,
        callback: TokenCallback,
        _mode: Mode,
    ) {
        *self.pending_token.borrow_mut() = Some(callback);
    }
}

impl LeakDetectionIdentityManager for FakeIdentityManager {
    fn has_primary_account_for_sign_in(&self) -> bool {
        // A sync account implies a sign-in.
        self.consent.get().is_some()
    }
}

/// What the fake network request was called with.
#[derive(Default)]
struct RecordedLookup {
    calls: usize,
    access_token: Option<String>,
    api_key: Option<String>,
    payload: Option<LookupSingleLeakPayload>,
}

/// The state that the fake factory and its requests share.
#[derive(Default)]
struct RequestState {
    created: Cell<usize>,
    lookup: RefCell<RecordedLookup>,
    callback: RefCell<Option<LookupSingleLeakCallback>>,
}

struct FakeRequest {
    state: Rc<RequestState>,
}

impl LeakDetectionRequestInterface for FakeRequest {
    type UrlLoaderFactory = ();
    type Payload = LookupSingleLeakPayload;

    fn lookup_single_leak(
        &mut self,
        _url_loader_factory: &(),
        access_token: Option<&str>,
        api_key: Option<&str>,
        payload: LookupSingleLeakPayload,
        callback: LookupSingleLeakCallback,
    ) {
        let mut lookup = self.state.lookup.borrow_mut();
        lookup.calls += 1;
        lookup.access_token = access_token.map(str::to_string);
        lookup.api_key = api_key.map(str::to_string);
        lookup.payload = Some(payload);
        *self.state.callback.borrow_mut() = Some(callback);
    }
}

struct FakeFactory {
    state: Rc<RequestState>,
}

impl LeakDetectionRequestFactory for FakeFactory {
    type Request = FakeRequest;

    fn create_network_request(&self) -> Box<FakeRequest> {
        self.state.created.set(self.state.created.get() + 1);
        Box::new(FakeRequest {
            state: Rc::clone(&self.state),
        })
    }
}

type Check = LeakDetectionCheckImpl<FakeIdentityManager, FakeRequest>;

/// The check under test with its fakes, as `InitializeLeakCheck` sets them up.
struct Env {
    queue: TaskQueue,
    clock: TestClock,
    histograms: Histograms,
    identity: Rc<FakeIdentityManager>,
    request_state: Rc<RequestState>,
    /// The result of the check, which `result_future_` holds in C++.
    result: Rc<RefCell<Option<Result<IsLeaked, LeakDetectionError>>>>,
    check: Check,
}

impl Env {
    /// `InitializeLeakCheck(user_signed_in)`. The default factory is replaced
    /// with a fake that counts its requests, as `set_network_factory` does in C++.
    fn new(user_signed_in: bool) -> Self {
        let identity = Rc::new(FakeIdentityManager::new(
            user_signed_in.then_some(ConsentLevel::Signin),
        ));
        let queue = TaskQueue::default();
        let clock = TestClock::default();
        let histograms = Histograms::default();
        let deps = LeakDetectionCheckDeps {
            queue: queue.clone(),
            primitives: Rc::new(ReferencePrimitives),
            library: Rc::new(FakeLibrary::default()),
            clock: Rc::new(clock.clone()) as Rc<dyn Clock>,
            histograms: histograms.clone(),
            features: Rc::new(FeatureList::default()),
        };
        let api_key = if user_signed_in {
            None
        } else {
            Some(API_KEY.to_string())
        };
        let mut check = LeakDetectionCheckImpl::new(
            Rc::clone(&identity),
            Rc::new(()),
            api_key,
            deps,
            Box::new(FakeFactory {
                state: Rc::new(RequestState::default()),
            }),
        );
        let request_state = Rc::new(RequestState::default());
        check.set_network_factory(Box::new(FakeFactory {
            state: Rc::clone(&request_state),
        }));
        Self {
            queue,
            clock,
            histograms,
            identity,
            request_state,
            result: Rc::new(RefCell::new(None)),
            check,
        }
    }

    /// The callback that stores the result, as `result_future_.GetCallback()`.
    fn result_callback(&self) -> LeakDetectionCallback {
        let slot = Rc::clone(&self.result);
        Box::new(move |result| *slot.borrow_mut() = Some(result))
    }

    /// `Start(kSignInCheck, CreatePasswordForm(kExampleCom, kUsername, kPassword))`.
    fn start(&mut self, callback: LeakDetectionCallback) {
        let form = create_password_form(EXAMPLE_COM, USERNAME, PASSWORD);
        self.check
            .start(LeakDetectionInitiator::SignInCheck, &form, callback);
    }

    /// Advances the clock by the mocked elapsed time, so that the next timed
    /// callback records `MOCK_ELAPSED_MS`.
    fn advance_mock_elapsed(&self) {
        self.clock.advance(TimeDelta::from_millis(MOCK_ELAPSED_MS));
    }

    fn request_created(&self) -> usize {
        self.request_state.created.get()
    }

    fn samples(&self, name: &str) -> Vec<i64> {
        self.histograms.samples(name)
    }
}

fn create_password_form(url: &str, username: &str, password: &str) -> PasswordForm {
    PasswordForm {
        url: url_parse_s1::gurl(url),
        signon_realm: url.to_string(),
        username_value: username.encode_utf16().collect(),
        password_value: PasswordString::new(password.encode_utf16().collect()),
        ..PasswordForm::default()
    }
}

/// `ImitateNetworkRequest`: brings the check to the state right after the
/// network request. Returns the encrypted payload and the callback of the
/// lookup.
fn imitate_network_request(
    env: &mut Env,
    user_signed_in: bool,
) -> (Vec<u8>, LookupSingleLeakCallback) {
    env.start(env.result_callback());
    if user_signed_in {
        env.advance_mock_elapsed();
        env.identity.respond_with_token(ACCESS_TOKEN);
        assert_eq!(vec![MOCK_ELAPSED_MS], env.samples(OBTAIN_ACCESS_TOKEN_TIME));
    }
    // Crypto stuff is done here.
    env.queue.run_until_idle();
    let payload = env
        .request_state
        .lookup
        .borrow()
        .payload
        .clone()
        .unwrap()
        .encrypted_payload;
    let callback = env.request_state.callback.borrow_mut().take().unwrap();
    (payload, callback)
}

fn scrypt_payload(username: &str) -> Vec<u8> {
    scrypt_hash_username_and_password(&ReferencePrimitives, username, PASSWORD)
}

/// `crypto::SHA256HashString(*CipherEncryptWithKey(ScryptHashUsernameAndPassword(username, kPassword), key_server))`.
fn leak_prefix(library: &FakeLibrary, username: &str, key_server: &[u8]) -> Vec<u8> {
    let encrypted =
        cipher_encrypt_with_key(library, &scrypt_payload(username), key_server).unwrap();
    sha256_hash_string(&ReferencePrimitives, &encrypted)
}

fn assert_hash_prefix_and_payload(lookup: &RecordedLookup) {
    let payload = lookup.payload.as_ref().unwrap();
    assert_eq!(USERNAME_HASH_PREFIX.to_vec(), payload.username_hash_prefix);
    assert!(!payload.encrypted_payload.is_empty());
}

// --- Create --------------------------------------------------------------

fn create(user_signed_in: bool) {
    let env = Env::new(user_signed_in);
    // Destroying the check doesn't trigger anything.
    drop(env);
}

#[test]
fn create_signed_out() {
    create(false);
}

#[test]
fn create_signed_in() {
    create(true);
}

// --- HasAccountForRequest -------------------------------------------------

fn has_account_for_request_signed_in(_user_signed_in: bool) {
    let env = Env::new(true);
    assert!(Check::has_account_for_request(Some(&*env.identity)));
}

#[test]
fn has_account_for_request_signed_in_signed_out() {
    has_account_for_request_signed_in(false);
}

#[test]
fn has_account_for_request_signed_in_signed_in() {
    has_account_for_request_signed_in(true);
}

/// `HasAccountForRequest_Syncing`: a sync account counts for the check.
fn has_account_for_request_syncing(_user_signed_in: bool) {
    let identity = FakeIdentityManager::new(Some(ConsentLevel::Sync));
    assert!(Check::has_account_for_request(Some(&identity)));
}

#[test]
fn has_account_for_request_syncing_signed_out() {
    has_account_for_request_syncing(false);
}

#[test]
fn has_account_for_request_syncing_signed_in() {
    has_account_for_request_syncing(true);
}

// --- Access token ----------------------------------------------------------

fn get_access_token_before_encryption(user_signed_in: bool) {
    // For signed-out users the access token is not requested.
    if !user_signed_in {
        return;
    }
    let mut env = Env::new(user_signed_in);
    env.start(Box::new(|_| {}));
    // Return the access token before the crypto stuff is done.
    env.advance_mock_elapsed();
    env.identity.respond_with_token(ACCESS_TOKEN);
    assert_eq!(vec![MOCK_ELAPSED_MS], env.samples(OBTAIN_ACCESS_TOKEN_TIME));

    // Crypto stuff is done here.
    env.queue.run_until_idle();
    assert_eq!(1, env.request_created());
    let lookup = env.request_state.lookup.borrow();
    assert_eq!(1, lookup.calls);
    assert_eq!(Some(ACCESS_TOKEN.to_string()), lookup.access_token);
    assert_eq!(None, lookup.api_key);
    assert_hash_prefix_and_payload(&lookup);
}

#[test]
fn get_access_token_before_encryption_signed_out() {
    get_access_token_before_encryption(false);
}

#[test]
fn get_access_token_before_encryption_signed_in() {
    get_access_token_before_encryption(true);
}

fn get_access_token_after_encryption(user_signed_in: bool) {
    // For signed-out users the access token is not requested.
    if !user_signed_in {
        return;
    }
    let mut env = Env::new(user_signed_in);
    env.start(Box::new(|_| {}));
    // Crypto stuff is done here. The request waits for the token.
    env.queue.run_until_idle();
    assert_eq!(0, env.request_created());

    // Return the access token.
    env.advance_mock_elapsed();
    env.identity.respond_with_token(ACCESS_TOKEN);
    assert_eq!(1, env.request_created());
    let lookup = env.request_state.lookup.borrow();
    assert_eq!(Some(ACCESS_TOKEN.to_string()), lookup.access_token);
    assert_eq!(None, lookup.api_key);
    assert_hash_prefix_and_payload(&lookup);
    assert_eq!(vec![MOCK_ELAPSED_MS], env.samples(OBTAIN_ACCESS_TOKEN_TIME));
}

#[test]
fn get_access_token_after_encryption_signed_out() {
    get_access_token_after_encryption(false);
}

#[test]
fn get_access_token_after_encryption_signed_in() {
    get_access_token_after_encryption(true);
}

/// `AccessTokenNotLogged`. The port writes no log, so only the request part of
/// the C++ test is checked: the token reaches the request.
fn access_token_not_logged(user_signed_in: bool) {
    // For signed-out users the access token is not requested.
    if !user_signed_in {
        return;
    }
    let mut env = Env::new(user_signed_in);
    let test_access_token = "test_oauth_access_token_value";
    env.start(Box::new(|_| {}));
    env.identity.respond_with_token(test_access_token);
    env.queue.run_until_idle();

    let lookup = env.request_state.lookup.borrow();
    assert_eq!(1, lookup.calls);
    assert_eq!(Some(test_access_token.to_string()), lookup.access_token);
    assert_eq!(None, lookup.api_key);
}

#[test]
fn access_token_not_logged_signed_out() {
    access_token_not_logged(false);
}

#[test]
fn access_token_not_logged_signed_in() {
    access_token_not_logged(true);
}

fn get_access_token_failure(user_signed_in: bool) {
    // For signed-out users the access token is not requested.
    if !user_signed_in {
        return;
    }
    let mut env = Env::new(user_signed_in);
    env.start(env.result_callback());
    env.advance_mock_elapsed();
    env.identity
        .respond_with_error(GoogleServiceAuthError::from_connection_error(ERR_FAILED));

    assert_eq!(
        Some(Err(LeakDetectionError::TokenRequestFailure)),
        *env.result.borrow()
    );
    assert_eq!(vec![MOCK_ELAPSED_MS], env.samples(OBTAIN_ACCESS_TOKEN_TIME));
}

#[test]
fn get_access_token_failure_signed_out() {
    get_access_token_failure(false);
}

#[test]
fn get_access_token_failure_signed_in() {
    get_access_token_failure(true);
}

fn passes_api_keys(user_signed_in: bool) {
    // For signed-in users API key is not passed.
    if user_signed_in {
        return;
    }
    let mut env = Env::new(user_signed_in);
    env.start(Box::new(|_| {}));
    // Crypto stuff is done here.
    env.queue.run_until_idle();

    assert_eq!(1, env.request_created());
    let lookup = env.request_state.lookup.borrow();
    assert_eq!(None, lookup.access_token);
    assert_eq!(Some(API_KEY.to_string()), lookup.api_key);
    assert_hash_prefix_and_payload(&lookup);
}

#[test]
fn passes_api_keys_signed_out() {
    passes_api_keys(false);
}

#[test]
fn passes_api_keys_signed_in() {
    passes_api_keys(true);
}

// --- Responses -------------------------------------------------------------

/// Runs the answer of the server, then the analysis of its result.
fn deliver_response(
    env: &mut Env,
    callback: LookupSingleLeakCallback,
    response: SingleLookupResponse,
) {
    env.advance_mock_elapsed();
    callback(Some(Box::new(response)), None);
    env.queue.run_until_idle();
}

/// The whole cycle of a leak check. The server returns data that can't be
/// decrypted.
fn parse_response_decryption_error(user_signed_in: bool) {
    let mut env = Env::new(user_signed_in);
    let (payload, callback) = imitate_network_request(&mut env, user_signed_in);
    assert!(!payload.is_empty());

    let library = FakeLibrary::default();
    let mut key_server = Vec::new();
    // Append trash bytes to force a decryption error.
    let mut reencrypted = cipher_re_encrypt(&library, &payload, &mut key_server).unwrap();
    reencrypted.extend_from_slice(b"trash_bytes");
    let response = SingleLookupResponse {
        reencrypted_lookup_hash: reencrypted,
        encrypted_leak_match_prefixes: vec![leak_prefix(&library, "another_username", &key_server)],
    };
    deliver_response(&mut env, callback, response);

    assert_eq!(Some(Ok(IsLeaked(false))), *env.result.borrow());
    assert_eq!(
        vec![AnalyzeResponseResult::DecryptionError as i64],
        env.samples(ANALYZE_SINGLE_LEAK_RESPONSE_RESULT)
    );
    // One sample for each of the response time histograms.
    assert_eq!(
        vec![MOCK_ELAPSED_MS],
        env.samples(RECEIVE_SINGLE_LEAK_RESPONSE_TIME)
    );
}

#[test]
fn parse_response_decryption_error_signed_out() {
    parse_response_decryption_error(false);
}

#[test]
fn parse_response_decryption_error_signed_in() {
    parse_response_decryption_error(true);
}

/// The whole cycle of a leak check. The server returns data signalling that the
/// password wasn't leaked.
fn parse_response_no_leak(user_signed_in: bool) {
    let mut env = Env::new(user_signed_in);
    let (payload, callback) = imitate_network_request(&mut env, user_signed_in);
    assert!(!payload.is_empty());

    let library = FakeLibrary::default();
    let mut key_server = Vec::new();
    let reencrypted = cipher_re_encrypt(&library, &payload, &mut key_server).unwrap();
    let response = SingleLookupResponse {
        reencrypted_lookup_hash: reencrypted,
        encrypted_leak_match_prefixes: vec![leak_prefix(&library, "another_username", &key_server)],
    };
    deliver_response(&mut env, callback, response);

    assert_eq!(Some(Ok(IsLeaked(false))), *env.result.borrow());
    assert_eq!(
        vec![AnalyzeResponseResult::NotLeaked as i64],
        env.samples(ANALYZE_SINGLE_LEAK_RESPONSE_RESULT)
    );
    assert_eq!(
        vec![MOCK_ELAPSED_MS],
        env.samples(RECEIVE_SINGLE_LEAK_RESPONSE_TIME)
    );
}

#[test]
fn parse_response_no_leak_signed_out() {
    parse_response_no_leak(false);
}

#[test]
fn parse_response_no_leak_signed_in() {
    parse_response_no_leak(true);
}

/// The whole cycle of a leak check. The server returns data signalling that the
/// password was leaked.
fn parse_response_leak(user_signed_in: bool) {
    let mut env = Env::new(user_signed_in);
    let (payload, callback) = imitate_network_request(&mut env, user_signed_in);
    assert!(!payload.is_empty());

    // The canonicalized username is passed to the scrypt hash, so that the
    // canonicalization is checked. It must not be a no-op.
    let canonicalized_username = canonicalize_username(USERNAME);
    assert_ne!(USERNAME, canonicalized_username);

    let library = FakeLibrary::default();
    let mut key_server = Vec::new();
    let reencrypted = cipher_re_encrypt(&library, &payload, &mut key_server).unwrap();
    let response = SingleLookupResponse {
        reencrypted_lookup_hash: reencrypted,
        encrypted_leak_match_prefixes: vec![leak_prefix(
            &library,
            &canonicalized_username,
            &key_server,
        )],
    };
    deliver_response(&mut env, callback, response);

    assert_eq!(Some(Ok(IsLeaked(true))), *env.result.borrow());
    assert_eq!(
        vec![AnalyzeResponseResult::Leaked as i64],
        env.samples(ANALYZE_SINGLE_LEAK_RESPONSE_RESULT)
    );
    assert_eq!(
        vec![MOCK_ELAPSED_MS],
        env.samples(RECEIVE_SINGLE_LEAK_RESPONSE_TIME)
    );
}

#[test]
fn parse_response_leak_signed_out() {
    parse_response_leak(false);
}

#[test]
fn parse_response_leak_signed_in() {
    parse_response_leak(true);
}
