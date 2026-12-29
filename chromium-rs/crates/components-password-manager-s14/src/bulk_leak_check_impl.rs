// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/leak_detection/bulk_leak_check_impl.{h,cc}`.
//!
//! Each credential goes through four stages: its payload is prepared, an
//! access token is requested, the server is asked, and the reply is decrypted.
//! A credential is kept in the queue of its current stage. The callbacks of the
//! stages find their credential by an id, which replaces the C++ pointer to
//! the holder.
//!
//! The callbacks hold a `Weak` to the shared state, which plays the role of the
//! C++ `WeakPtr`. Once the [`BulkLeakCheckImpl`] is dropped, the pending tasks
//! are cancelled by the [`CancelableTaskTracker`] and the callbacks do nothing.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use components_autofill_s6::components::password_manager::core::browser::leak_detection::leak_detection_types::{
    IsLeaked, LeakDetectionError,
};
use components_password_manager_s2::browser::leak_detection::bulk_leak_check_delegate_interface::BulkLeakCheckDelegateInterface;
use components_password_manager_s2::browser::leak_detection::single_lookup_response::SingleLookupResponse;
use components_password_manager_s3::encryption_utils::{create_new_key, CommutativeCipherLibrary};
use components_password_manager_s4::browser::leak_detection::bulk_leak_check::{
    BulkLeakCheck, LeakCheckCredential,
};
use components_password_manager_s5::leak_detection::leak_detection_request_factory::{
    LeakDetectionRequestFactory, LeakDetectionRequestInterface,
};
use components_password_manager_s7::password_manager_client::LeakDetectionInitiator;
use components_password_manager_s9::leak_detection_request_utils::{
    analyze_response, prepare_single_leak_request_data_with_key, request_access_token,
    AnalyzeResponseResult, CancelableTaskTracker, IdentityManagerForLeakDetection,
    LookupSingleLeakPayload,
};
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_signin_s5::access_token_fetcher::TokenCallback;
use crypto_s1::primitives::Primitives;
use google_apis_gaia_s1::google_service_auth_error::{GoogleServiceAuthError, State};

/// The shared, mutable state of a [`BulkLeakCheckImpl`]. The callbacks of the
/// stages hold a `Weak` to it.
struct Shared<I, Q, U: ?Sized>
where
    I: IdentityManagerForLeakDetection,
    Q: LeakDetectionRequestInterface<UrlLoaderFactory = U, Payload = LookupSingleLeakPayload>,
{
    delegate: Rc<RefCell<dyn BulkLeakCheckDelegateInterface<Credential = LeakCheckCredential>>>,
    // `identity_manager_`.
    identity_manager: Rc<I>,
    // `url_loader_factory_`.
    url_loader_factory: Rc<U>,
    // `network_request_factory_`.
    network_request_factory: RefCell<Box<dyn LeakDetectionRequestFactory<Request = Q>>>,
    // The key used to encrypt/decrypt all the payloads for all the credentials.
    encryption_key: Vec<u8>,
    primitives: Rc<dyn Primitives>,
    library: Rc<dyn CommutativeCipherLibrary>,
    // `payload_task_runner_`.
    payload_queue: TaskQueue,
    // `task_tracker_`: cancels pending encryption tasks when dropped.
    task_tracker: CancelableTaskTracker,

    // The queues of the stages. Every credential is in exactly one of them.
    waiting_encryption: RefCell<VecDeque<Holder<I::Fetcher, Q>>>,
    waiting_token: RefCell<VecDeque<Holder<I::Fetcher, Q>>>,
    waiting_response: RefCell<VecDeque<Holder<I::Fetcher, Q>>>,
    waiting_decryption: RefCell<VecDeque<Holder<I::Fetcher, Q>>>,

    next_id: Cell<u64>,
}

/// `BulkLeakCheckImpl::CredentialHolder`: a credential and what the checks of
/// it have produced so far.
struct Holder<F, Q> {
    id: u64,
    // Client supplied credential to be checked. Moved out when it is reported.
    credential: Option<LeakCheckCredential>,
    // Payload to be sent to the server.
    payload: Option<LookupSingleLeakPayload>,
    // Request for the needed access token.
    token_fetcher: Option<F>,
    // Network request for the API call.
    network_request: Option<Box<Q>>,
}

