// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/leak_detection/leak_detection_request_utils.{h,cc}`.
//!
//! The C++ code runs the hashing and the cipher work on the thread pool and
//! replies on the calling sequence. Here the work runs at once on the calling
//! thread, and the reply is posted to a [`TaskQueue`], so the callback runs
//! when the queue runs its tasks. [`CancelableTaskTracker`] drops the replies
//! that are still pending, as `base::CancelableTaskTracker` does.
//!
//! The elliptic-curve cipher is taken as [`CommutativeCipherLibrary`], and the
//! hashes and scrypt as [`Primitives`], both from `components-password-manager-s3`
//! and `crypto-s1`.

use std::cell::RefCell;

use chromium_base::task::{TaskId, TaskQueue};
use components_password_manager_s1::browser::password_string::PasswordString;
use components_password_manager_s2::browser::leak_detection::single_lookup_response::SingleLookupResponse;
use components_password_manager_s3::encryption_utils::{
    bucketize_username, canonicalize_username, cipher_decrypt, cipher_encrypt,
    cipher_encrypt_with_key, scrypt_hash_username_and_password, CommutativeCipherLibrary,
};
use components_password_manager_s4::browser::password_form::TriggerBackendNotification;
use components_password_manager_s7::password_manager_client::LeakDetectionInitiator;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_signin_s5::access_token_fetcher::{Mode, TokenCallback};
use components_signin_s5::account_info::CoreAccountInfo;
use crypto_s1::primitives::Primitives;
use crypto_s1::secure_util::secure_zero_buffer;
use crypto_s1::sha2::sha256_hash_string;
use google_apis_gaia_s1::core_account_id::CoreAccountId;

/// `password_manager::LookupSingleLeakPayload`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LookupSingleLeakPayload {
    /// The initiator of the check.
    pub initiator: LeakDetectionInitiator,
    /// The first bits of the hash of the canonicalized username.
    pub username_hash_prefix: Vec<u8>,
    /// The scrypt hash of the username and the password, encrypted.
    pub encrypted_payload: Vec<u8>,
}

/// `password_manager::LookupSingleLeakData`: the payload and the key that the
/// payload is encrypted with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LookupSingleLeakData {
    /// The payload of the request.
    pub payload: LookupSingleLeakPayload,
    /// The key of the client side encryption.
    pub encryption_key: Vec<u8>,
}

/// `password_manager::AnalyzeResponseResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnalyzeResponseResult {
    /// The response could not be decrypted.
    DecryptionError = 0,
    /// The credential is not in the leaked list.
    NotLeaked = 1,
    /// The credential is in the leaked list.
    Leaked = 2,
}

/// `password_manager::kMaxValue` of `AnalyzeResponseResult`.
pub const ANALYZE_RESPONSE_RESULT_MAX_VALUE: AnalyzeResponseResult = AnalyzeResponseResult::Leaked;

/// The calls that [`request_access_token`] makes on `signin::IdentityManager`.
pub trait IdentityManagerForLeakDetection {
    /// The fetcher that the identity manager creates.
    type Fetcher;

    /// `GetPrimaryAccountInfo(consent)`.
    fn get_primary_account_info(&self, consent: ConsentLevel) -> CoreAccountInfo;

    /// `GetAccountsWithRefreshTokens()`.
    fn get_accounts_with_refresh_tokens(&self) -> Vec<CoreAccountInfo>;

    /// `CreateAccessTokenFetcherForAccount(account_id, consumer_id, callback, mode)`.
    fn create_access_token_fetcher_for_account(
        &self,
        account_id: CoreAccountId,
        consumer_id: OAuthConsumerId,
        callback: TokenCallback,
        mode: Mode,
    ) -> Self::Fetcher;
}

/// `GetAccountForRequest`: the primary account for sign in, or else the first
/// account with a refresh token. The id is empty when there is no account.
fn get_account_for_request<I: IdentityManagerForLeakDetection>(
    identity_manager: &I,
) -> CoreAccountId {
    let mut result = identity_manager.get_primary_account_info(ConsentLevel::Signin);
    if result.is_empty() {
        if let Some(first) = identity_manager
            .get_accounts_with_refresh_tokens()
            .into_iter()
            .next()
        {
            result = first;
        }
    }
    result.account_id
}

