// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/kcer/kcer_impl.h` and `.cc`.
//!
//! `KcerImpl` routes each request to the token that holds the key or the
//! certificate. The C++ posts each request to the token task runner, and posts
//! each reply back to the UI thread with `BindPostTaskToCurrentDefault`. Here
//! the token task runner and the UI thread are both [`TaskQueue`]s, and the
//! callbacks are the boxed `FnOnce`s of the `kcer` crate. A token is an
//! `Rc<RefCell<T>>`: the C++ `WeakPtr` is a [`Weak`], and it is checked when the
//! posted task runs, so a token that has gone away skips the request, as in C++.
//!
//! The C++ `base::WeakPtr<KcerImpl>` callbacks are `Weak<Shared<T>>` here. The
//! state that the requests share is in [`Shared`]. While `Initialize` has not
//! run, the requests are queued, as in C++.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::{Rc, Weak};

use chromeos_ash_s13::kcer::kcer_token::KcerToken;
use chromeos_ash_s13::kcer::{
    CertDer, CertRef, DataToSign, DigestWithPrefix, DoesKeyExistCallback, EllipticCurve, Error,
    ExportPkcs12Callback, GenerateKeyCallback, GetAvailableTokensCallback,
    GetBrowserEnterpriseClientCertTagCallback, GetCertProvisioningProfileIdCallback,
    GetKeyInfoCallback, GetKeyPermissionsCallback, GetTokenInfoCallback, ImportKeyCallback, Kcer,
    ListCertsCallback, ListKeysCallback, Pkcs12Blob, Pkcs8PrivateKeyInfoDer, PrivateKeyHandle,
    PublicKey, RsaModulusLength, SignCallback, SigningScheme, StatusCallback, Token,
};
use chromeos_ash_s17::token_key_finder::TokenKeyFinder;
use chromeos_ash_s17::token_results_merger::TokenResultsMerger;
use chromeos_ash_s6::kcer_notifier_net::KcerNotifierNet;
use chromium_base::observers::Subscription;
use chromium_base::task::TaskQueue;
use net_ssl_s1::x509_certificate::X509Certificate;
use std::sync::Arc;

/// `base::WeakPtr<KcerToken>`: the token, which the caller owns.
pub type TokenHandle<T> = Weak<RefCell<T>>;

/// `base::OnceCallback<void(base::expected<std::optional<Token>, Error>)>`.
type FindKeyCallback = Box<dyn FnOnce(Result<Option<Token>, Error>)>;

/// `base::OnceCallback<void(base::expected<PrivateKeyHandle, Error>)>`.
type PopulateKeyCallback = Box<dyn FnOnce(Result<PrivateKeyHandle, Error>)>;

/// The state of `KcerImpl`, behind a `RefCell`. No borrow is held while a
/// callback or a request runs.
struct State<T> {
    /// `token_task_runner_`. It is `None` until `Initialize`, and when no token
    /// is available.
    token_task_runner: Option<Rc<TaskQueue>>,
    /// `user_token_`.
    user_token: TokenHandle<T>,
    /// `device_token_`.
    device_token: TokenHandle<T>,
    /// `init_queue_`: the requests that arrive before `Initialize`. It is taken
    /// out of the state by `Initialize`, and then is `None`.
    init_queue: Option<VecDeque<Box<dyn FnOnce()>>>,
}

/// The state that `KcerImpl` and its queued requests share. It is the object
/// that the C++ `WeakPtr<KcerImpl>` points to.
pub struct Shared<T: KcerToken + 'static> {
    /// `notifier_`.
    notifier: Rc<KcerNotifierNet>,
    /// The UI thread queue: `base::SequencedTaskRunner::GetCurrentDefault()`,
    /// which the replies are posted to.
    ui_task_runner: Rc<TaskQueue>,
    state: RefCell<State<T>>,
}

/// `kcer::internal::KcerImpl`.
pub struct KcerImpl<T: KcerToken + 'static> {
    shared: Rc<Shared<T>>,
}

/// The `int` that `TokenResultsMerger` and `TokenKeyFinder` take as the number of
/// results.
fn results_to_receive(tokens: usize) -> i32 {
    i32::try_from(tokens).unwrap_or(i32::MAX)
}

impl<T: KcerToken + 'static> KcerImpl<T> {
    /// The constructor. The requests are queued until `initialize` runs.
    /// `ui_task_runner` is the queue of the UI thread, which the C++ takes from
    /// `SequencedTaskRunner::GetCurrentDefault()`.
    pub fn new(ui_task_runner: Rc<TaskQueue>) -> Self {
        let shared = Rc::new(Shared {
            notifier: Rc::new(KcerNotifierNet::new()),
            ui_task_runner,
            state: RefCell::new(State {
                token_task_runner: None,
                user_token: Weak::new(),
                device_token: Weak::new(),
                init_queue: Some(VecDeque::new()),
            }),
        });
        Self { shared }
    }

    /// `KcerImpl::Initialize`. It completes the initialization, and then runs the
    /// queued requests in order.
    ///
    /// # Panics
    ///
    /// Panics if it is called a second time, as the C++ `CHECK` does.
    pub fn initialize(
        &mut self,
        token_task_runner: Rc<TaskQueue>,
        user_token: TokenHandle<T>,
        device_token: TokenHandle<T>,
    ) {
        let (has_token, pending) = {
            let mut state = self.shared.state.borrow_mut();
            assert!(
                state.init_queue.is_some(),
                "Initialize can only be called once"
            );
            state.token_task_runner = Some(token_task_runner);
            state.user_token = user_token;
            state.device_token = device_token;
            let has_token =
                state.user_token.strong_count() > 0 || state.device_token.strong_count() > 0;
            // Taking the queue out makes it invalid, so the other methods process
            // the requests instead of queueing them.
            (has_token, state.init_queue.take())
        };
        if has_token {
            self.shared.notifier.initialize();
        }
        if let Some(pending_tasks) = pending {
            for task in pending_tasks {
                task();
            }
        }
    }

    /// `KcerImpl::GetWeakPtr`.
    pub fn get_weak_ptr(&self) -> Weak<Shared<T>> {
        Rc::downgrade(&self.shared)
    }
}