/// `RemoveFromQueue()`: removes the holder with `id` from `queue`.
///
/// # Panics
///
/// Panics if the holder is not in the queue (`CHECK`).
fn remove_from_queue<F, Q>(queue: &RefCell<VecDeque<Holder<F, Q>>>, id: u64) -> Holder<F, Q> {
    let mut queue = queue.borrow_mut();
    let index = queue.iter().position(|holder| holder.id == id);
    let Some(index) = index else {
        panic!("CHECK failed: the credential is not in the queue");
    };
    queue
        .remove(index)
        .unwrap_or_else(|| panic!("CHECK failed: the credential is not in the queue"))
}

/// Gives `fetcher` to the holder with `id` in `queue`, if the holder is still
/// there. Otherwise the fetcher is dropped.
fn set_token_fetcher<F, Q>(queue: &RefCell<VecDeque<Holder<F, Q>>>, id: u64, fetcher: F) {
    let mut queue = queue.borrow_mut();
    if let Some(holder) = queue.iter_mut().find(|holder| holder.id == id) {
        holder.token_fetcher = Some(fetcher);
    }
}

/// `BulkLeakCheckImpl`: checks a list of credentials for leaks. The results go to
/// the delegate, one credential at a time.
pub struct BulkLeakCheckImpl<I, Q, U: ?Sized>
where
    I: IdentityManagerForLeakDetection,
    Q: LeakDetectionRequestInterface<UrlLoaderFactory = U, Payload = LookupSingleLeakPayload>,
{
    shared: Rc<Shared<I, Q, U>>,
}