/// `RequestAccessToken`: creates a fetcher for the account of the request.
pub fn request_access_token<I: IdentityManagerForLeakDetection>(
    identity_manager: &I,
    callback: TokenCallback,
) -> I::Fetcher {
    identity_manager.create_access_token_fetcher_for_account(
        get_account_for_request(identity_manager),
        OAuthConsumerId::PasswordManagerLeakDetection,
        callback,
        Mode::Immediate,
    )
}

/// `ShouldTriggerBackendNotificationForInitiator`: only the proactive password
/// checkups on desktop and on iOS notify the backend.
pub fn should_trigger_backend_notification_for_initiator(
    initiator: LeakDetectionInitiator,
) -> TriggerBackendNotification {
    match initiator {
        LeakDetectionInitiator::DesktopProactivePasswordCheckup
        | LeakDetectionInitiator::IosProactivePasswordCheckup => TriggerBackendNotification(true),
        LeakDetectionInitiator::SignInCheck
        | LeakDetectionInitiator::BulkSyncedPasswordsCheck
        | LeakDetectionInitiator::EditCheck
        | LeakDetectionInitiator::IOSWebViewSignInCheck
        | LeakDetectionInitiator::IGABulkSyncedPasswordsCheck
        | LeakDetectionInitiator::ClientUseCaseUnspecified => TriggerBackendNotification(false),
    }
}

/// `ProduceHashes(username, password)` for UTF-8 text: the username hash prefix
/// and the scrypt hash. The payload is empty when the hash is empty.
fn produce_hashes_utf8(
    primitives: &dyn Primitives,
    username: &str,
    password: &str,
) -> LookupSingleLeakPayload {
    let canonicalized_username = canonicalize_username(username);
    let username_hash_prefix = bucketize_username(primitives, &canonicalized_username);
    let encrypted_payload =
        scrypt_hash_username_and_password(primitives, &canonicalized_username, password);
    if encrypted_payload.is_empty() {
        return LookupSingleLeakPayload::default();
    }
    LookupSingleLeakPayload {
        initiator: LeakDetectionInitiator::default(),
        username_hash_prefix,
        encrypted_payload,
    }
}

/// `ProduceHashes(username, password)` for UTF-16 text and a password.
///
/// The UTF-8 copy of the password is zeroed after use, as the C++ code does.
fn produce_hashes(
    primitives: &dyn Primitives,
    username: &[u16],
    password: &PasswordString,
) -> LookupSingleLeakPayload {
    let secure_password = password.secure_value();
    let mut password_utf8 = String::from_utf16_lossy(secure_password.as_slice()).into_bytes();
    let username_utf8 = String::from_utf16_lossy(username);
    let payload = match std::str::from_utf8(&password_utf8) {
        Ok(password_text) => produce_hashes_utf8(primitives, &username_utf8, password_text),
        // The bytes come from a String, so this does not happen.
        Err(_) => LookupSingleLeakPayload::default(),
    };
    secure_zero_buffer(&mut password_utf8);
    payload
}

/// `PrepareLookupSingleLeakData`: the payload encrypted with a new key.
fn prepare_lookup_single_leak_data(
    library: &dyn CommutativeCipherLibrary,
    primitives: &dyn Primitives,
    initiator: LeakDetectionInitiator,
    username: &[u16],
    password: &PasswordString,
) -> LookupSingleLeakData {
    let mut data = LookupSingleLeakData {
        payload: produce_hashes(primitives, username, password),
        encryption_key: Vec::new(),
    };
    if data.payload.encrypted_payload.is_empty() {
        return LookupSingleLeakData::default();
    }
    data.payload.initiator = initiator;
    let plaintext = std::mem::take(&mut data.payload.encrypted_payload);
    data.payload.encrypted_payload =
        cipher_encrypt(library, &plaintext, &mut data.encryption_key).unwrap_or_default();
    if data.payload.encrypted_payload.is_empty() {
        LookupSingleLeakData::default()
    } else {
        data
    }
}

/// `PrepareLookupSingleLeakDataWithKey`: the payload encrypted with `key`.
fn prepare_lookup_single_leak_data_with_key(
    library: &dyn CommutativeCipherLibrary,
    primitives: &dyn Primitives,
    initiator: LeakDetectionInitiator,
    encryption_key: &[u8],
    username: &[u16],
    password: &PasswordString,
) -> LookupSingleLeakPayload {
    let mut payload = produce_hashes(primitives, username, password);
    if payload.encrypted_payload.is_empty() {
        return LookupSingleLeakPayload::default();
    }
    let plaintext = std::mem::take(&mut payload.encrypted_payload);
    payload.encrypted_payload =
        cipher_encrypt_with_key(library, &plaintext, encryption_key).unwrap_or_default();
    payload.initiator = initiator;
    if payload.encrypted_payload.is_empty() {
        LookupSingleLeakPayload::default()
    } else {
        payload
    }
}