impl<T: KcerToken + 'static> Shared<T> {
    /// `init_queue_` is set: the requests must wait for `Initialize`.
    fn is_initializing(&self) -> bool {
        self.state.borrow().init_queue.is_some()
    }

    /// Queues `task` for `Initialize`, with a weak pointer to the object. The
    /// task does nothing if the object is gone, as a `WeakPtr` does.
    fn queue(self: &Rc<Self>, task: impl FnOnce(Rc<Self>) + 'static) {
        let weak = Rc::downgrade(self);
        let queued = move || {
            if let Some(this) = weak.upgrade() {
                task(this);
            }
        };
        if let Some(queue) = self.state.borrow_mut().init_queue.as_mut() {
            queue.push_back(Box::new(queued));
        }
    }

    /// `BindPostTaskToCurrentDefault`: `callback` runs later, on the UI queue.
    fn post_back<A: 'static>(&self, callback: Box<dyn FnOnce(A)>) -> Box<dyn FnOnce(A)> {
        let ui_task_runner = Rc::clone(&self.ui_task_runner);
        Box::new(move |argument: A| {
            let _ = ui_task_runner.post(move || callback(argument));
        })
    }

    /// `GetToken`: the token of `token`.
    fn get_token(&self, token: Token) -> TokenHandle<T> {
        let state = self.state.borrow();
        match token {
            Token::User => state.user_token.clone(),
            Token::Device => state.device_token.clone(),
        }
    }

    /// `token_task_runner_->PostTask`: `task` runs on the token queue, with the
    /// token if it is still there. The C++ has a null runner only when no token
    /// is available, and then no request is posted; a request posted without a
    /// runner is dropped here, and its callback is not run.
    fn post_to_token(&self, token: TokenHandle<T>, task: impl FnOnce(&mut T) + 'static) {
        let runner = self.state.borrow().token_task_runner.clone();
        let Some(runner) = runner else {
            return;
        };
        let _ = runner.post(move || {
            if let Some(token) = token.upgrade() {
                task(&mut *token.borrow_mut());
            }
        });
    }

    /// Runs `call` on the token `token`, and gives it the callback posted back
    /// to the UI thread. If the token is not available, `callback` gets
    /// `TokenIsNotAvailable` at once.
    fn call_token<R: 'static>(
        &self,
        token: Token,
        callback: Box<dyn FnOnce(Result<R, Error>)>,
        call: impl FnOnce(&mut T, Box<dyn FnOnce(Result<R, Error>)>) + 'static,
    ) {
        let kcer_token = self.get_token(token);
        if kcer_token.strong_count() == 0 {
            return callback(Err(Error::TokenIsNotAvailable));
        }
        let callback = self.post_back(callback);
        self.post_to_token(kcer_token, move |token| call(token, callback));
    }

    /// Runs `call` on the token that holds `key`. A key without a token is not
    /// possible here: the callers have found the token first.
    fn call_key_token<R: 'static>(
        &self,
        key: PrivateKeyHandle,
        callback: Box<dyn FnOnce(Result<R, Error>)>,
        call: impl FnOnce(&mut T, PrivateKeyHandle, Box<dyn FnOnce(Result<R, Error>)>) + 'static,
    ) {
        // The C++ `.value()` here CHECKs that the token is set. The request
        // fails with KeyNotFound if it is not.
        let Some(token) = key.get_token_internal() else {
            return callback(Err(Error::KeyNotFound));
        };
        self.call_token(token, callback, move |kcer_token, callback| {
            call(kcer_token, key, callback)
        });
    }

    /// The part of a key request that needs the token of the key. If the key has
    /// a token, `continue_with` runs now. Otherwise the token is found first, and
    /// `continue_with` runs with the key that has it, or with the error.
    fn on_key_token(
        self: &Rc<Self>,
        key: PrivateKeyHandle,
        continue_with: impl FnOnce(Rc<Self>, Result<PrivateKeyHandle, Error>) + 'static,
    ) {
        if key.get_token_internal().is_some() {
            return continue_with(Rc::clone(self), Ok(key));
        }
        let weak = Rc::downgrade(self);
        self.populate_token_for_key(
            key,
            Box::new(move |key_or_error| {
                if let Some(this) = weak.upgrade() {
                    continue_with(this, key_or_error);
                }
            }),
        );
    }

    /// `KcerImpl::GetCurrentTokens`: the tokens that are available.
    fn get_current_tokens(&self) -> BTreeSet<Token> {
        let state = self.state.borrow();
        let mut result = BTreeSet::new();
        if state.user_token.strong_count() > 0 {
            result.insert(Token::User);
        }
        if state.device_token.strong_count() > 0 {
            result.insert(Token::Device);
        }
        result
    }

    /// `KcerImpl::FindKeyToken`. It finds the token where `key` is stored. With
    /// `allow_guessing`, a single available token is the answer without asking.
    fn find_key_token(
        self: &Rc<Self>,
        allow_guessing: bool,
        key: PrivateKeyHandle,
        callback: FindKeyCallback,
    ) {
        let tokens = self.get_current_tokens();

        if tokens.is_empty() {
            return callback(Err(Error::TokenIsNotAvailable));
        }

        if allow_guessing && tokens.len() == 1 {
            if let Some(&only) = tokens.first() {
                return callback(Ok(Some(only)));
            }
        }

        let key_finder = TokenKeyFinder::create(results_to_receive(tokens.len()), callback);
        for token in tokens {
            let token_callback = self.post_back(key_finder.get_callback(token));
            let key = key.clone();
            self.post_to_token(self.get_token(token), move |kcer_token| {
                kcer_token.does_private_key_exist(key, token_callback)
            });
        }
    }

    /// `KcerImpl::PopulateTokenForKey`. It finds the token of a key that has none.
    fn populate_token_for_key(
        self: &Rc<Self>,
        key: PrivateKeyHandle,
        callback: PopulateKeyCallback,
    ) {
        let weak = Rc::downgrade(self);
        let key_for_result = key.clone();
        let on_find_key_done: FindKeyCallback = Box::new(move |find_key_result| {
            if let Some(this) = weak.upgrade() {
                this.populate_token_for_key_with_token(key_for_result, callback, find_key_result);
            }
        });
        self.find_key_token(true, key, on_find_key_done);
    }

    /// `KcerImpl::PopulateTokenForKeyWithToken`.
    fn populate_token_for_key_with_token(
        &self,
        key: PrivateKeyHandle,
        callback: PopulateKeyCallback,
        find_key_result: Result<Option<Token>, Error>,
    ) {
        match find_key_result {
            Err(error) => callback(Err(error)),
            Ok(None) => callback(Err(Error::KeyNotFound)),
            Ok(Some(token)) => callback(Ok(PrivateKeyHandle::with_token(token, key))),
        }
    }

    /// `KcerImpl::RemoveKeyAndCertsWithToken`.
    fn remove_key_and_certs_with_token(
        &self,
        callback: StatusCallback,
        key_or_error: Result<PrivateKeyHandle, Error>,
    ) {
        match key_or_error {
            Err(error) => callback(Err(error)),
            Ok(key) => self.call_key_token(key, callback, |kcer_token, key, callback| {
                kcer_token.remove_key_and_certs(key, callback)
            }),
        }
    }

    /// `KcerImpl::DoesPrivateKeyExistWithToken`.
    fn does_private_key_exist_with_token(
        &self,
        callback: DoesKeyExistCallback,
        find_key_result: Result<Option<Token>, Error>,
    ) {
        match find_key_result {
            Err(error) => callback(Err(error)),
            Ok(token) => callback(Ok(token.is_some())),
        }
    }

    /// `KcerImpl::SignWithToken`.
    fn sign_with_token(
        &self,
        signing_scheme: SigningScheme,
        data: DataToSign,
        callback: SignCallback,
        key_or_error: Result<PrivateKeyHandle, Error>,
    ) {
        match key_or_error {
            Err(error) => callback(Err(error)),
            Ok(key) => self.call_key_token(key, callback, move |kcer_token, key, callback| {
                kcer_token.sign(key, signing_scheme, data, callback)
            }),
        }
    }

    /// `KcerImpl::SignRsaPkcs1RawWithToken`.
    fn sign_rsa_pkcs1_raw_with_token(
        &self,
        digest_with_prefix: DigestWithPrefix,
        callback: SignCallback,
        key_or_error: Result<PrivateKeyHandle, Error>,
    ) {
        match key_or_error {
            Err(error) => callback(Err(error)),
            Ok(key) => self.call_key_token(key, callback, move |kcer_token, key, callback| {
                kcer_token.sign_rsa_pkcs1_raw(key, digest_with_prefix, callback)
            }),
        }
    }

    /// `KcerImpl::GetKeyInfoWithToken`.
    fn get_key_info_with_token(
        &self,
        callback: GetKeyInfoCallback,
        key_or_error: Result<PrivateKeyHandle, Error>,
    ) {
        match key_or_error {
            Err(error) => callback(Err(error)),
            Ok(key) => self.call_key_token(key, callback, |kcer_token, key, callback| {
                kcer_token.get_key_info(key, callback)
            }),
        }
    }

    /// `KcerImpl::GetKeyPermissionsWithToken`.
    fn get_key_permissions_with_token(
        &self,
        callback: GetKeyPermissionsCallback<T::KeyPermissions>,
        key_or_error: Result<PrivateKeyHandle, Error>,
    ) {
        match key_or_error {
            Err(error) => callback(Err(error)),
            Ok(key) => self.call_key_token(key, callback, |kcer_token, key, callback| {
                kcer_token.get_key_permissions(key, callback)
            }),
        }
    }

    /// `KcerImpl::GetCertProvisioningProfileIdWithToken`.
    fn get_cert_provisioning_profile_id_with_token(
        &self,
        callback: GetCertProvisioningProfileIdCallback,
        key_or_error: Result<PrivateKeyHandle, Error>,
    ) {
        match key_or_error {
            Err(error) => callback(Err(error)),
            Ok(key) => self.call_key_token(key, callback, |kcer_token, key, callback| {
                kcer_token.get_cert_provisioning_profile_id(key, callback)
            }),
        }
    }

    /// `KcerImpl::GetBrowserEnterpriseClientCertTagWithToken`.
    fn get_browser_enterprise_client_cert_tag_with_token(
        &self,
        callback: GetBrowserEnterpriseClientCertTagCallback,
        key_or_error: Result<PrivateKeyHandle, Error>,
    ) {
        match key_or_error {
            Err(error) => callback(Err(error)),
            Ok(key) => self.call_key_token(key, callback, |kcer_token, key, callback| {
                kcer_token.get_browser_enterprise_client_cert_tag(key, callback)
            }),
        }
    }

    /// `KcerImpl::SetKeyNicknameWithToken`.
    fn set_key_nickname_with_token(
        &self,
        nickname: String,
        callback: StatusCallback,
        key_or_error: Result<PrivateKeyHandle, Error>,
    ) {
        match key_or_error {
            Err(error) => callback(Err(error)),
            Ok(key) => self.call_key_token(key, callback, move |kcer_token, key, callback| {
                kcer_token.set_key_nickname(key, nickname, callback)
            }),
        }
    }

    /// `KcerImpl::SetKeyPermissionsWithToken`.
    fn set_key_permissions_with_token(
        &self,
        key_permissions: T::KeyPermissions,
        callback: StatusCallback,
        key_or_error: Result<PrivateKeyHandle, Error>,
    ) {
        match key_or_error {
            Err(error) => callback(Err(error)),
            Ok(key) => self.call_key_token(key, callback, move |kcer_token, key, callback| {
                kcer_token.set_key_permissions(key, key_permissions, callback)
            }),
        }
    }

    /// `KcerImpl::SetCertProvisioningProfileIdWithToken`.
    fn set_cert_provisioning_profile_id_with_token(
        &self,
        profile_id: String,
        callback: StatusCallback,
        key_or_error: Result<PrivateKeyHandle, Error>,
    ) {
        match key_or_error {
            Err(error) => callback(Err(error)),
            Ok(key) => self.call_key_token(key, callback, move |kcer_token, key, callback| {
                kcer_token.set_cert_provisioning_profile_id(key, profile_id, callback)
            }),
        }
    }

    /// `KcerImpl::SetBrowserEnterpriseClientCertTagWithToken`.
    fn set_browser_enterprise_client_cert_tag_with_token(
        &self,
        callback: StatusCallback,
        key_or_error: Result<PrivateKeyHandle, Error>,
    ) {
        match key_or_error {
            Err(error) => callback(Err(error)),
            Ok(key) => self.call_key_token(key, callback, |kcer_token, key, callback| {
                kcer_token.set_browser_enterprise_client_cert_tag(key, callback)
            }),
        }
    }
}