impl<I, Q, U> BulkLeakCheckImpl<I, Q, U>
where
    I: IdentityManagerForLeakDetection + 'static,
    Q: LeakDetectionRequestInterface<UrlLoaderFactory = U, Payload = LookupSingleLeakPayload>
        + 'static,
    U: ?Sized + 'static,
{
    /// `BulkLeakCheckImpl()`. The encryption key is created by `library`. The
    /// network request factory is given, where C++ creates a default one.
    ///
    /// # Panics
    ///
    /// Panics if the encryption key cannot be created (`DCHECK`).
    pub fn new(
        delegate: Rc<RefCell<dyn BulkLeakCheckDelegateInterface<Credential = LeakCheckCredential>>>,
        identity_manager: Rc<I>,
        url_loader_factory: Rc<U>,
        network_request_factory: Box<dyn LeakDetectionRequestFactory<Request = Q>>,
        primitives: Rc<dyn Primitives>,
        library: Rc<dyn CommutativeCipherLibrary>,
        payload_queue: TaskQueue,
    ) -> Self {
        let encryption_key = create_new_key(&*library).unwrap_or_default();
        debug_assert!(!encryption_key.is_empty());
        Self {
            shared: Rc::new(Shared {
                delegate,
                identity_manager,
                url_loader_factory,
                network_request_factory: RefCell::new(network_request_factory),
                encryption_key,
                primitives,
                library,
                payload_queue,
                task_tracker: CancelableTaskTracker::new(),
                waiting_encryption: RefCell::new(VecDeque::new()),
                waiting_token: RefCell::new(VecDeque::new()),
                waiting_response: RefCell::new(VecDeque::new()),
                waiting_decryption: RefCell::new(VecDeque::new()),
                next_id: Cell::new(0),
            }),
        }
    }

    /// `set_network_factory()`: replaces the factory of the network requests.
    pub fn set_network_factory(&self, factory: Box<dyn LeakDetectionRequestFactory<Request = Q>>) {
        *self.shared.network_request_factory.borrow_mut() = factory;
    }

    /// `OnPayloadReady()`. The payload of the credential `id` is ready.
    fn on_payload_ready(shared: &Rc<Shared<I, Q, U>>, id: u64, payload: LookupSingleLeakPayload) {
        let mut holder = remove_from_queue(&shared.waiting_encryption, id);
        if payload.encrypted_payload.is_empty() || payload.username_hash_prefix.is_empty() {
            shared
                .delegate
                .borrow_mut()
                .on_error(LeakDetectionError::HashingFailure);
            // `this` can be destroyed here.
            return;
        }

        holder.payload = Some(payload);
        // The holder waits for the token before the request is made. It is queued
        // before the request, so that a callback that runs at once finds it.
        shared.waiting_token.borrow_mut().push_back(holder);
        let weak = Rc::downgrade(shared);
        let callback: TokenCallback = Box::new(
            move |error: GoogleServiceAuthError, token_info: AccessTokenInfo| {
                if let Some(shared) = weak.upgrade() {
                    Self::on_token_ready(&shared, id, error, token_info);
                }
            },
        );
        let fetcher = request_access_token(&*shared.identity_manager, callback);
        set_token_fetcher(&shared.waiting_token, id, fetcher);
    }

    /// `OnTokenReady()`. The access token for the credential `id` is ready, or
    /// the request for it failed.
    fn on_token_ready(
        shared: &Rc<Shared<I, Q, U>>,
        id: u64,
        error: GoogleServiceAuthError,
        access_token_info: AccessTokenInfo,
    ) {
        let mut holder = remove_from_queue(&shared.waiting_token, id);
        if error.state() != State::None {
            let leak_error = if error.state() == State::ConnectionFailed {
                LeakDetectionError::NetworkError
            } else if error.state() == State::InvalidGaiaCredentials {
                LeakDetectionError::NotSignIn
            } else {
                LeakDetectionError::TokenRequestFailure
            };
            shared.delegate.borrow_mut().on_error(leak_error);
            // `this` can be destroyed here.
            return;
        }

        holder.token_fetcher = None;
        let mut network_request = shared
            .network_request_factory
            .borrow()
            .create_network_request();
        let Some(payload) = holder.payload.take() else {
            panic!("CHECK failed: the credential has no payload");
        };
        let weak = Rc::downgrade(shared);
        let callback = Box::new(
            move |response: Option<Box<SingleLookupResponse>>,
                  lookup_error: Option<LeakDetectionError>| {
                if let Some(shared) = weak.upgrade() {
                    Self::on_lookup_leak_response(&shared, id, response, lookup_error);
                }
            },
        );
        // The holder waits for the reply. It is queued before the request, so that a
        // callback that runs at once finds it.
        shared.waiting_response.borrow_mut().push_back(holder);
        network_request.lookup_single_leak(
            &*shared.url_loader_factory,
            Some(access_token_info.token.as_str()),
            None,
            payload,
            callback,
        );
        // The request stays with the holder while the reply is awaited.
        let mut queue = shared.waiting_response.borrow_mut();
        if let Some(holder) = queue.iter_mut().find(|holder| holder.id == id) {
            holder.network_request = Some(network_request);
        }
    }

    /// `OnLookupLeakResponse()`. The server replied for the credential `id`.
    fn on_lookup_leak_response(
        shared: &Rc<Shared<I, Q, U>>,
        id: u64,
        response: Option<Box<SingleLookupResponse>>,
        error: Option<LeakDetectionError>,
    ) {
        let mut holder = remove_from_queue(&shared.waiting_response, id);
        holder.network_request = None;
        let Some(response) = response else {
            let Some(error) = error else {
                panic!("CHECK failed: a lookup without a response has no error");
            };
            shared.delegate.borrow_mut().on_error(error);
            return;
        };

        // The holder waits for the decryption. It is queued before the analysis, so
        // that a callback that runs at once finds it.
        shared.waiting_decryption.borrow_mut().push_back(holder);
        let weak = Rc::downgrade(shared);
        analyze_response(
            &shared.payload_queue,
            &*shared.primitives,
            &*shared.library,
            *response,
            &shared.encryption_key,
            move |result| {
                if let Some(shared) = weak.upgrade() {
                    Self::on_analyzed_response(&shared, id, result);
                }
            },
        );
    }

    /// `OnAnalyzedResponse()`. The reply of the server for the credential `id` was
    /// decrypted.
    fn on_analyzed_response(shared: &Rc<Shared<I, Q, U>>, id: u64, result: AnalyzeResponseResult) {
        let mut holder = remove_from_queue(&shared.waiting_decryption, id);
        match result {
            AnalyzeResponseResult::DecryptionError => {
                shared
                    .delegate
                    .borrow_mut()
                    .on_error(LeakDetectionError::HashingFailure);
            }
            AnalyzeResponseResult::NotLeaked | AnalyzeResponseResult::Leaked => {
                let Some(credential) = holder.credential.take() else {
                    panic!("CHECK failed: the credential was already reported");
                };
                shared.delegate.borrow_mut().on_finished_credential(
                    credential,
                    IsLeaked(result == AnalyzeResponseResult::Leaked),
                );
            }
        }
    }
}