/// `CheckIfCredentialWasLeaked`: decrypts the response with the client key, and
/// searches the hash of the result in the prefixes of the response.
fn check_if_credential_was_leaked(
    library: &dyn CommutativeCipherLibrary,
    primitives: &dyn Primitives,
    response: &SingleLookupResponse,
    encryption_key: &[u8],
) -> AnalyzeResponseResult {
    let Some(decrypted_username_password) =
        cipher_decrypt(library, &response.reencrypted_lookup_hash, encryption_key)
    else {
        return AnalyzeResponseResult::DecryptionError;
    };

    let hash_username_password = sha256_hash_string(primitives, &decrypted_username_password);
    let matched_prefixes = response
        .encrypted_leak_match_prefixes
        .iter()
        .filter(|prefix| hash_username_password.starts_with(prefix))
        .count();
    match matched_prefixes {
        0 => AnalyzeResponseResult::NotLeaked,
        // More than one match is not possible under the API contract of the
        // server. The C++ code then writes a crash dump, which is not ported. The
        // result is the same as for one match.
        _ => AnalyzeResponseResult::Leaked,
    }
}

/// `base::CancelableTaskTracker`: replies that are posted through it do not
/// run after the tracker is dropped.
#[derive(Default)]
pub struct CancelableTaskTracker {
    pending: RefCell<Vec<(TaskQueue, TaskId)>>,
}

impl CancelableTaskTracker {
    /// `CancelableTaskTracker()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `PostTaskAndReplyWithResult`: runs `work` at once, and posts `reply` with
    /// its result to `queue`. The reply is dropped if the tracker is dropped
    /// first.
    pub fn post_task_and_reply_with_result<T: 'static>(
        &self,
        queue: &TaskQueue,
        work: impl FnOnce() -> T,
        reply: impl FnOnce(T) + 'static,
    ) {
        let value = work();
        let id = queue.post(move || reply(value));
        let mut pending = self.pending.borrow_mut();
        // Forget the replies that have run.
        pending.retain(|(pending_queue, id)| pending_queue.is_pending(*id));
        pending.push((queue.clone(), id));
    }
}

impl Drop for CancelableTaskTracker {
    fn drop(&mut self) {
        for (queue, id) in self.pending.get_mut().drain(..) {
            queue.cancel(id);
        }
    }
}

/// `PrepareSingleLeakRequestData(initiator, username, password, callback)` on the
/// thread pool. The callback runs on `queue`.
pub fn prepare_single_leak_request_data(
    queue: &TaskQueue,
    primitives: &dyn Primitives,
    library: &dyn CommutativeCipherLibrary,
    initiator: LeakDetectionInitiator,
    username: &[u16],
    password: &PasswordString,
    callback: impl FnOnce(LookupSingleLeakData) + 'static,
) {
    let data = prepare_lookup_single_leak_data(library, primitives, initiator, username, password);
    queue.post(move || callback(data));
}

/// `PrepareSingleLeakRequestData(task_tracker, task_runner, initiator,
/// encryption_key, username, password, callback)`. The reply is tracked by
/// `tracker`, so it does not run once the tracker is dropped.
#[allow(clippy::too_many_arguments)]
pub fn prepare_single_leak_request_data_with_key(
    tracker: &CancelableTaskTracker,
    queue: &TaskQueue,
    primitives: &dyn Primitives,
    library: &dyn CommutativeCipherLibrary,
    initiator: LeakDetectionInitiator,
    encryption_key: &[u8],
    username: &[u16],
    password: &PasswordString,
    callback: impl FnOnce(LookupSingleLeakPayload) + 'static,
) {
    tracker.post_task_and_reply_with_result(
        queue,
        || {
            prepare_lookup_single_leak_data_with_key(
                library,
                primitives,
                initiator,
                encryption_key,
                username,
                password,
            )
        },
        callback,
    );
}