impl<T: KcerToken + 'static> Shared<T> {
    /// `KcerImpl::GenerateRsaKey`.
    fn generate_rsa_key(
        self: &Rc<Self>,
        token: Token,
        modulus_length_bits: RsaModulusLength,
        hardware_backed: bool,
        callback: GenerateKeyCallback,
    ) {
        if self.is_initializing() {
            return self.queue(move |this| {
                this.generate_rsa_key(token, modulus_length_bits, hardware_backed, callback)
            });
        }
        self.call_token(token, callback, move |kcer_token, callback| {
            kcer_token.generate_rsa_key(modulus_length_bits, hardware_backed, callback)
        });
    }

    /// `KcerImpl::GenerateEcKey`.
    fn generate_ec_key(
        self: &Rc<Self>,
        token: Token,
        curve: EllipticCurve,
        hardware_backed: bool,
        callback: GenerateKeyCallback,
    ) {
        if self.is_initializing() {
            return self
                .queue(move |this| this.generate_ec_key(token, curve, hardware_backed, callback));
        }
        self.call_token(token, callback, move |kcer_token, callback| {
            kcer_token.generate_ec_key(curve, hardware_backed, callback)
        });
    }

    /// `KcerImpl::ImportKey`.
    fn import_key(
        self: &Rc<Self>,
        token: Token,
        pkcs8_private_key_info_der: Pkcs8PrivateKeyInfoDer,
        callback: ImportKeyCallback,
    ) {
        if self.is_initializing() {
            return self
                .queue(move |this| this.import_key(token, pkcs8_private_key_info_der, callback));
        }
        self.call_token(token, callback, move |kcer_token, callback| {
            kcer_token.import_key(pkcs8_private_key_info_der, callback)
        });
    }

    /// `KcerImpl::ImportCertFromBytes`.
    fn import_cert_from_bytes(
        self: &Rc<Self>,
        token: Token,
        cert_der: CertDer,
        callback: StatusCallback,
    ) {
        if self.is_initializing() {
            return self.queue(move |this| this.import_cert_from_bytes(token, cert_der, callback));
        }
        self.call_token(token, callback, move |kcer_token, callback| {
            kcer_token.import_cert_from_bytes(cert_der, callback)
        });
    }

    /// `KcerImpl::ImportX509Cert`. The DER of the certificate is imported.
    fn import_x509_cert(
        self: &Rc<Self>,
        token: Token,
        cert: Arc<dyn X509Certificate>,
        callback: StatusCallback,
    ) {
        if self.is_initializing() {
            return self.queue(move |this| this.import_x509_cert(token, cert, callback));
        }
        // The C++ checks `!cert` here. The argument is not optional in Rust, so
        // there is no null certificate to refuse.
        let cert_der = CertDer(cert.cert_buffer().bytes().to_vec());
        self.import_cert_from_bytes(token, cert_der, callback);
    }

    /// `KcerImpl::ImportPkcs12Cert`.
    fn import_pkcs12_cert(
        self: &Rc<Self>,
        token: Token,
        pkcs12_blob: Pkcs12Blob,
        password: String,
        hardware_backed: bool,
        mark_as_migrated: bool,
        callback: StatusCallback,
    ) {
        if self.is_initializing() {
            return self.queue(move |this| {
                this.import_pkcs12_cert(
                    token,
                    pkcs12_blob,
                    password,
                    hardware_backed,
                    mark_as_migrated,
                    callback,
                )
            });
        }
        self.call_token(token, callback, move |kcer_token, callback| {
            kcer_token.import_pkcs12_cert(
                pkcs12_blob,
                password,
                hardware_backed,
                mark_as_migrated,
                callback,
            )
        });
    }

    /// `KcerImpl::RemoveKeyAndCerts`.
    fn remove_key_and_certs(self: &Rc<Self>, key: PrivateKeyHandle, callback: StatusCallback) {
        if self.is_initializing() {
            return self.queue(move |this| this.remove_key_and_certs(key, callback));
        }
        self.on_key_token(key, move |this, key_or_error| {
            this.remove_key_and_certs_with_token(callback, key_or_error)
        });
    }

    /// `KcerImpl::RemoveCert`.
    fn remove_cert(self: &Rc<Self>, cert: CertRef, callback: StatusCallback) {
        if self.is_initializing() {
            return self.queue(move |this| this.remove_cert(cert, callback));
        }
        // The C++ checks `!cert` here, and the token is the one of the certificate.
        let token = cert.get_token();
        self.call_token(token, callback, move |kcer_token, callback| {
            kcer_token.remove_cert(cert, callback)
        });
    }

    /// `KcerImpl::ListKeys`. The replies of the tokens are merged.
    fn list_keys(self: &Rc<Self>, tokens: BTreeSet<Token>, callback: ListKeysCallback) {
        if self.is_initializing() {
            return self.queue(move |this| this.list_keys(tokens, callback));
        }
        if tokens.is_empty() {
            return callback(Vec::new(), BTreeMap::new());
        }
        let merger =
            TokenResultsMerger::<PublicKey>::create(results_to_receive(tokens.len()), callback);
        for token in tokens {
            let callback_for_token = merger.get_callback(token);
            self.call_token(token, callback_for_token, |kcer_token, callback| {
                kcer_token.list_keys(callback)
            });
        }
    }

    /// `KcerImpl::ListCerts`. The replies of the tokens are merged.
    fn list_certs(self: &Rc<Self>, tokens: BTreeSet<Token>, callback: ListCertsCallback) {
        if self.is_initializing() {
            return self.queue(move |this| this.list_certs(tokens, callback));
        }
        if tokens.is_empty() {
            return callback(Vec::new(), BTreeMap::new());
        }
        let merger =
            TokenResultsMerger::<CertRef>::create(results_to_receive(tokens.len()), callback);
        for token in tokens {
            let callback_for_token = merger.get_callback(token);
            self.call_token(token, callback_for_token, |kcer_token, callback| {
                kcer_token.list_certs(callback)
            });
        }
    }

    /// `KcerImpl::DoesPrivateKeyExist`. A key without a token is searched for on
    /// every token.
    fn does_private_key_exist(
        self: &Rc<Self>,
        key: PrivateKeyHandle,
        callback: DoesKeyExistCallback,
    ) {
        if self.is_initializing() {
            return self.queue(move |this| this.does_private_key_exist(key, callback));
        }
        if key.get_token_internal().is_some() {
            return self.call_key_token(key, callback, |kcer_token, key, callback| {
                kcer_token.does_private_key_exist(key, callback)
            });
        }
        let weak = Rc::downgrade(self);
        let on_find_key_done: FindKeyCallback = Box::new(move |find_key_result| {
            if let Some(this) = weak.upgrade() {
                this.does_private_key_exist_with_token(callback, find_key_result);
            }
        });
        self.find_key_token(false, key, on_find_key_done);
    }

    /// `KcerImpl::Sign`.
    fn sign(
        self: &Rc<Self>,
        key: PrivateKeyHandle,
        signing_scheme: SigningScheme,
        data: DataToSign,
        callback: SignCallback,
    ) {
        if self.is_initializing() {
            return self.queue(move |this| this.sign(key, signing_scheme, data, callback));
        }
        self.on_key_token(key, move |this, key_or_error| {
            this.sign_with_token(signing_scheme, data, callback, key_or_error)
        });
    }

    /// `KcerImpl::SignRsaPkcs1Raw`.
    fn sign_rsa_pkcs1_raw(
        self: &Rc<Self>,
        key: PrivateKeyHandle,
        digest_with_prefix: DigestWithPrefix,
        callback: SignCallback,
    ) {
        if self.is_initializing() {
            return self
                .queue(move |this| this.sign_rsa_pkcs1_raw(key, digest_with_prefix, callback));
        }
        self.on_key_token(key, move |this, key_or_error| {
            this.sign_rsa_pkcs1_raw_with_token(digest_with_prefix, callback, key_or_error)
        });
    }

    /// `KcerImpl::GetAvailableTokens`. The reply is posted to the UI thread.
    fn get_available_tokens(self: &Rc<Self>, callback: GetAvailableTokensCallback) {
        if self.is_initializing() {
            return self.queue(move |this| this.get_available_tokens(callback));
        }
        let tokens = self.get_current_tokens();
        let _ = self.ui_task_runner.post(move || callback(tokens));
    }

    /// `KcerImpl::GetTokenInfo`.
    fn get_token_info(self: &Rc<Self>, token: Token, callback: GetTokenInfoCallback) {
        if self.is_initializing() {
            return self.queue(move |this| this.get_token_info(token, callback));
        }
        self.call_token(token, callback, |kcer_token, callback| {
            kcer_token.get_token_info(callback)
        });
    }

    /// `KcerImpl::GetKeyInfo`.
    fn get_key_info(self: &Rc<Self>, key: PrivateKeyHandle, callback: GetKeyInfoCallback) {
        if self.is_initializing() {
            return self.queue(move |this| this.get_key_info(key, callback));
        }
        self.on_key_token(key, move |this, key_or_error| {
            this.get_key_info_with_token(callback, key_or_error)
        });
    }

    /// `KcerImpl::GetKeyPermissions`.
    fn get_key_permissions(
        self: &Rc<Self>,
        key: PrivateKeyHandle,
        callback: GetKeyPermissionsCallback<T::KeyPermissions>,
    ) {
        if self.is_initializing() {
            return self.queue(move |this| this.get_key_permissions(key, callback));
        }
        self.on_key_token(key, move |this, key_or_error| {
            this.get_key_permissions_with_token(callback, key_or_error)
        });
    }

    /// `KcerImpl::GetCertProvisioningProfileId`.
    fn get_cert_provisioning_profile_id(
        self: &Rc<Self>,
        key: PrivateKeyHandle,
        callback: GetCertProvisioningProfileIdCallback,
    ) {
        if self.is_initializing() {
            return self.queue(move |this| this.get_cert_provisioning_profile_id(key, callback));
        }
        self.on_key_token(key, move |this, key_or_error| {
            this.get_cert_provisioning_profile_id_with_token(callback, key_or_error)
        });
    }

    /// `KcerImpl::GetBrowserEnterpriseClientCertTag`.
    fn get_browser_enterprise_client_cert_tag(
        self: &Rc<Self>,
        key: PrivateKeyHandle,
        callback: GetBrowserEnterpriseClientCertTagCallback,
    ) {
        if self.is_initializing() {
            return self
                .queue(move |this| this.get_browser_enterprise_client_cert_tag(key, callback));
        }
        self.on_key_token(key, move |this, key_or_error| {
            this.get_browser_enterprise_client_cert_tag_with_token(callback, key_or_error)
        });
    }

    /// `KcerImpl::SetKeyNickname`.
    fn set_key_nickname(
        self: &Rc<Self>,
        key: PrivateKeyHandle,
        nickname: String,
        callback: StatusCallback,
    ) {
        if self.is_initializing() {
            return self.queue(move |this| this.set_key_nickname(key, nickname, callback));
        }
        self.on_key_token(key, move |this, key_or_error| {
            this.set_key_nickname_with_token(nickname, callback, key_or_error)
        });
    }

    /// `KcerImpl::SetKeyPermissions`.
    fn set_key_permissions(
        self: &Rc<Self>,
        key: PrivateKeyHandle,
        key_permissions: T::KeyPermissions,
        callback: StatusCallback,
    ) {
        if self.is_initializing() {
            return self
                .queue(move |this| this.set_key_permissions(key, key_permissions, callback));
        }
        self.on_key_token(key, move |this, key_or_error| {
            this.set_key_permissions_with_token(key_permissions, callback, key_or_error)
        });
    }

    /// `KcerImpl::SetCertProvisioningProfileId`.
    fn set_cert_provisioning_profile_id(
        self: &Rc<Self>,
        key: PrivateKeyHandle,
        profile_id: String,
        callback: StatusCallback,
    ) {
        if self.is_initializing() {
            return self.queue(move |this| {
                this.set_cert_provisioning_profile_id(key, profile_id, callback)
            });
        }
        self.on_key_token(key, move |this, key_or_error| {
            this.set_cert_provisioning_profile_id_with_token(profile_id, callback, key_or_error)
        });
    }

    /// `KcerImpl::SetBrowserEnterpriseClientCertTag`.
    fn set_browser_enterprise_client_cert_tag(
        self: &Rc<Self>,
        key: PrivateKeyHandle,
        callback: StatusCallback,
    ) {
        if self.is_initializing() {
            return self
                .queue(move |this| this.set_browser_enterprise_client_cert_tag(key, callback));
        }
        self.on_key_token(key, move |this, key_or_error| {
            this.set_browser_enterprise_client_cert_tag_with_token(callback, key_or_error)
        });
    }
}