impl<I, Q, U> BulkLeakCheck<LeakDetectionInitiator> for BulkLeakCheckImpl<I, Q, U>
where
    I: IdentityManagerForLeakDetection + 'static,
    Q: LeakDetectionRequestInterface<UrlLoaderFactory = U, Payload = LookupSingleLeakPayload>
        + 'static,
    U: ?Sized + 'static,
{
    /// `CheckCredentials()`. Starts the checks of `credentials`.
    fn check_credentials(
        &mut self,
        initiator: LeakDetectionInitiator,
        credentials: Vec<LeakCheckCredential>,
    ) {
        let shared = &self.shared;
        for credential in credentials {
            let id = shared.next_id.get();
            shared.next_id.set(id + 1);
            let username = credential.username().to_vec();
            let password = credential.password().clone();
            shared.waiting_encryption.borrow_mut().push_back(Holder {
                id,
                credential: Some(credential),
                payload: None,
                token_fetcher: None,
                network_request: None,
            });
            let weak = Rc::downgrade(shared);
            prepare_single_leak_request_data_with_key(
                &shared.task_tracker,
                &shared.payload_queue,
                &*shared.primitives,
                &*shared.library,
                initiator,
                &shared.encryption_key,
                &username,
                &password,
                move |payload| {
                    if let Some(shared) = weak.upgrade() {
                        Self::on_payload_ready(&shared, id, payload);
                    }
                },
            );
        }
    }

    /// `GetPendingChecksCount()`: the credentials that are not reported yet.
    fn get_pending_checks_count(&self) -> usize {
        self.shared.waiting_encryption.borrow().len()
            + self.shared.waiting_token.borrow().len()
            + self.shared.waiting_response.borrow().len()
            + self.shared.waiting_decryption.borrow().len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    use components_autofill_s6::components::password_manager::core::browser::leak_detection::leak_detection_types::LeakDetectionError as Error;
    use components_password_manager_s1::browser::password_string::PasswordString;
    use components_password_manager_s3::encryption_utils::{
        cipher_encrypt_with_key, cipher_re_encrypt, scrypt_hash_username_and_password,
        CommutativeCipher, CommutativeCipherLibrary,
    };
    use crypto_s1::sha2::sha256_hash_string;
    use components_password_manager_s5::leak_detection::leak_detection_request_factory::LookupSingleLeakCallback;
    use components_signin_s1::consent_level::ConsentLevel;
    use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
    use components_signin_s5::account_info::CoreAccountInfo;
    use components_signin_s5::access_token_fetcher::Mode;
    use crypto_s1::reference::ReferencePrimitives;
    use google_apis_gaia_s1::core_account_id::CoreAccountId;
    use google_apis_gaia_s1::google_service_auth_error::InvalidGaiaCredentialsReason;
    use net_base_s2::net_error_list::ERR_TIMED_OUT;

    const ACCESS_TOKEN: &str = "access_token";
    const TEST_PASSWORD: &str = "password123";

    /// The identity manager of the tests. It keeps the token callbacks, which the
    /// test answers.
    #[derive(Default)]
    struct FakeIdentityManager {
        token_callbacks: RefCell<Vec<TokenCallback>>,
    }

    impl IdentityManagerForLeakDetection for FakeIdentityManager {
        type Fetcher = ();

        fn get_primary_account_info(&self, _consent: ConsentLevel) -> CoreAccountInfo {
            CoreAccountInfo::default()
        }

        fn get_accounts_with_refresh_tokens(&self) -> Vec<CoreAccountInfo> {
            Vec::new()
        }

        fn create_access_token_fetcher_for_account(
            &self,
            _account_id: CoreAccountId,
            _consumer_id: OAuthConsumerId,
            callback: TokenCallback,
            _mode: Mode,
        ) {
            self.token_callbacks.borrow_mut().push(callback);
        }
    }

    impl FakeIdentityManager {
        /// Answers the oldest pending token request.
        fn answer_token(&self, error: GoogleServiceAuthError, token: &str) {
            let callback = self.token_callbacks.borrow_mut().remove(0);
            callback(
                error,
                AccessTokenInfo {
                    token: token.to_owned(),
                    ..AccessTokenInfo::default()
                },
            );
        }
    }

    /// A lookup that the request received: the token, the payload and the callback.
    struct Lookup {
        access_token: Option<String>,
        api_key: Option<String>,
        payload: LookupSingleLeakPayload,
        callback: LookupSingleLeakCallback,
    }

    type Lookups = Rc<RefCell<Vec<Lookup>>>;

    struct FakeRequest {
        lookups: Lookups,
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
            self.lookups.borrow_mut().push(Lookup {
                access_token: access_token.map(str::to_owned),
                api_key: api_key.map(str::to_owned),
                payload,
                callback,
            });
        }
    }

    struct FakeRequestFactory {
        lookups: Lookups,
    }

    impl LeakDetectionRequestFactory for FakeRequestFactory {
        type Request = FakeRequest;

        fn create_network_request(&self) -> Box<FakeRequest> {
            Box::new(FakeRequest {
                lookups: self.lookups.clone(),
            })
        }
    }

    #[derive(Default)]
    struct FakeDelegate {
        finished: Vec<(LeakCheckCredential, IsLeaked)>,
        errors: Vec<Error>,
    }

    impl BulkLeakCheckDelegateInterface for FakeDelegate {
        type Credential = LeakCheckCredential;

        fn on_finished_credential(&mut self, credential: LeakCheckCredential, is_leaked: IsLeaked) {
            self.finished.push((credential, is_leaked));
        }

        fn on_error(&mut self, error: Error) {
            self.errors.push(error);
        }
    }

    /// A cipher that XORs with the key and marks the result, so that the payloads
    /// are non-empty and differ per key.
    struct FakeCipher {
        key: u8,
    }

    impl CommutativeCipher for FakeCipher {
        fn encrypt(&self, plaintext: &[u8]) -> Option<Vec<u8>> {
            Some(plaintext.iter().map(|byte| byte ^ self.key).collect())
        }

        fn re_encrypt(&self, already_encrypted: &[u8]) -> Option<Vec<u8>> {
            Some(
                already_encrypted
                    .iter()
                    .map(|byte| byte ^ self.key)
                    .collect(),
            )
        }

        /// The fake accepts only whole 32-byte blocks, so the trailing bytes of the
        /// decryption error test make decryption fail.
        fn decrypt(&self, ciphertext: &[u8]) -> Option<Vec<u8>> {
            if !ciphertext.len().is_multiple_of(32) {
                return None;
            }
            Some(ciphertext.iter().map(|byte| byte ^ self.key).collect())
        }

        fn private_key_bytes(&self) -> Vec<u8> {
            vec![self.key]
        }
    }

    struct FakeLibrary;

    impl CommutativeCipherLibrary for FakeLibrary {
        fn create_with_new_key(&self) -> Option<Box<dyn CommutativeCipher>> {
            Some(Box::new(FakeCipher { key: 0x5a }))
        }

        fn create_from_key(&self, key: &[u8]) -> Option<Box<dyn CommutativeCipher>> {
            Some(Box::new(FakeCipher {
                key: key.first().copied().unwrap_or(0),
            }))
        }
    }

    /// The library of the server. Its new key differs from the client key, so
    /// that the two layers of encryption can be told apart.
    struct ServerLibrary;

    impl CommutativeCipherLibrary for ServerLibrary {
        fn create_with_new_key(&self) -> Option<Box<dyn CommutativeCipher>> {
            Some(Box::new(FakeCipher { key: 0x33 }))
        }

        fn create_from_key(&self, key: &[u8]) -> Option<Box<dyn CommutativeCipher>> {
            Some(Box::new(FakeCipher {
                key: key.first().copied().unwrap_or(0),
            }))
        }
    }

    struct Fixture {
        queue: TaskQueue,
        identity: Rc<FakeIdentityManager>,
        delegate: Rc<RefCell<FakeDelegate>>,
        lookups: Lookups,
        check: BulkLeakCheckImpl<FakeIdentityManager, FakeRequest, ()>,
    }

    fn fixture() -> Fixture {
        let queue = TaskQueue::default();
        let identity = Rc::new(FakeIdentityManager::default());
        let delegate = Rc::new(RefCell::new(FakeDelegate::default()));
        let lookups: Lookups = Rc::new(RefCell::new(Vec::new()));
        let check = BulkLeakCheckImpl::new(
            delegate.clone(),
            identity.clone(),
            Rc::new(()),
            Box::new(FakeRequestFactory {
                lookups: lookups.clone(),
            }),
            Rc::new(ReferencePrimitives),
            Rc::new(FakeLibrary),
            queue.clone(),
        );
        Fixture {
            queue,
            identity,
            delegate,
            lookups,
            check,
        }
    }

    /// `kUniqueString`: the key of the data that the tests attach.
    const UNIQUE_STRING: &str = "unique";

    fn credential(username: &str) -> LeakCheckCredential {
        LeakCheckCredential::new(
            username.encode_utf16().collect(),
            PasswordString::new(TEST_PASSWORD.encode_utf16().collect()),
        )
    }

    fn check_one(fixture: &mut Fixture, username: &str) {
        fixture.check.check_credentials(
            LeakDetectionInitiator::BulkSyncedPasswordsCheck,
            vec![credential(username)],
        );
    }

    #[test]
    fn create_has_no_pending_checks_and_reports_nothing() {
        let fixture = fixture();
        assert_eq!(fixture.check.get_pending_checks_count(), 0);
        fixture.queue.run_until_idle();
        assert!(fixture.delegate.borrow().finished.is_empty());
        assert!(fixture.delegate.borrow().errors.is_empty());
    }

    #[test]
    fn check_credentials_and_destroy_immediately() {
        let mut fixture = fixture();
        fixture.check.check_credentials(
            LeakDetectionInitiator::BulkSyncedPasswordsCheck,
            vec![credential("user1"), credential("user2")],
        );
        assert_eq!(fixture.check.get_pending_checks_count(), 2);
        let Fixture {
            queue,
            identity,
            delegate,
            lookups,
            check,
        } = fixture;
        drop(check);
        queue.run_until_idle();
        assert!(identity.token_callbacks.borrow().is_empty());
        assert!(lookups.borrow().is_empty());
        assert!(delegate.borrow().finished.is_empty());
        assert!(delegate.borrow().errors.is_empty());
    }

    #[test]
    fn check_credentials_and_destroy_after_payload() {
        let mut fixture = fixture();
        check_one(&mut fixture, "user1");
        fixture.queue.run_until_idle();
        // The payload is ready, so the access token was requested.
        assert_eq!(fixture.identity.token_callbacks.borrow().len(), 1);
        let Fixture {
            queue,
            identity,
            delegate,
            lookups,
            check,
        } = fixture;
        drop(check);
        identity.answer_token(GoogleServiceAuthError::default(), ACCESS_TOKEN);
        queue.run_until_idle();
        assert!(lookups.borrow().is_empty());
        assert!(delegate.borrow().finished.is_empty());
        assert!(delegate.borrow().errors.is_empty());
    }

    #[test]
    fn network_error_from_lookup_is_reported() {
        let mut fixture = fixture();
        check_one(&mut fixture, "user1");
        fixture.queue.run_until_idle();
        fixture
            .identity
            .answer_token(GoogleServiceAuthError::default(), ACCESS_TOKEN);
        fixture.queue.run_until_idle();
        let lookup = fixture.lookups.borrow_mut().remove(0);
        (lookup.callback)(None, Some(Error::NetworkError));
        fixture.queue.run_until_idle();
        assert_eq!(fixture.delegate.borrow().errors, vec![Error::NetworkError]);
        assert!(fixture.delegate.borrow().finished.is_empty());
        assert_eq!(fixture.check.get_pending_checks_count(), 0);
    }

    #[test]
    fn lookup_carries_the_access_token_and_the_payload() {
        let mut fixture = fixture();
        check_one(&mut fixture, "USERNAME@gmail.com");
        fixture.queue.run_until_idle();
        fixture
            .identity
            .answer_token(GoogleServiceAuthError::default(), ACCESS_TOKEN);
        fixture.queue.run_until_idle();
        let lookups = fixture.lookups.borrow();
        assert_eq!(lookups.len(), 1);
        assert_eq!(lookups[0].access_token.as_deref(), Some(ACCESS_TOKEN));
        assert_eq!(lookups[0].api_key, None);
        assert_eq!(
            lookups[0].payload.username_hash_prefix,
            vec![0xBD, 0x74, 0xA9, 0x00]
        );
        assert!(!lookups[0].payload.encrypted_payload.is_empty());
        assert_eq!(fixture.check.get_pending_checks_count(), 1);
    }

    #[test]
    fn access_token_errors_are_reported_as_leak_errors() {
        let cases = [
            (
                GoogleServiceAuthError::from_service_error("error"),
                Error::TokenRequestFailure,
            ),
            (
                GoogleServiceAuthError::from_connection_error(ERR_TIMED_OUT),
                Error::NetworkError,
            ),
            (
                GoogleServiceAuthError::from_invalid_gaia_credentials_reason(
                    InvalidGaiaCredentialsReason::CredentialsRejectedByServer,
                ),
                Error::NotSignIn,
            ),
        ];
        for (error, expected) in cases {
            let mut fixture = fixture();
            check_one(&mut fixture, "user1");
            fixture.queue.run_until_idle();
            fixture.identity.answer_token(error, "");
            fixture.queue.run_until_idle();
            assert_eq!(fixture.delegate.borrow().errors, vec![expected]);
            assert_eq!(fixture.check.get_pending_checks_count(), 0);
            assert!(fixture.lookups.borrow().is_empty());
        }
    }

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    /// Starts the check of `username` and answers its access token. Returns the
    /// lookup that the request makes.
    fn lookup_for(fixture: &mut Fixture, username: &str) -> Lookup {
        lookup_for_credential(fixture, credential(username))
    }

    /// [`credential`] with the data that the C++ tests attach to it.
    fn credential_with_data(username: &str) -> LeakCheckCredential {
        let mut credential = credential(username);
        credential.set_user_data(UNIQUE_STRING, Box::new(String::from("custom")));
        credential
    }

    /// [`lookup_for`] with a given credential.
    fn lookup_for_credential(fixture: &mut Fixture, credential: LeakCheckCredential) -> Lookup {
        fixture.check.check_credentials(
            LeakDetectionInitiator::BulkSyncedPasswordsCheck,
            vec![credential],
        );
        fixture.queue.run_until_idle();
        fixture
            .identity
            .answer_token(GoogleServiceAuthError::default(), ACCESS_TOKEN);
        fixture.queue.run_until_idle();
        let lookup = fixture.lookups.borrow_mut().remove(0);
        lookup
    }

    /// The reply of the server to `payload`. The server re-encrypts the lookup
    /// hash with its own key, and lists the encrypted hash of the account
    /// `server_username` with `password` as a match.
    fn server_reply(
        payload: &LookupSingleLeakPayload,
        server_username: &str,
        password: &str,
    ) -> Box<SingleLookupResponse> {
        let primitives = ReferencePrimitives;
        let server = ServerLibrary;
        let mut server_key = Vec::new();
        let reencrypted_lookup_hash =
            cipher_re_encrypt(&server, &payload.encrypted_payload, &mut server_key)
                .expect("the fake cipher encrypts");
        let hash = scrypt_hash_username_and_password(&primitives, server_username, password);
        let encrypted_hash =
            cipher_encrypt_with_key(&server, &hash, &server_key).expect("the fake cipher encrypts");
        Box::new(SingleLookupResponse {
            encrypted_leak_match_prefixes: vec![sha256_hash_string(&primitives, &encrypted_hash)],
            reencrypted_lookup_hash,
        })
    }

    #[test]
    fn check_credentials_multiple_network_requests() {
        let mut fixture = fixture();
        assert_eq!(fixture.check.get_pending_checks_count(), 0);
        fixture.check.check_credentials(
            LeakDetectionInitiator::BulkSyncedPasswordsCheck,
            vec![credential("user1"), credential("user2")],
        );
        assert_eq!(fixture.check.get_pending_checks_count(), 2);
        fixture.queue.run_until_idle();
        assert_eq!(fixture.check.get_pending_checks_count(), 2);

        fixture
            .identity
            .answer_token(GoogleServiceAuthError::default(), ACCESS_TOKEN);
        fixture
            .identity
            .answer_token(GoogleServiceAuthError::default(), ACCESS_TOKEN);
        assert_eq!(fixture.lookups.borrow().len(), 2);
        assert_eq!(fixture.check.get_pending_checks_count(), 2);
    }

    #[test]
    fn decryption_error_is_reported_as_hashing_failure() {
        let mut fixture = fixture();
        let lookup = lookup_for(&mut fixture, "user@gmail.com");
        let mut response = server_reply(&lookup.payload, "another_username", TEST_PASSWORD);
        // Trailing bytes make the decryption fail.
        response
            .reencrypted_lookup_hash
            .extend_from_slice(b"trash_bytes");
        (lookup.callback)(Some(response), None);
        fixture.queue.run_until_idle();
        assert_eq!(
            fixture.delegate.borrow().errors,
            vec![Error::HashingFailure]
        );
        assert!(fixture.delegate.borrow().finished.is_empty());
        assert_eq!(fixture.check.get_pending_checks_count(), 0);
    }

    #[test]
    fn not_leaked_credential_is_reported_as_not_leaked() {
        let mut fixture = fixture();
        let lookup = lookup_for_credential(&mut fixture, credential_with_data("user@gmail.com"));
        let response = server_reply(&lookup.payload, "another_username", TEST_PASSWORD);
        assert_eq!(fixture.check.get_pending_checks_count(), 1);
        (lookup.callback)(Some(response), None);
        fixture.queue.run_until_idle();

        let delegate = fixture.delegate.borrow();
        assert_eq!(delegate.finished.len(), 1);
        assert_eq!(
            delegate.finished[0].0.username(),
            utf16("user@gmail.com").as_slice()
        );
        assert_eq!(
            delegate.finished[0].0.password().value(),
            utf16(TEST_PASSWORD)
        );
        assert_eq!(
            delegate.finished[0]
                .0
                .get_user_data(UNIQUE_STRING)
                .and_then(|data| data.downcast_ref::<String>())
                .map(String::as_str),
            Some("custom")
        );
        assert_eq!(delegate.finished[0].1, IsLeaked(false));
        drop(delegate);
        assert_eq!(fixture.check.get_pending_checks_count(), 0);
    }

    #[test]
    fn leaked_credential_is_reported_as_leaked() {
        let mut fixture = fixture();
        let lookup = lookup_for_credential(&mut fixture, credential_with_data("abc"));
        let response = server_reply(&lookup.payload, "abc", TEST_PASSWORD);
        assert_eq!(fixture.check.get_pending_checks_count(), 1);
        (lookup.callback)(Some(response), None);
        fixture.queue.run_until_idle();

        let delegate = fixture.delegate.borrow();
        assert_eq!(delegate.finished.len(), 1);
        assert_eq!(delegate.finished[0].0.username(), utf16("abc").as_slice());
        assert_eq!(
            delegate.finished[0].0.password().value(),
            utf16(TEST_PASSWORD)
        );
        assert_eq!(
            delegate.finished[0]
                .0
                .get_user_data(UNIQUE_STRING)
                .and_then(|data| data.downcast_ref::<String>())
                .map(String::as_str),
            Some("custom")
        );
        assert_eq!(delegate.finished[0].1, IsLeaked(true));
        drop(delegate);
        assert_eq!(fixture.check.get_pending_checks_count(), 0);
    }
}