/// `AnalyzeResponse(response, encryption_key, callback)`. The callback runs on
/// `queue`.
pub fn analyze_response(
    queue: &TaskQueue,
    primitives: &dyn Primitives,
    library: &dyn CommutativeCipherLibrary,
    response: SingleLookupResponse,
    encryption_key: &[u8],
    callback: impl FnOnce(AnalyzeResponseResult) + 'static,
) {
    let result = check_if_credential_was_leaked(library, primitives, &response, encryption_key);
    queue.post(move || callback(result));
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_password_manager_s3::encryption_utils::{cipher_re_encrypt, CommutativeCipher};
    use crypto_s1::reference::ReferencePrimitives;
    use std::cell::Cell;
    use std::rc::Rc;

    /// The marker byte that starts every ciphertext of the fake cipher.
    const MARKER: u8 = 0x04;

    /// A fake for `ECCommutativeCipher`. It is not the elliptic-curve cipher.
    /// The body is XORed with a keystream derived from the key, so layers of
    /// different keys commute and a layer with the same key removes it. The
    /// marker byte makes input that is not a ciphertext fail to decrypt, as
    /// random bytes fail with the real cipher.
    struct FakeCipher {
        key: Vec<u8>,
    }

    impl FakeCipher {
        fn xor_keystream(&self, body: &[u8]) -> Vec<u8> {
            let primitives = ReferencePrimitives;
            let mut out = Vec::with_capacity(body.len());
            for (block_index, chunk) in body.chunks(32).enumerate() {
                let mut input = self.key.clone();
                input.extend_from_slice(&(block_index as u64).to_le_bytes());
                let stream = sha256_hash_string(&primitives, &input);
                out.extend(chunk.iter().zip(stream.iter()).map(|(byte, k)| byte ^ k));
            }
            out
        }

        fn transform(&self, input: &[u8]) -> Option<Vec<u8>> {
            let (&marker, body) = input.split_first()?;
            if marker != MARKER {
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

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn password(text: &str) -> PasswordString {
        PasswordString::new(utf16(text))
    }

    /// The result of a callback that runs on `queue`.
    fn run_and_take<T: Clone>(queue: &TaskQueue, slot: &Rc<RefCell<Option<T>>>) -> Option<T> {
        queue.run_until_idle();
        slot.borrow().clone()
    }

    #[test]
    fn prepare_single_leak_request_data_test() {
        let queue = TaskQueue::default();
        let library = FakeLibrary::default();
        let slot: Rc<RefCell<Option<LookupSingleLeakData>>> = Rc::new(RefCell::new(None));
        let reply_slot = Rc::clone(&slot);
        prepare_single_leak_request_data(
            &queue,
            &ReferencePrimitives,
            &library,
            LeakDetectionInitiator::SignInCheck,
            &utf16("jonsnow"),
            &password("1234"),
            move |data| *reply_slot.borrow_mut() = Some(data),
        );
        let data = run_and_take(&queue, &slot).expect("the callback ran");
        assert_eq!(
            data.payload.username_hash_prefix,
            vec![0x3D, 0x70, 0xD3, 0x40]
        );
        assert!(!data.payload.encrypted_payload.is_empty());
        assert!(!data.encryption_key.is_empty());
    }

    #[test]
    fn prepare_single_leak_request_data_with_key_test() {
        let queue = TaskQueue::default();
        let tracker = CancelableTaskTracker::new();
        let library = FakeLibrary::default();
        let slot: Rc<RefCell<Option<LookupSingleLeakPayload>>> = Rc::new(RefCell::new(None));
        let reply_slot = Rc::clone(&slot);
        prepare_single_leak_request_data_with_key(
            &tracker,
            &queue,
            &ReferencePrimitives,
            &library,
            LeakDetectionInitiator::SignInCheck,
            b"random_key",
            &utf16("jonsnow"),
            &password("1234"),
            move |payload| *reply_slot.borrow_mut() = Some(payload),
        );
        let payload = run_and_take(&queue, &slot).expect("the callback ran");
        assert_eq!(payload.username_hash_prefix, vec![0x3D, 0x70, 0xD3, 0x40]);
        assert!(!payload.encrypted_payload.is_empty());
    }

    #[test]
    fn prepare_single_leak_request_data_cancelled_test() {
        let queue = TaskQueue::default();
        let library = FakeLibrary::default();
        let calls = Rc::new(Cell::new(0));
        let reply_calls = Rc::clone(&calls);
        {
            let tracker = CancelableTaskTracker::new();
            prepare_single_leak_request_data_with_key(
                &tracker,
                &queue,
                &ReferencePrimitives,
                &library,
                LeakDetectionInitiator::SignInCheck,
                b"random_key",
                &utf16("jonsnow"),
                &password("1234"),
                move |_| reply_calls.set(reply_calls.get() + 1),
            );
        }
        queue.run_until_idle();
        assert_eq!(calls.get(), 0);
    }

    /// Runs `analyze_response` and returns the result it reports.
    fn analyze(response: SingleLookupResponse, key: &[u8]) -> Option<AnalyzeResponseResult> {
        let queue = TaskQueue::default();
        let slot: Rc<RefCell<Option<AnalyzeResponseResult>>> = Rc::new(RefCell::new(None));
        let reply_slot = Rc::clone(&slot);
        analyze_response(
            &queue,
            &ReferencePrimitives,
            &FakeLibrary::default(),
            response,
            key,
            move |result| *reply_slot.borrow_mut() = Some(result),
        );
        run_and_take(&queue, &slot)
    }

    #[test]
    fn analyze_response_result_decryption_error() {
        // Trash bytes do not decrypt.
        let response = SingleLookupResponse {
            encrypted_leak_match_prefixes: Vec::new(),
            reencrypted_lookup_hash: b"trash_bytes".to_vec(),
        };
        assert_eq!(
            analyze(response, b"random_key"),
            Some(AnalyzeResponseResult::DecryptionError)
        );
    }

    #[test]
    fn analyze_response_result_no_leak() {
        let library = FakeLibrary::default();
        let primitives = ReferencePrimitives;
        let username_password_hash = b"abcdefg";

        let mut key_client = Vec::new();
        let encrypted_username_password =
            cipher_encrypt(&library, username_password_hash, &mut key_client).expect("encrypts");
        let mut key_server = Vec::new();
        let reencrypted =
            cipher_re_encrypt(&library, &encrypted_username_password, &mut key_server)
                .expect("re-encrypts");

        let unrelated =
            cipher_encrypt_with_key(&library, b"unrelated_trash", &key_server).expect("encrypts");
        let response = SingleLookupResponse {
            encrypted_leak_match_prefixes: vec![sha256_hash_string(&primitives, &unrelated)],
            reencrypted_lookup_hash: reencrypted,
        };
        assert_eq!(
            analyze(response, &key_client),
            Some(AnalyzeResponseResult::NotLeaked)
        );
    }

    #[test]
    fn analyze_response_result_leak() {
        let library = FakeLibrary::default();
        let primitives = ReferencePrimitives;
        let username_password_hash = b"abcdefg";

        let mut key_client = Vec::new();
        let encrypted_username_password =
            cipher_encrypt(&library, username_password_hash, &mut key_client).expect("encrypts");
        let mut key_server = Vec::new();
        let reencrypted =
            cipher_re_encrypt(&library, &encrypted_username_password, &mut key_server)
                .expect("re-encrypts");

        // Random length of the prefix for values in `encrypted_leak_match_prefixes`.
        // The server can pick any value.
        const PREFIX_LENGTH: usize = 30;
        let unrelated =
            cipher_encrypt_with_key(&library, b"unrelated_trash", &key_server).expect("encrypts");
        let leaked = cipher_encrypt_with_key(&library, username_password_hash, &key_server)
            .expect("encrypts");
        let leaked_hash = sha256_hash_string(&primitives, &leaked);
        let response = SingleLookupResponse {
            encrypted_leak_match_prefixes: vec![
                sha256_hash_string(&primitives, &unrelated),
                leaked_hash[..PREFIX_LENGTH].to_vec(),
            ],
            reencrypted_lookup_hash: reencrypted,
        };
        assert_eq!(
            analyze(response, &key_client),
            Some(AnalyzeResponseResult::Leaked)
        );
    }

    #[test]
    fn should_trigger_backend_notification_only_for_proactive_checkups() {
        assert_eq!(
            should_trigger_backend_notification_for_initiator(
                LeakDetectionInitiator::DesktopProactivePasswordCheckup
            ),
            TriggerBackendNotification(true)
        );
        assert_eq!(
            should_trigger_backend_notification_for_initiator(
                LeakDetectionInitiator::IosProactivePasswordCheckup
            ),
            TriggerBackendNotification(true)
        );
        assert_eq!(
            should_trigger_backend_notification_for_initiator(LeakDetectionInitiator::SignInCheck),
            TriggerBackendNotification(false)
        );
    }
}