/// `Kcer`. Each method forwards to the shared state, which holds the queue and
/// the tokens.
impl<T: KcerToken + 'static> Kcer for KcerImpl<T> {
    type KeyPermissions = T::KeyPermissions;

    fn add_observer(&mut self, callback: Box<dyn Fn()>) -> Subscription {
        self.shared.notifier.add_observer(move |_| callback())
    }

    fn generate_rsa_key(
        &mut self,
        token: Token,
        modulus_length_bits: RsaModulusLength,
        hardware_backed: bool,
        callback: GenerateKeyCallback,
    ) {
        self.shared
            .generate_rsa_key(token, modulus_length_bits, hardware_backed, callback)
    }

    fn generate_ec_key(
        &mut self,
        token: Token,
        curve: EllipticCurve,
        hardware_backed: bool,
        callback: GenerateKeyCallback,
    ) {
        self.shared
            .generate_ec_key(token, curve, hardware_backed, callback)
    }

    fn import_key(
        &mut self,
        token: Token,
        pkcs8_private_key_info_der: Pkcs8PrivateKeyInfoDer,
        callback: ImportKeyCallback,
    ) {
        self.shared
            .import_key(token, pkcs8_private_key_info_der, callback)
    }

    fn import_cert_from_bytes(
        &mut self,
        token: Token,
        cert_der: CertDer,
        callback: StatusCallback,
    ) {
        self.shared
            .import_cert_from_bytes(token, cert_der, callback)
    }

    fn import_x509_cert(
        &mut self,
        token: Token,
        cert: Arc<dyn X509Certificate>,
        callback: StatusCallback,
    ) {
        self.shared.import_x509_cert(token, cert, callback)
    }

    fn import_pkcs12_cert(
        &mut self,
        token: Token,
        pkcs12_blob: Pkcs12Blob,
        password: String,
        hardware_backed: bool,
        mark_as_migrated: bool,
        callback: StatusCallback,
    ) {
        self.shared.import_pkcs12_cert(
            token,
            pkcs12_blob,
            password,
            hardware_backed,
            mark_as_migrated,
            callback,
        )
    }

    /// `KcerImpl::ExportPkcs12Cert`. The C++ body only has a note that it is not
    /// yet written, and it does nothing, so the callback is dropped and never runs.
    fn export_pkcs12_cert(&mut self, _cert: CertRef, _callback: ExportPkcs12Callback) {}

    fn remove_key_and_certs(&mut self, key: PrivateKeyHandle, callback: StatusCallback) {
        self.shared.remove_key_and_certs(key, callback)
    }

    fn remove_cert(&mut self, cert: CertRef, callback: StatusCallback) {
        self.shared.remove_cert(cert, callback)
    }

    fn list_keys(&mut self, tokens: BTreeSet<Token>, callback: ListKeysCallback) {
        self.shared.list_keys(tokens, callback)
    }

    fn list_certs(&mut self, tokens: BTreeSet<Token>, callback: ListCertsCallback) {
        self.shared.list_certs(tokens, callback)
    }

    fn does_private_key_exist(&mut self, key: PrivateKeyHandle, callback: DoesKeyExistCallback) {
        self.shared.does_private_key_exist(key, callback)
    }

    fn sign(
        &mut self,
        key: PrivateKeyHandle,
        signing_scheme: SigningScheme,
        data: DataToSign,
        callback: SignCallback,
    ) {
        self.shared.sign(key, signing_scheme, data, callback)
    }

    fn sign_rsa_pkcs1_raw(
        &mut self,
        key: PrivateKeyHandle,
        digest_with_prefix: DigestWithPrefix,
        callback: SignCallback,
    ) {
        self.shared
            .sign_rsa_pkcs1_raw(key, digest_with_prefix, callback)
    }

    fn get_available_tokens(&mut self, callback: GetAvailableTokensCallback) {
        self.shared.get_available_tokens(callback)
    }

    fn get_token_info(&mut self, token: Token, callback: GetTokenInfoCallback) {
        self.shared.get_token_info(token, callback)
    }

    fn get_key_info(&mut self, key: PrivateKeyHandle, callback: GetKeyInfoCallback) {
        self.shared.get_key_info(key, callback)
    }

    fn get_key_permissions(
        &mut self,
        key: PrivateKeyHandle,
        callback: GetKeyPermissionsCallback<T::KeyPermissions>,
    ) {
        self.shared.get_key_permissions(key, callback)
    }

    fn get_cert_provisioning_profile_id(
        &mut self,
        key: PrivateKeyHandle,
        callback: GetCertProvisioningProfileIdCallback,
    ) {
        self.shared.get_cert_provisioning_profile_id(key, callback)
    }

    fn get_browser_enterprise_client_cert_tag(
        &mut self,
        key: PrivateKeyHandle,
        callback: GetBrowserEnterpriseClientCertTagCallback,
    ) {
        self.shared
            .get_browser_enterprise_client_cert_tag(key, callback)
    }

    fn set_key_nickname(
        &mut self,
        key: PrivateKeyHandle,
        nickname: String,
        callback: StatusCallback,
    ) {
        self.shared.set_key_nickname(key, nickname, callback)
    }

    fn set_key_permissions(
        &mut self,
        key: PrivateKeyHandle,
        key_permissions: T::KeyPermissions,
        callback: StatusCallback,
    ) {
        self.shared
            .set_key_permissions(key, key_permissions, callback)
    }

    fn set_cert_provisioning_profile_id(
        &mut self,
        key: PrivateKeyHandle,
        profile_id: String,
        callback: StatusCallback,
    ) {
        self.shared
            .set_cert_provisioning_profile_id(key, profile_id, callback)
    }

    fn set_browser_enterprise_client_cert_tag(
        &mut self,
        key: PrivateKeyHandle,
        callback: StatusCallback,
    ) {
        self.shared
            .set_browser_enterprise_client_cert_tag(key, callback)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromeos_ash_s13::kcer::kcer_token::{TokenListCertsCallback, TokenListKeysCallback};
    use chromeos_ash_s13::kcer::{DataToSign, PublicKeySpki, Signature, SigningScheme, TokenInfo};
    use std::cell::RefCell;

    /// A token that holds a key or not, and answers the requests that the tests
    /// use. The requests that the tests do not use give `NotImplemented`.
    #[derive(Default)]
    struct FakeToken {
        has_key: bool,
    }

    impl KcerToken for FakeToken {
        type ChapsSlotId = ();
        type NssSlot = ();
        type KeyPermissions = u32;

        /// The fake is never asked for its own weak pointer, because the token
        /// is inside a `RefCell`. KcerImpl does not call this method.
        fn get_weak_ptr(&self) -> Weak<Self> {
            Weak::new()
        }

        fn generate_rsa_key(
            &mut self,
            _: RsaModulusLength,
            _: bool,
            callback: GenerateKeyCallback,
        ) {
            callback(Err(Error::NotImplemented))
        }

        fn generate_ec_key(&mut self, _: EllipticCurve, _: bool, callback: GenerateKeyCallback) {
            callback(Err(Error::NotImplemented))
        }

        fn import_key(&mut self, _: Pkcs8PrivateKeyInfoDer, callback: ImportKeyCallback) {
            callback(Err(Error::NotImplemented))
        }

        fn import_cert_from_bytes(&mut self, _: CertDer, callback: StatusCallback) {
            callback(Err(Error::NotImplemented))
        }

        fn import_pkcs12_cert(
            &mut self,
            _: Pkcs12Blob,
            _: String,
            _: bool,
            _: bool,
            callback: StatusCallback,
        ) {
            callback(Err(Error::NotImplemented))
        }

        fn export_pkcs12_cert(&mut self, _: CertRef, callback: ExportPkcs12Callback) {
            callback(Err(Error::NotImplemented))
        }

        fn remove_key_and_certs(&mut self, _: PrivateKeyHandle, callback: StatusCallback) {
            callback(Err(Error::NotImplemented))
        }

        fn remove_cert(&mut self, _: CertRef, callback: StatusCallback) {
            callback(Err(Error::NotImplemented))
        }

        fn list_keys(&mut self, callback: TokenListKeysCallback) {
            callback(Ok(Vec::new()))
        }

        fn list_certs(&mut self, callback: TokenListCertsCallback) {
            callback(Ok(Vec::new()))
        }

        fn does_private_key_exist(&mut self, _: PrivateKeyHandle, callback: DoesKeyExistCallback) {
            callback(Ok(self.has_key))
        }

        fn sign(
            &mut self,
            _: PrivateKeyHandle,
            _: SigningScheme,
            data: DataToSign,
            callback: SignCallback,
        ) {
            callback(Ok(Signature(data.0)))
        }

        fn sign_rsa_pkcs1_raw(
            &mut self,
            _: PrivateKeyHandle,
            _: DigestWithPrefix,
            callback: SignCallback,
        ) {
            callback(Err(Error::NotImplemented))
        }

        fn get_token_info(&mut self, callback: GetTokenInfoCallback) {
            callback(Ok(TokenInfo {
                pkcs11_id: 7,
                token_name: "fake".to_string(),
                module_name: "fake-module".to_string(),
            }))
        }

        fn get_key_info(&mut self, _: PrivateKeyHandle, callback: GetKeyInfoCallback) {
            callback(Err(Error::NotImplemented))
        }

        fn get_key_permissions(
            &mut self,
            _: PrivateKeyHandle,
            callback: GetKeyPermissionsCallback<Self::KeyPermissions>,
        ) {
            callback(Err(Error::NotImplemented))
        }

        fn get_cert_provisioning_profile_id(
            &mut self,
            _: PrivateKeyHandle,
            callback: GetCertProvisioningProfileIdCallback,
        ) {
            callback(Err(Error::NotImplemented))
        }

        fn get_browser_enterprise_client_cert_tag(
            &mut self,
            _: PrivateKeyHandle,
            callback: GetBrowserEnterpriseClientCertTagCallback,
        ) {
            callback(Err(Error::NotImplemented))
        }

        fn set_key_nickname(&mut self, _: PrivateKeyHandle, _: String, callback: StatusCallback) {
            callback(Err(Error::NotImplemented))
        }

        fn set_key_permissions(&mut self, _: PrivateKeyHandle, _: u32, callback: StatusCallback) {
            callback(Err(Error::NotImplemented))
        }

        fn set_cert_provisioning_profile_id(
            &mut self,
            _: PrivateKeyHandle,
            _: String,
            callback: StatusCallback,
        ) {
            callback(Err(Error::NotImplemented))
        }

        fn set_browser_enterprise_client_cert_tag(
            &mut self,
            _: PrivateKeyHandle,
            callback: StatusCallback,
        ) {
            callback(Err(Error::NotImplemented))
        }
    }

    type Slot<V> = Rc<RefCell<Option<V>>>;

    fn slot<V>() -> Slot<V> {
        Rc::new(RefCell::new(None))
    }

    /// Runs both queues until nothing is left, twice, so that a reply posted to
    /// the UI queue by a token task is delivered too.
    fn run(ui: &TaskQueue, tokens: &TaskQueue) {
        for _ in 0..2 {
            tokens.run_until_idle();
            ui.run_until_idle();
        }
    }

    fn keyless_key() -> PrivateKeyHandle {
        PrivateKeyHandle::from_spki(PublicKeySpki(vec![1, 2, 3]))
    }

    #[test]
    fn requests_wait_for_initialize() {
        let ui = Rc::new(TaskQueue::default());
        let tokens = Rc::new(TaskQueue::default());
        let user = Rc::new(RefCell::new(FakeToken::default()));
        let mut kcer = KcerImpl::new(Rc::clone(&ui));
        let answer = slot::<BTreeSet<Token>>();
        let answer_for_callback = Rc::clone(&answer);
        kcer.get_available_tokens(Box::new(move |tokens| {
            *answer_for_callback.borrow_mut() = Some(tokens);
        }));
        run(&ui, &tokens);
        assert!(answer.borrow().is_none());

        kcer.initialize(Rc::clone(&tokens), Rc::downgrade(&user), Weak::new());
        run(&ui, &tokens);
        assert_eq!(answer.borrow().clone(), Some(BTreeSet::from([Token::User])));
    }

    #[test]
    #[should_panic(expected = "Initialize can only be called once")]
    fn initialize_twice_panics() {
        let ui = Rc::new(TaskQueue::default());
        let tokens = Rc::new(TaskQueue::default());
        let mut kcer = KcerImpl::<FakeToken>::new(ui);
        kcer.initialize(Rc::clone(&tokens), Weak::new(), Weak::new());
        kcer.initialize(tokens, Weak::new(), Weak::new());
    }

    #[test]
    fn keyless_sign_finds_the_only_token_and_signs_there() {
        let ui = Rc::new(TaskQueue::default());
        let tokens = Rc::new(TaskQueue::default());
        let user = Rc::new(RefCell::new(FakeToken { has_key: true }));
        let mut kcer = KcerImpl::new(Rc::clone(&ui));
        kcer.initialize(Rc::clone(&tokens), Rc::downgrade(&user), Weak::new());

        let answer = slot::<Result<Signature, Error>>();
        let answer_for_callback = Rc::clone(&answer);
        kcer.sign(
            keyless_key(),
            SigningScheme::RsaPkcs1Sha256,
            DataToSign(vec![9, 8]),
            Box::new(move |result| *answer_for_callback.borrow_mut() = Some(result)),
        );
        run(&ui, &tokens);
        assert_eq!(answer.borrow_mut().take(), Some(Ok(Signature(vec![9, 8]))));
    }

    #[test]
    fn keyless_request_fails_without_tokens() {
        let ui = Rc::new(TaskQueue::default());
        let tokens = Rc::new(TaskQueue::default());
        let mut kcer = KcerImpl::<FakeToken>::new(Rc::clone(&ui));
        kcer.initialize(Rc::clone(&tokens), Weak::new(), Weak::new());

        let answer = slot::<Result<Signature, Error>>();
        let answer_for_callback = Rc::clone(&answer);
        kcer.sign(
            keyless_key(),
            SigningScheme::RsaPkcs1Sha256,
            DataToSign(vec![1]),
            Box::new(move |result| *answer_for_callback.borrow_mut() = Some(result)),
        );
        run(&ui, &tokens);
        assert_eq!(
            answer.borrow_mut().take(),
            Some(Err(Error::TokenIsNotAvailable))
        );
    }

    #[test]
    fn does_private_key_exist_searches_every_token() {
        let ui = Rc::new(TaskQueue::default());
        let tokens = Rc::new(TaskQueue::default());
        let user = Rc::new(RefCell::new(FakeToken { has_key: false }));
        let device = Rc::new(RefCell::new(FakeToken { has_key: true }));
        let mut kcer = KcerImpl::new(Rc::clone(&ui));
        kcer.initialize(
            Rc::clone(&tokens),
            Rc::downgrade(&user),
            Rc::downgrade(&device),
        );

        let answer = slot::<Result<bool, Error>>();
        let answer_for_callback = Rc::clone(&answer);
        kcer.does_private_key_exist(
            keyless_key(),
            Box::new(move |result| *answer_for_callback.borrow_mut() = Some(result)),
        );
        run(&ui, &tokens);
        assert_eq!(answer.borrow_mut().take(), Some(Ok(true)));
    }

    #[test]
    fn list_keys_reports_the_token_that_is_missing() {
        let ui = Rc::new(TaskQueue::default());
        let tokens = Rc::new(TaskQueue::default());
        let user = Rc::new(RefCell::new(FakeToken::default()));
        let mut kcer = KcerImpl::new(Rc::clone(&ui));
        kcer.initialize(Rc::clone(&tokens), Rc::downgrade(&user), Weak::new());

        let answer = slot::<BTreeMap<Token, Error>>();
        let answer_for_callback = Rc::clone(&answer);
        kcer.list_keys(
            BTreeSet::from([Token::User, Token::Device]),
            Box::new(move |keys, errors| {
                assert!(keys.is_empty());
                *answer_for_callback.borrow_mut() = Some(errors);
            }),
        );
        run(&ui, &tokens);
        let errors = answer.borrow_mut().take();
        assert_eq!(
            errors,
            Some(BTreeMap::from([(
                Token::Device,
                Error::TokenIsNotAvailable
            )]))
        );
    }

    #[test]
    fn token_info_comes_from_the_named_token() {
        let ui = Rc::new(TaskQueue::default());
        let tokens = Rc::new(TaskQueue::default());
        let device = Rc::new(RefCell::new(FakeToken::default()));
        let mut kcer = KcerImpl::new(Rc::clone(&ui));
        kcer.initialize(Rc::clone(&tokens), Weak::new(), Rc::downgrade(&device));

        let answer = slot::<Result<TokenInfo, Error>>();
        let answer_for_callback = Rc::clone(&answer);
        kcer.get_token_info(
            Token::Device,
            Box::new(move |result| *answer_for_callback.borrow_mut() = Some(result)),
        );
        run(&ui, &tokens);
        let info = answer.borrow_mut().take().and_then(Result::ok);
        assert_eq!(info.map(|info| info.pkcs11_id), Some(7));
    }
}
