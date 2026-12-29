// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/service/sync_service_crypto.{h,cc}`.
//!
//! `SyncServiceCrypto` is the part of the sync service that handles
//! encryption: the required user action, the passphrase state and the trusted
//! vault keys. It is always held in an `Rc`. It registers itself with the
//! trusted vault client, and its asynchronous callbacks hold a `Weak` to it.
//!
//! The C++ `WeakPtrFactory` is replaced by a counter. [`SyncServiceCrypto::reset`]
//! increments it, so the callbacks bound before the reset do nothing, as the
//! invalidated weak pointers of the C++ code do.
//!
//! Every method takes `&self`, and the state is in a `RefCell`. No borrow of
//! that state is held while the delegate, the engine or a callback is called,
//! so a call back into this object from those does not panic.
//!
//! The trusted vault client is different. Its `RefCell` is borrowed mutably for
//! the whole of each call to the client (`can_enroll`, `enroll`, `fetch_keys`,
//! and the others), because the client's methods take `&mut self`. A client may
//! run a callback, or notify its observers, before the call returns. Such a
//! callback does not continue inside the call: its continuation is queued and
//! runs when the call has returned, so it can call the client again without a
//! borrow conflict. A client must call its observers outside of its own calls,
//! because an observer calls back into the client.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, Time};
use components_services_s1::os_crypt_async::common::encryptor::Encryptor;
use components_signin_s5::account_info::CoreAccountInfo;
use components_sync_base_2::data_type::{always_encrypted_user_types, DataTypeSet};
use components_sync_s1::base::custom_passphrase_bootstrap_token::CustomPassphraseBootstrapToken;
use components_sync_s1::base::passphrase_enums::{is_explicit_passphrase, PassphraseType};
use components_sync_s1::engine::sync_encryption_handler::SyncEncryptionHandlerObserver;
use components_sync_s14::engine::sync_engine::SyncEngine;
use components_sync_s2::engine::sync_status::SyncStatus;
use components_sync_s2::service::trusted_vault_histograms::record_trusted_vault_histogram_boolean_with_migration_suffix;
use components_sync_s3::engine::cryptographer::Cryptographer;
use components_sync_s3::engine::required_passphrase_verifier::RequiredPassphraseVerifier;
use components_sync_s3::service::data_type_encryption_handler::DataTypeEncryptionHandler;
use components_trusted_vault_s1::trusted_vault_client::{
    TrustedVaultClient, TrustedVaultClientObserver, TrustedVaultUserActionTriggerForUma,
};
use components_trusted_vault_s1::trusted_vault_key_and_version::TrustedVaultKeyAndVersion;

/// `SyncTrustedVaultCanEnrollOutcome`. The values are persisted to logs, so
/// they must not be renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum SyncTrustedVaultCanEnrollOutcome {
    Eligible = 0,
    NotEligibleInClient = 1,
    LocalSyncEnabled = 2,
    NotSignedIn = 3,
    TransportPaused = 4,
    TransportDisabled = 5,
    TransportInitializing = 6,
    AlreadyTrustedVaultPassphrase = 7,
    NonKeystorePassphrase = 8,
    AccountCapabilityFalse = 9,
    AccountCapabilityUnknown = 10,
    CryptoUserActionRequired = 11,
    SyncReset = 12,
}

/// `SyncTrustedVaultEnrollOutcome`. The values are persisted to logs, so they
/// must not be renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum SyncTrustedVaultEnrollOutcome {
    Success = 0,
    ClientEnrollmentFailed = 1,
    PassphraseTransitionFailed = 2,
    LocalSyncEnabled = 3,
    NotSignedIn = 4,
    TransportPaused = 5,
    TransportDisabled = 6,
    TransportInitializing = 7,
    AlreadyTrustedVaultPassphrase = 8,
    NonKeystorePassphrase = 9,
    AccountCapabilityFalse = 10,
    AccountCapabilityUnknown = 11,
    CryptoUserActionRequired = 12,
    SyncReset = 13,
}

/// `Invoked upon completion of IsTrustedVaultEnrollmentPossible()`.
pub type CanEnrollCallback = Box<dyn FnOnce(SyncTrustedVaultCanEnrollOutcome)>;
/// `Invoked upon completion of EnrollInTrustedVault()`.
pub type EnrollCallback = Box<dyn FnOnce(SyncTrustedVaultEnrollOutcome)>;

/// `SyncServiceCrypto::Delegate`: the owner of the crypto state, which is told
/// about the changes.
pub trait Delegate {
    fn crypto_state_changed(&self);
    fn crypto_required_user_action_changed(&self);
    fn reconfigure_data_types_due_to_crypto(&self);
    fn passphrase_type_changed(&self, passphrase_type: PassphraseType);
    fn get_passphrase_type(&self) -> Option<PassphraseType>;
    fn set_encryption_bootstrap_token(
        &self,
        bootstrap_token: &CustomPassphraseBootstrapToken,
        encryptor: &Encryptor,
    );
    fn get_encryption_bootstrap_token(
        &self,
        encryptor: &Encryptor,
    ) -> CustomPassphraseBootstrapToken;
}

/// The calls that `SyncServiceCrypto` makes on the sync engine. Every
/// [`SyncEngine`] implements it. Tests implement it with a fake engine.
pub trait CryptoSyncEngine {
    fn set_encryption_passphrase(&mut self, passphrase: &str);
    fn set_trusted_vault_encryption_passphrase(
        &mut self,
        key: &[u8],
        version: i32,
        done_cb: Box<dyn FnOnce(bool)>,
    );
    fn set_decryption_passphrase(&mut self, passphrase: &str);
    fn set_decryption_bootstrap_token(&mut self, bootstrap_token: &CustomPassphraseBootstrapToken);
    fn add_trusted_vault_decryption_keys(&mut self, keys: &[Vec<u8>], done_cb: Box<dyn FnOnce()>);
    fn get_detailed_status(&self) -> &SyncStatus;
}

impl<E: SyncEngine> CryptoSyncEngine for E {
    fn set_encryption_passphrase(&mut self, passphrase: &str) {
        SyncEngine::set_encryption_passphrase(self, passphrase);
    }

    fn set_trusted_vault_encryption_passphrase(
        &mut self,
        key: &[u8],
        version: i32,
        done_cb: Box<dyn FnOnce(bool)>,
    ) {
        SyncEngine::set_trusted_vault_encryption_passphrase(self, key, version, done_cb);
    }

    fn set_decryption_passphrase(&mut self, passphrase: &str) {
        SyncEngine::set_decryption_passphrase(self, passphrase);
    }

    fn set_decryption_bootstrap_token(&mut self, bootstrap_token: &CustomPassphraseBootstrapToken) {
        SyncEngine::set_decryption_bootstrap_token(self, bootstrap_token);
    }

    fn add_trusted_vault_decryption_keys(&mut self, keys: &[Vec<u8>], done_cb: Box<dyn FnOnce()>) {
        SyncEngine::add_trusted_vault_decryption_keys(self, keys, done_cb);
    }

    fn get_detailed_status(&self) -> &SyncStatus {
        SyncEngine::get_detailed_status(self)
    }
}

/// `SyncServiceCrypto::RequiredUserAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RequiredUserAction {
    UnknownDuringInitialization,
    /// `kNone`.
    NoAction,
    PassphraseRequired,
    /// A silent attempt to fetch trusted vault keys is in progress before
    /// prompting the user.
    FetchingTrustedVaultKeys,
    /// A silent attempt is completed and user action is definitely required to
    /// retrieve trusted vault keys.
    TrustedVaultKeyRequired,
    /// The need for user action has already been surfaced to the UI, but an
    /// ongoing fetch may resolve the issue.
    TrustedVaultKeyRequiredButFetching,
    /// No keys are required locally, but user action is recommended to improve
    /// recoverability.
    TrustedVaultRecoverabilityDegraded,
    /// Keystore keys are required to decrypt pending keys. This is not a user
    /// actionable error.
    KeystoreKeysRequired,
}

/// `SyncServiceCrypto::State`: all the mutable state, so that it can be reset
/// to its default values.
struct State<E> {
    /// Set when the engine is initialized.
    engine: Option<Rc<RefCell<E>>>,
    /// Populated when the engine is initialized.
    account_info: CoreAccountInfo,
    /// Changed only through `update_required_user_action_and_notify`.
    required_user_action: RequiredUserAction,
    /// The current set of encrypted types. Always a superset of
    /// `always_encrypted_user_types()`.
    encrypted_types: DataTypeSet,
    /// Whether everything should be encrypted.
    encrypt_everything: bool,
    /// Cached when `on_passphrase_required` is called.
    required_passphrase_verifier: Option<Box<dyn RequiredPassphraseVerifier>>,
    /// The time at which the explicit passphrase was first set, if known.
    cached_explicit_passphrase_time: Time,
    /// Set when `fetch_trusted_vault_keys` should run again once the ongoing
    /// fetch-and-add procedure completes.
    deferred_trusted_vault_fetch_keys_pending: bool,
    /// Callbacks waiting for an in-flight `can_enroll` operation. `Some` only
    /// while such an operation is in flight.
    ongoing_can_enroll_callbacks: Option<Vec<CanEnrollCallback>>,
    /// Callbacks waiting for an in-flight `enroll` operation. `Some` only while
    /// such an operation is in flight.
    ongoing_enroll_callbacks: Option<Vec<EnrollCallback>>,
}

impl<E> Default for State<E> {
    fn default() -> Self {
        Self {
            engine: None,
            account_info: CoreAccountInfo::default(),
            required_user_action: RequiredUserAction::UnknownDuringInitialization,
            encrypted_types: always_encrypted_user_types(),
            encrypt_everything: false,
            required_passphrase_verifier: None,
            cached_explicit_passphrase_time: Time::default(),
            deferred_trusted_vault_fetch_keys_pending: false,
            ongoing_can_enroll_callbacks: None,
            ongoing_enroll_callbacks: None,
        }
    }
}

/// `SyncServiceCrypto`: the encryption part of the sync service.
pub struct SyncServiceCrypto<E: CryptoSyncEngine + 'static> {
    /// A weak reference to this object, for the callbacks it hands out.
    self_weak: Weak<Self>,
    delegate: Rc<dyn Delegate>,
    trusted_vault_client: Rc<RefCell<dyn TrustedVaultClient<AccountInfo = CoreAccountInfo>>>,
    /// The queue on which the asynchronous notifications of this object run.
    task_queue: Rc<TaskQueue>,
    histograms: Histograms,
    clock: Rc<dyn Clock>,
    /// May be `None` if OSCryptAsync is not used.
    encryptor: RefCell<Option<Rc<Encryptor>>>,
    state: RefCell<State<E>>,
    /// Incremented by `reset`. Callbacks made in an earlier epoch do nothing.
    epoch: Cell<u64>,
    initial_trusted_vault_recoverability_logged_to_uma: Cell<bool>,
    /// The continuations of client callbacks, which wait until the client call
    /// in progress has returned (see [`SyncServiceCrypto::call_client`]).
    deferred: RefCell<VecDeque<Box<dyn FnOnce()>>>,
    /// The number of calls to the trusted vault client in progress.
    client_calls_in_progress: Cell<u32>,
}

/// Returns true for the required user actions that allow trusted vault
/// enrollment (`RequiredUserActionAllowsTrustedVaultEnrollment`).
fn required_user_action_allows_trusted_vault_enrollment(action: RequiredUserAction) -> bool {
    matches!(action, RequiredUserAction::NoAction)
}

impl<E: CryptoSyncEngine + 'static> SyncServiceCrypto<E> {
    /// Creates the object and registers it as an observer of
    /// `trusted_vault_client`. `delegate` and `trusted_vault_client` must
    /// outlive this object, as in the C++ code.
    ///
    /// The C++ code posts to `SequencedTaskRunner::GetCurrentDefault()`. Here
    /// the posting queue is passed in.
    pub fn new(
        delegate: Rc<dyn Delegate>,
        trusted_vault_client: Rc<RefCell<dyn TrustedVaultClient<AccountInfo = CoreAccountInfo>>>,
        task_queue: Rc<TaskQueue>,
        histograms: Histograms,
        clock: Rc<dyn Clock>,
    ) -> Rc<Self> {
        let this = Rc::new_cyclic(|weak| Self {
            self_weak: weak.clone(),
            delegate,
            trusted_vault_client: Rc::clone(&trusted_vault_client),
            task_queue,
            histograms,
            clock,
            encryptor: RefCell::new(None),
            state: RefCell::new(State::default()),
            epoch: Cell::new(0),
            initial_trusted_vault_recoverability_logged_to_uma: Cell::new(false),
            deferred: RefCell::new(VecDeque::new()),
            client_calls_in_progress: Cell::new(0),
        });
        let observer: Rc<dyn TrustedVaultClientObserver> = this.clone();
        trusted_vault_client.borrow_mut().add_observer(&observer);
        this
    }

    /// Sets the encryptor. It must be set before any method that encrypts or
    /// decrypts is called.
    pub fn set_encryptor(&self, encryptor: Rc<Encryptor>) {
        *self.encryptor.borrow_mut() = Some(encryptor);
    }

    /// Returns the encryptor, if one was set.
    pub fn get_encryptor(&self) -> Option<Rc<Encryptor>> {
        self.encryptor.borrow().clone()
    }

    /// `Reset`: clears the state. The callbacks that are still waiting are
    /// run with `SyncReset` on the task queue.
    pub fn reset(&self) {
        let (can_enroll_callbacks, enroll_callbacks, old_state) = {
            let mut state = self.state.borrow_mut();
            let can_enroll_callbacks = state.ongoing_can_enroll_callbacks.take();
            let enroll_callbacks = state.ongoing_enroll_callbacks.take();
            self.epoch.set(self.epoch.get().wrapping_add(1));
            let old_state = std::mem::take(&mut *state);
            (can_enroll_callbacks, enroll_callbacks, old_state)
        };
        // Dropping the old state can run code, so it is dropped after the
        // borrow ends.
        drop(old_state);
        if let Some(callbacks) = can_enroll_callbacks {
            self.task_queue.post(move || {
                for callback in callbacks {
                    callback(SyncTrustedVaultCanEnrollOutcome::SyncReset);
                }
            });
        }
        if let Some(callbacks) = enroll_callbacks {
            self.task_queue.post(move || {
                for callback in callbacks {
                    callback(SyncTrustedVaultEnrollOutcome::SyncReset);
                }
            });
        }
    }

    /// `StopObservingTrustedVaultClient`.
    pub fn stop_observing_trusted_vault_client(&self) {
        if let Some(this) = self.self_weak.upgrade() {
            let observer: Rc<dyn TrustedVaultClientObserver> = this;
            self.call_client(|client| client.remove_observer(&observer));
        }
    }

    /// `GetExplicitPassphraseTime`.
    pub fn get_explicit_passphrase_time(&self) -> Time {
        self.state.borrow().cached_explicit_passphrase_time
    }

    /// `IsPassphraseRequired`.
    pub fn is_passphrase_required(&self) -> bool {
        self.state.borrow().required_user_action == RequiredUserAction::PassphraseRequired
    }

    /// `IsTrustedVaultKeyRequired`.
    pub fn is_trusted_vault_key_required(&self) -> bool {
        let action = self.state.borrow().required_user_action;
        action == RequiredUserAction::TrustedVaultKeyRequired
            || action == RequiredUserAction::TrustedVaultKeyRequiredButFetching
    }

    /// `IsKeystoreKeyRequired`.
    pub fn is_keystore_key_required(&self) -> bool {
        self.state.borrow().required_user_action == RequiredUserAction::KeystoreKeysRequired
    }

    /// `IsTrustedVaultRecoverabilityDegraded`.
    pub fn is_trusted_vault_recoverability_degraded(&self) -> bool {
        self.state.borrow().required_user_action
            == RequiredUserAction::TrustedVaultRecoverabilityDegraded
    }

    /// `IsEncryptEverythingEnabled`. The engine must be set.
    pub fn is_encrypt_everything_enabled(&self) -> bool {
        let state = self.state.borrow();
        debug_assert!(state.engine.is_some(), "DCHECK(state_.engine)");
        state.encrypt_everything
    }

    /// `IsTrustedVaultEnrollmentPossible`. The engine must be set.
    pub fn is_trusted_vault_enrollment_possible(&self, callback: CanEnrollCallback) {
        let (action, account_info) = {
            let state = self.state.borrow();
            assert!(state.engine.is_some(), "CHECK(state_.engine)");
            (state.required_user_action, state.account_info.clone())
        };

        if !required_user_action_allows_trusted_vault_enrollment(action) {
            self.task_queue.post(move || {
                callback(SyncTrustedVaultCanEnrollOutcome::CryptoUserActionRequired);
            });
            return;
        }

        {
            let mut state = self.state.borrow_mut();
            if let Some(callbacks) = state.ongoing_can_enroll_callbacks.as_mut() {
                // `can_enroll()` was already invoked by an earlier request.
                callbacks.push(callback);
                return;
            }
            state.ongoing_can_enroll_callbacks = Some(vec![callback]);
        }
        let done = self.guard();
        self.call_client(|client| {
            client.can_enroll(
                &account_info,
                Box::new(move |can_enroll: bool| {
                    if let Some(this) = done() {
                        SyncServiceCrypto::defer(this, move |this| {
                            this.on_can_enroll_completed(can_enroll);
                        });
                    }
                }),
            );
        });
    }

    /// `EnrollInTrustedVault`. The engine must be set.
    pub fn enroll_in_trusted_vault(&self, callback: EnrollCallback) {
        let (action, account_info) = {
            let state = self.state.borrow();
            assert!(state.engine.is_some(), "CHECK(state_.engine)");
            (state.required_user_action, state.account_info.clone())
        };

        if !required_user_action_allows_trusted_vault_enrollment(action) {
            self.task_queue.post(move || {
                callback(SyncTrustedVaultEnrollOutcome::CryptoUserActionRequired);
            });
            return;
        }

        {
            let mut state = self.state.borrow_mut();
            if let Some(callbacks) = state.ongoing_enroll_callbacks.as_mut() {
                // `enroll()` was already invoked by an earlier request.
                callbacks.push(callback);
                return;
            }
            state.ongoing_enroll_callbacks = Some(vec![callback]);
        }
        // Half-enrolled accounts (where the security domain is already enrolled,
        // but Nigori is still on keystore passphrase) are not handled here;
        // `enroll()` will fail and callers must fall back to the web enrollment
        // flow.
        let done = self.guard();
        self.call_client(|client| {
            client.enroll(
                &account_info,
                Box::new(move |new_shared_key: &[u8], new_version: i32| {
                    if let Some(this) = done() {
                        let new_shared_key = new_shared_key.to_vec();
                        SyncServiceCrypto::defer(this, move |this| {
                            this.on_trusted_vault_client_enrolled(&new_shared_key, new_version);
                        });
                    }
                }),
            );
        });
    }

    /// `SetEncryptionPassphrase`. The engine must be set, and the passphrase
    /// must not be empty.
    ///
    /// Panics if decryption is needed, as the C++ `NOTREACHED()` does.
    pub fn set_encryption_passphrase(&self, passphrase: &str) {
        debug_assert!(!passphrase.is_empty());
        let engine = self.engine();
        let action = self.state.borrow().required_user_action;
        match action {
            RequiredUserAction::UnknownDuringInitialization
            | RequiredUserAction::NoAction
            | RequiredUserAction::TrustedVaultRecoverabilityDegraded => {}
            RequiredUserAction::PassphraseRequired
            | RequiredUserAction::FetchingTrustedVaultKeys
            | RequiredUserAction::TrustedVaultKeyRequired
            | RequiredUserAction::TrustedVaultKeyRequiredButFetching
            | RequiredUserAction::KeystoreKeysRequired => {
                // Cryptographer has pending keys.
                panic!("Can not set explicit passphrase when decryption is needed.");
            }
        }
        debug_assert!(!is_explicit_passphrase(
            self.get_passphrase_type()
                .unwrap_or(PassphraseType::KeystorePassphrase)
        ));
        engine.borrow_mut().set_encryption_passphrase(passphrase);
    }

    /// `SetDecryptionPassphrase`. The engine must be set, and the passphrase
    /// must not be empty. Returns false if the passphrase is not valid.
    pub fn set_decryption_passphrase(&self, passphrase: &str) -> bool {
        debug_assert!(!passphrase.is_empty());
        let engine = self.engine();
        let valid = {
            let mut state = self.state.borrow_mut();
            match state.required_passphrase_verifier.as_mut() {
                Some(verifier) => verifier.is_valid_decryption_passphrase(passphrase),
                None => false,
            }
        };
        if !valid {
            return false;
        }
        engine.borrow_mut().set_decryption_passphrase(passphrase);
        self.resolve_pending_keys_required_state();
        true
    }

    /// `IsTrustedVaultKeyRequiredStateKnown`.
    pub fn is_trusted_vault_key_required_state_known(&self) -> bool {
        match self.state.borrow().required_user_action {
            RequiredUserAction::UnknownDuringInitialization
            | RequiredUserAction::FetchingTrustedVaultKeys => false,
            RequiredUserAction::NoAction
            | RequiredUserAction::PassphraseRequired
            | RequiredUserAction::TrustedVaultKeyRequired
            | RequiredUserAction::TrustedVaultKeyRequiredButFetching
            | RequiredUserAction::TrustedVaultRecoverabilityDegraded
            | RequiredUserAction::KeystoreKeysRequired => true,
        }
    }

    /// `GetPassphraseType`: the passphrase type that is used for encryption.
    pub fn get_passphrase_type(&self) -> Option<PassphraseType> {
        self.delegate.get_passphrase_type()
    }

    /// `SetSyncEngine`: gives the engine, once it is initialized. It must be
    /// set only once, unless `reset` is called first.
    pub fn set_sync_engine(&self, account_info: &CoreAccountInfo, engine: Rc<RefCell<E>>) {
        let action = {
            let mut state = self.state.borrow_mut();
            assert!(state.engine.is_none(), "CHECK(!state_.engine)");
            state.account_info = account_info.clone();
            state.engine = Some(engine);
            state.required_user_action
        };

        match action {
            RequiredUserAction::NoAction => {
                // It was already established during initialization that there is
                // nothing to do. That is possible for some passphrase types, but
                // not for `TrustedVaultPassphrase`.
                debug_assert!(
                    self.get_passphrase_type() != Some(PassphraseType::TrustedVaultPassphrase)
                );
            }
            RequiredUserAction::UnknownDuringInitialization => {
                // No state change happened during engine initialization, so now
                // the state is known and no user action is required.
                self.update_required_user_action_and_notify(RequiredUserAction::NoAction);
                self.refresh_is_recoverability_degraded();
            }
            RequiredUserAction::FetchingTrustedVaultKeys => {
                // OnTrustedVaultKeyRequired() was called as part of the engine's
                // initialization.
                self.fetch_trusted_vault_keys(false, None);
            }
            RequiredUserAction::PassphraseRequired => {
                // Attempt decryption with the bootstrap token if necessary.
                self.maybe_set_decryption_key_from_bootstrap_token();
            }
            RequiredUserAction::KeystoreKeysRequired => {}
            RequiredUserAction::TrustedVaultKeyRequired
            | RequiredUserAction::TrustedVaultKeyRequiredButFetching
            | RequiredUserAction::TrustedVaultRecoverabilityDegraded => {
                // Neither keys nor the recoverability state are fetched during
                // engine initialization.
                panic!("NOTREACHED: keys are fetched only after engine initialization");
            }
        }
    }

    /// `GetEncryptionObserverProxy`: an observer that posts the calls to this
    /// object's task queue.
    pub fn get_encryption_observer_proxy(&self) -> Box<EncryptionObserverProxy<E>> {
        Box::new(EncryptionObserverProxy {
            observer: self.self_weak.clone(),
            task_queue: Rc::clone(&self.task_queue),
        })
    }

    /// The engine, which must be set (`CHECK(state_.engine)`).
    fn engine(&self) -> Rc<RefCell<E>> {
        let engine = self.state.borrow().engine.clone();
        match engine {
            Some(engine) => engine,
            None => panic!("CHECK(state_.engine): the sync engine is not set"),
        }
    }

    /// A check that the callbacks of this object still apply. It returns the
    /// object if it is alive and no `reset` happened since the call.
    fn guard(&self) -> impl Fn() -> Option<Rc<Self>> + 'static {
        let weak = self.self_weak.clone();
        let epoch = self.epoch.get();
        move || {
            let this = weak.upgrade()?;
            (this.epoch.get() == epoch).then_some(this)
        }
    }

    /// Calls the trusted vault client. The client is borrowed for the call only.
    /// The continuations that the client's callbacks queued during the call run
    /// after it has returned.
    fn call_client(
        &self,
        call: impl FnOnce(&mut dyn TrustedVaultClient<AccountInfo = CoreAccountInfo>),
    ) {
        self.client_calls_in_progress
            .set(self.client_calls_in_progress.get() + 1);
        {
            let mut client = self.trusted_vault_client.borrow_mut();
            call(&mut *client);
        }
        self.client_calls_in_progress
            .set(self.client_calls_in_progress.get() - 1);
        self.run_deferred_if_idle();
    }

    /// Queues `continuation` to run on `this`. It runs now, unless a client call
    /// is in progress, in which case it runs when that call returns.
    fn defer(this: Rc<Self>, continuation: impl FnOnce(&Self) + 'static) {
        let owner = Rc::clone(&this);
        let queued: Box<dyn FnOnce()> = Box::new(move || continuation(&owner));
        this.deferred.borrow_mut().push_back(queued);
        this.run_deferred_if_idle();
    }

    /// Runs the queued continuations, in order, unless a client call is in
    /// progress.
    fn run_deferred_if_idle(&self) {
        if self.client_calls_in_progress.get() != 0 {
            return;
        }
        loop {
            // The queue is not borrowed while a continuation runs.
            let next = self.deferred.borrow_mut().pop_front();
            match next {
                Some(continuation) => continuation(),
                None => break,
            }
        }
    }

    /// `UpdateRequiredUserActionAndNotify`.
    fn update_required_user_action_and_notify(&self, new_action: RequiredUserAction) {
        debug_assert!(new_action != RequiredUserAction::UnknownDuringInitialization);
        {
            let mut state = self.state.borrow_mut();
            if state.required_user_action == new_action {
                return;
            }
            state.required_user_action = new_action;
        }
        self.delegate.crypto_required_user_action_changed();
    }

    /// `RefreshIsRecoverabilityDegraded`. The engine must be set.
    fn refresh_is_recoverability_degraded(&self) {
        let (action, account_info) = {
            let state = self.state.borrow();
            assert!(state.engine.is_some(), "CHECK(state_.engine)");
            (state.required_user_action, state.account_info.clone())
        };
        if self.get_passphrase_type() != Some(PassphraseType::TrustedVaultPassphrase) {
            return;
        }
        match action {
            RequiredUserAction::UnknownDuringInitialization
            | RequiredUserAction::FetchingTrustedVaultKeys
            | RequiredUserAction::TrustedVaultKeyRequired
            | RequiredUserAction::TrustedVaultKeyRequiredButFetching
            | RequiredUserAction::PassphraseRequired
            | RequiredUserAction::KeystoreKeysRequired => return,
            RequiredUserAction::NoAction
            | RequiredUserAction::TrustedVaultRecoverabilityDegraded => {}
        }
        let done = self.guard();
        self.call_client(|client| {
            client.get_is_recoverability_degraded(
                &account_info,
                Box::new(move |is_recoverability_degraded: bool| {
                    if let Some(this) = done() {
                        SyncServiceCrypto::defer(this, move |this| {
                            this.get_is_recoverability_degraded_completed(
                                is_recoverability_degraded,
                            );
                        });
                    }
                }),
            );
        });
    }

    /// `GetIsRecoverabilityDegradedCompleted`.
    fn get_is_recoverability_degraded_completed(&self, is_recoverability_degraded: bool) {
        let engine = self.engine();

        // The passphrase type could have changed.
        if self.get_passphrase_type() != Some(PassphraseType::TrustedVaultPassphrase) {
            debug_assert_ne!(
                self.state.borrow().required_user_action,
                RequiredUserAction::TrustedVaultRecoverabilityDegraded
            );
            return;
        }

        if !self
            .initial_trusted_vault_recoverability_logged_to_uma
            .get()
        {
            self.initial_trusted_vault_recoverability_logged_to_uma
                .set(true);
            let status = engine.borrow();
            record_trusted_vault_histogram_boolean_with_migration_suffix(
                &self.histograms,
                &*self.clock,
                "Sync.TrustedVaultRecoverabilityDegradedOnStartup",
                is_recoverability_degraded,
                status.get_detailed_status(),
            );
        }

        // Transition from non-degraded to degraded recoverability.
        let action = self.state.borrow().required_user_action;
        if is_recoverability_degraded && action == RequiredUserAction::NoAction {
            self.update_required_user_action_and_notify(
                RequiredUserAction::TrustedVaultRecoverabilityDegraded,
            );
            self.delegate.crypto_state_changed();
        }

        // Transition from degraded to non-degraded recoverability.
        let action = self.state.borrow().required_user_action;
        if !is_recoverability_degraded
            && action == RequiredUserAction::TrustedVaultRecoverabilityDegraded
        {
            self.update_required_user_action_and_notify(RequiredUserAction::NoAction);
            self.delegate.crypto_state_changed();
        }
    }

    /// `FetchTrustedVaultKeys`. The engine must be set, and the action must be
    /// one of the fetching ones.
    fn fetch_trusted_vault_keys(
        &self,
        is_second_fetch_attempt: bool,
        trigger: Option<TrustedVaultUserActionTriggerForUma>,
    ) {
        let account_info = {
            let mut state = self.state.borrow_mut();
            assert!(state.engine.is_some(), "CHECK(state_.engine)");
            assert!(matches!(
                state.required_user_action,
                RequiredUserAction::FetchingTrustedVaultKeys
                    | RequiredUserAction::TrustedVaultKeyRequiredButFetching
            ));
            if !is_second_fetch_attempt {
                state.deferred_trusted_vault_fetch_keys_pending = false;
            }
            state.account_info.clone()
        };

        let done = self.guard();
        self.call_client(|client| {
            client.fetch_keys(
                &account_info,
                Box::new(move |keys: &[TrustedVaultKeyAndVersion]| {
                    if let Some(this) = done() {
                        let keys = keys.to_vec();
                        SyncServiceCrypto::defer(this, move |this| {
                            this.trusted_vault_keys_fetched_from_client(
                                is_second_fetch_attempt,
                                trigger,
                                keys,
                            );
                        });
                    }
                }),
            );
        });
    }

    /// `TrustedVaultKeysFetchedFromClient`.
    fn trusted_vault_keys_fetched_from_client(
        &self,
        is_second_fetch_attempt: bool,
        trigger: Option<TrustedVaultUserActionTriggerForUma>,
        keys: Vec<TrustedVaultKeyAndVersion>,
    ) {
        let engine = self.engine();
        if !self.is_fetching_trusted_vault_keys() {
            return;
        }

        self.histograms
            .record("Sync.TrustedVaultFetchedKeysCount", keys.len() as i64);

        if keys.is_empty() {
            // Nothing to do if no keys have been fetched from the client (for
            // example, user action is required to fetch more). Unnecessary steps
            // such as marking keys as stale are avoided.
            self.fetch_trusted_vault_keys_completed_but_insufficient(trigger);
            return;
        }

        let key_bytes: Vec<Vec<u8>> = keys.into_iter().map(|key| key.key).collect();
        let done = self.guard();
        engine.borrow_mut().add_trusted_vault_decryption_keys(
            &key_bytes,
            Box::new(move || {
                if let Some(this) = done() {
                    this.trusted_vault_keys_added(is_second_fetch_attempt, trigger);
                }
            }),
        );
    }

    /// Returns true if the action is one of the fetching ones.
    fn is_fetching_trusted_vault_keys(&self) -> bool {
        matches!(
            self.state.borrow().required_user_action,
            RequiredUserAction::FetchingTrustedVaultKeys
                | RequiredUserAction::TrustedVaultKeyRequiredButFetching
        )
    }

    /// `TrustedVaultKeysAdded`.
    fn trusted_vault_keys_added(
        &self,
        is_second_fetch_attempt: bool,
        trigger: Option<TrustedVaultUserActionTriggerForUma>,
    ) {
        self.engine();
        // Having a fetching action indicates `on_trusted_vault_key_accepted()`
        // was not triggered, so the fetched trusted vault keys were insufficient.
        let success = !self.is_fetching_trusted_vault_keys();

        self.histograms.record(
            "Sync.TrustedVaultAddKeysAttemptIsSuccessful",
            i64::from(success),
        );

        if success {
            if let Some(trigger) = trigger {
                self.histograms.record(
                    "Sync.TrustedVaultAddKeysSuccessfully",
                    i64::from(trigger as i32),
                );
            }
            return;
        }

        // Let the trusted vault client know that the fetched keys were
        // insufficient.
        let account_info = self.state.borrow().account_info.clone();
        let done = self.guard();
        self.call_client(|client| {
            client.mark_local_keys_as_stale(
                &account_info,
                Box::new(move |result: bool| {
                    if let Some(this) = done() {
                        SyncServiceCrypto::defer(this, move |this| {
                            this.trusted_vault_keys_marked_as_stale(
                                is_second_fetch_attempt,
                                trigger,
                                result,
                            );
                        });
                    }
                }),
            );
        });
    }

    /// `TrustedVaultKeysMarkedAsStale`.
    fn trusted_vault_keys_marked_as_stale(
        &self,
        is_second_fetch_attempt: bool,
        trigger: Option<TrustedVaultUserActionTriggerForUma>,
        result: bool,
    ) {
        self.engine();
        if !self.is_fetching_trusted_vault_keys() {
            return;
        }
        // If nothing has changed (`!result`, since false negatives are not
        // allowed by the API), or this is already a second attempt, the fetching
        // procedure is complete.
        if !result || is_second_fetch_attempt {
            self.fetch_trusted_vault_keys_completed_but_insufficient(trigger);
            return;
        }
        self.fetch_trusted_vault_keys(true, trigger);
    }

    /// `FetchTrustedVaultKeysCompletedButInsufficient`.
    fn fetch_trusted_vault_keys_completed_but_insufficient(
        &self,
        trigger: Option<TrustedVaultUserActionTriggerForUma>,
    ) {
        self.engine();
        assert!(self.is_fetching_trusted_vault_keys());

        // If a fetch was intended during an ongoing fetch, it is issued now.
        let deferred = self
            .state
            .borrow()
            .deferred_trusted_vault_fetch_keys_pending;
        if deferred {
            self.fetch_trusted_vault_keys(false, trigger);
            return;
        }

        // `on_trusted_vault_key_accepted()` was not triggered, so the fetched
        // keys were insufficient.
        self.update_required_user_action_and_notify(RequiredUserAction::TrustedVaultKeyRequired);

        // Reconfigure without the encrypted types. They are excluded implicitly
        // through the failed datatypes handler.
        self.delegate.reconfigure_data_types_due_to_crypto();
    }

    /// `MaybeSetDecryptionKeyFromBootstrapToken`.
    fn maybe_set_decryption_key_from_bootstrap_token(&self) {
        let engine = {
            let state = self.state.borrow();
            match state.engine.clone() {
                Some(engine) => engine,
                // Engine initialization is not complete yet, so decryption is
                // attempted upon initialization.
                None => return,
            }
        };
        let encryptor = match self.get_encryptor() {
            Some(encryptor) => encryptor,
            None => panic!("CHECK(encryptor_)"),
        };
        let token = self.delegate.get_encryption_bootstrap_token(&encryptor);
        let valid = {
            let mut state = self.state.borrow_mut();
            match state.required_passphrase_verifier.as_mut() {
                Some(verifier) => verifier.is_valid_decryption_bootstrap_token(&token),
                None => false,
            }
        };
        if !valid {
            return;
        }
        engine.borrow_mut().set_decryption_bootstrap_token(&token);
        self.resolve_pending_keys_required_state();
    }

    /// `ResolvePendingKeysRequiredState`: the passphrase resolved the pending
    /// keys, so the cached verifier is dropped and the data types are
    /// reconfigured.
    fn resolve_pending_keys_required_state(&self) {
        // The cached verifier is dropped after the borrow ends.
        let verifier = self.state.borrow_mut().required_passphrase_verifier.take();
        drop(verifier);

        // The passphrase is no longer required.
        self.update_required_user_action_and_notify(RequiredUserAction::NoAction);

        // Make sure the data types that depend on the passphrase are started.
        self.delegate.reconfigure_data_types_due_to_crypto();
    }

    /// `OnCanEnrollCompleted`. The engine must be set.
    fn on_can_enroll_completed(&self, can_enroll: bool) {
        self.engine();
        let action = {
            let state = self.state.borrow();
            assert!(state.ongoing_can_enroll_callbacks.is_some());
            state.required_user_action
        };
        let passphrase_type = self
            .get_passphrase_type()
            .unwrap_or(PassphraseType::KeystorePassphrase);
        let outcome = if passphrase_type != PassphraseType::KeystorePassphrase {
            if passphrase_type == PassphraseType::TrustedVaultPassphrase {
                SyncTrustedVaultCanEnrollOutcome::AlreadyTrustedVaultPassphrase
            } else {
                SyncTrustedVaultCanEnrollOutcome::NonKeystorePassphrase
            }
        } else if !required_user_action_allows_trusted_vault_enrollment(action) {
            SyncTrustedVaultCanEnrollOutcome::CryptoUserActionRequired
        } else if can_enroll {
            SyncTrustedVaultCanEnrollOutcome::Eligible
        } else {
            SyncTrustedVaultCanEnrollOutcome::NotEligibleInClient
        };

        let callbacks = self.state.borrow_mut().ongoing_can_enroll_callbacks.take();
        for callback in callbacks.unwrap_or_default() {
            callback(outcome);
        }
    }

    /// `OnTrustedVaultClientEnrolled`. The engine must be set.
    fn on_trusted_vault_client_enrolled(&self, new_shared_key: &[u8], new_version: i32) {
        let engine = self.engine();
        let action = {
            let state = self.state.borrow();
            assert!(state.ongoing_enroll_callbacks.is_some());
            state.required_user_action
        };
        let passphrase_type = self
            .get_passphrase_type()
            .unwrap_or(PassphraseType::KeystorePassphrase);
        if passphrase_type != PassphraseType::KeystorePassphrase {
            let outcome = if passphrase_type == PassphraseType::TrustedVaultPassphrase {
                SyncTrustedVaultEnrollOutcome::AlreadyTrustedVaultPassphrase
            } else {
                SyncTrustedVaultEnrollOutcome::NonKeystorePassphrase
            };
            self.notify_enroll_callbacks(outcome);
            return;
        }
        if !required_user_action_allows_trusted_vault_enrollment(action) {
            self.notify_enroll_callbacks(SyncTrustedVaultEnrollOutcome::CryptoUserActionRequired);
            return;
        }

        if new_shared_key.is_empty() || new_version < 0 {
            self.notify_enroll_callbacks(SyncTrustedVaultEnrollOutcome::ClientEnrollmentFailed);
            return;
        }
        let done = self.guard();
        engine.borrow_mut().set_trusted_vault_encryption_passphrase(
            new_shared_key,
            new_version,
            Box::new(move |success| {
                if let Some(this) = done() {
                    this.on_set_trusted_vault_encryption_passphrase_completed(success);
                }
            }),
        );
    }

    /// Takes the enroll callbacks out of the state and calls them with
    /// `outcome`.
    fn notify_enroll_callbacks(&self, outcome: SyncTrustedVaultEnrollOutcome) {
        let callbacks = self.state.borrow_mut().ongoing_enroll_callbacks.take();
        for callback in callbacks.unwrap_or_default() {
            callback(outcome);
        }
    }

    /// `OnSetTrustedVaultEncryptionPassphraseCompleted`. The engine must be
    /// set.
    fn on_set_trusted_vault_encryption_passphrase_completed(&self, success: bool) {
        self.engine();
        let callbacks = {
            let mut state = self.state.borrow_mut();
            assert!(state.ongoing_enroll_callbacks.is_some());
            state.ongoing_enroll_callbacks.take()
        };
        if !success {
            for callback in callbacks.unwrap_or_default() {
                callback(SyncTrustedVaultEnrollOutcome::PassphraseTransitionFailed);
            }
            return;
        }
        // `on_passphrase_type_changed()` skips `refresh_is_recoverability_degraded()`
        // on the assumption that `on_trusted_vault_key_required()` or
        // `on_trusted_vault_key_accepted()` will be called. A local
        // `set_trusted_vault_encryption_passphrase()` has no pending keys, so the
        // degraded recoverability is refreshed here.
        self.refresh_is_recoverability_degraded();
        for callback in callbacks.unwrap_or_default() {
            callback(SyncTrustedVaultEnrollOutcome::Success);
        }
    }

    /// Returns a shared handle to the encryptor, panicking if it is unset.
    fn required_encryptor(&self) -> Rc<Encryptor> {
        match self.get_encryptor() {
            Some(encryptor) => encryptor,
            None => panic!("CHECK(encryptor_)"),
        }
    }
}

/// `SyncEncryptionObserverProxy`: posts the calls of the encryption handler to
/// the task queue of the owning [`SyncServiceCrypto`].
///
/// The C++ proxy posts `OnCryptographerStateChanged` with a null cryptographer.
/// The Rust trait takes a reference, which cannot be null, so only the post is
/// kept. [`SyncServiceCrypto`] does nothing with that call.
pub struct EncryptionObserverProxy<E: CryptoSyncEngine + 'static> {
    observer: Weak<SyncServiceCrypto<E>>,
    task_queue: Rc<TaskQueue>,
}

impl<E: CryptoSyncEngine + 'static> SyncEncryptionHandlerObserver for EncryptionObserverProxy<E> {
    type Verifier = Box<dyn RequiredPassphraseVerifier>;
    type Cryptographer = dyn Cryptographer;

    fn on_passphrase_required(&self, verifier: Box<Self::Verifier>) {
        let observer = self.observer.clone();
        self.task_queue.post(move || {
            if let Some(this) = observer.upgrade() {
                this.on_passphrase_required(verifier);
            }
        });
    }

    fn on_passphrase_accepted(&self, bootstrap_token: &CustomPassphraseBootstrapToken) {
        let observer = self.observer.clone();
        let bootstrap_token = bootstrap_token.clone();
        self.task_queue.post(move || {
            if let Some(this) = observer.upgrade() {
                this.on_passphrase_accepted(&bootstrap_token);
            }
        });
    }

    fn on_trusted_vault_key_required(&self) {
        let observer = self.observer.clone();
        self.task_queue.post(move || {
            if let Some(this) = observer.upgrade() {
                this.on_trusted_vault_key_required();
            }
        });
    }

    fn on_trusted_vault_key_accepted(&self) {
        let observer = self.observer.clone();
        self.task_queue.post(move || {
            if let Some(this) = observer.upgrade() {
                this.on_trusted_vault_key_accepted();
            }
        });
    }

    fn on_keystore_keys_required(&self) {
        let observer = self.observer.clone();
        self.task_queue.post(move || {
            if let Some(this) = observer.upgrade() {
                this.on_keystore_keys_required();
            }
        });
    }

    fn on_keystore_keys_accepted(&self) {
        let observer = self.observer.clone();
        self.task_queue.post(move || {
            if let Some(this) = observer.upgrade() {
                this.on_keystore_keys_accepted();
            }
        });
    }

    fn on_encrypted_types_changed(&self, encrypted_types: DataTypeSet, encrypt_everything: bool) {
        let observer = self.observer.clone();
        self.task_queue.post(move || {
            if let Some(this) = observer.upgrade() {
                this.on_encrypted_types_changed(encrypted_types, encrypt_everything);
            }
        });
    }

    fn on_cryptographer_state_changed(
        &self,
        _cryptographer: &Self::Cryptographer,
        _has_pending_keys: bool,
    ) {
        // The C++ posts this call with a null cryptographer, and the target
        // does nothing with it. Only the post is kept, so the queue sees the
        // same task.
        self.task_queue.post(|| {});
    }

    fn on_passphrase_type_changed(&self, passphrase_type: PassphraseType, passphrase_time: Time) {
        let observer = self.observer.clone();
        self.task_queue.post(move || {
            if let Some(this) = observer.upgrade() {
                this.on_passphrase_type_changed(passphrase_type, passphrase_time);
            }
        });
    }
}

impl<E: CryptoSyncEngine + 'static> SyncEncryptionHandlerObserver for SyncServiceCrypto<E> {
    type Verifier = Box<dyn RequiredPassphraseVerifier>;
    type Cryptographer = dyn Cryptographer;

    fn on_passphrase_required(&self, verifier: Box<Self::Verifier>) {
        // The verifier is stored, so the UI can decrypt the pending keys on
        // this thread before it calls `set_decryption_passphrase`.
        let old = self
            .state
            .borrow_mut()
            .required_passphrase_verifier
            .replace(*verifier);
        drop(old);

        self.update_required_user_action_and_notify(RequiredUserAction::PassphraseRequired);

        // Reconfigure without the encrypted types, which are excluded implicitly
        // through the failed datatypes handler.
        self.delegate.reconfigure_data_types_due_to_crypto();

        // Attempt decryption with the bootstrap token, so that the user does not
        // need to enter the passphrase if it succeeds.
        self.maybe_set_decryption_key_from_bootstrap_token();
    }

    fn on_passphrase_accepted(&self, bootstrap_token: &CustomPassphraseBootstrapToken) {
        if !bootstrap_token.is_empty() {
            let encryptor = self.required_encryptor();
            self.delegate
                .set_encryption_bootstrap_token(bootstrap_token, &encryptor);
        }
        self.resolve_pending_keys_required_state();
    }

    fn on_trusted_vault_key_required(&self) {
        // If a passphrase is required, `required_user_action` is not overridden.
        {
            let action = self.state.borrow().required_user_action;
            if action != RequiredUserAction::NoAction
                && action != RequiredUserAction::UnknownDuringInitialization
            {
                return;
            }
        }

        self.update_required_user_action_and_notify(RequiredUserAction::FetchingTrustedVaultKeys);

        if self.state.borrow().engine.is_none() {
            // `set_sync_engine` has not been called yet, so the engine is still
            // initializing. Fetching is deferred until `set_sync_engine`, since
            // there is no engine to feed the keys to.
            return;
        }

        self.fetch_trusted_vault_keys(false, None);
    }

    fn on_trusted_vault_key_accepted(&self) {
        let action = self.state.borrow().required_user_action;
        match action {
            RequiredUserAction::UnknownDuringInitialization
            | RequiredUserAction::NoAction
            | RequiredUserAction::PassphraseRequired
            | RequiredUserAction::TrustedVaultRecoverabilityDegraded
            | RequiredUserAction::KeystoreKeysRequired => return,
            RequiredUserAction::FetchingTrustedVaultKeys
            | RequiredUserAction::TrustedVaultKeyRequired
            | RequiredUserAction::TrustedVaultKeyRequiredButFetching => {}
        }

        self.engine();
        self.update_required_user_action_and_notify(RequiredUserAction::NoAction);
        self.refresh_is_recoverability_degraded();

        // Make sure the data types that depend on the decryption key are started.
        self.delegate.reconfigure_data_types_due_to_crypto();
    }

    fn on_keystore_keys_required(&self) {
        self.update_required_user_action_and_notify(RequiredUserAction::KeystoreKeysRequired);
        self.delegate.reconfigure_data_types_due_to_crypto();
    }

    fn on_keystore_keys_accepted(&self) {
        let action = self.state.borrow().required_user_action;
        match action {
            RequiredUserAction::UnknownDuringInitialization | RequiredUserAction::NoAction => {}
            // A remote transition to KEYSTORE_PASSPHRASE may race with
            // `add_trusted_vault_decryption_keys()`, leaving a stale state. A
            // half-migrated keystore state is resolved by the keystore keys.
            RequiredUserAction::TrustedVaultRecoverabilityDegraded
            | RequiredUserAction::FetchingTrustedVaultKeys
            | RequiredUserAction::TrustedVaultKeyRequired
            | RequiredUserAction::TrustedVaultKeyRequiredButFetching
            | RequiredUserAction::KeystoreKeysRequired
            | RequiredUserAction::PassphraseRequired => {
                self.resolve_pending_keys_required_state();
            }
        }
    }

    fn on_encrypted_types_changed(&self, encrypted_types: DataTypeSet, encrypt_everything: bool) {
        {
            let mut state = self.state.borrow_mut();
            state.encrypted_types = encrypted_types;
            state.encrypt_everything = encrypt_everything;
            debug_assert!(encrypted_types.has_all(always_encrypted_user_types()));
        }
        self.delegate.crypto_state_changed();
    }

    fn on_cryptographer_state_changed(
        &self,
        _cryptographer: &Self::Cryptographer,
        _has_pending_keys: bool,
    ) {
        // Nothing to do.
    }

    fn on_passphrase_type_changed(&self, passphrase_type: PassphraseType, passphrase_time: Time) {
        self.state.borrow_mut().cached_explicit_passphrase_time = passphrase_time;

        self.delegate.passphrase_type_changed(passphrase_type);

        // Clear the recoverability-degraded state, since a custom passphrase was
        // set. The opposite transition (into degraded recoverability) is not
        // handled here. Remote transitions call `on_trusted_vault_key_required()`
        // or `on_trusted_vault_key_accepted()`, and local enrollment calls
        // `refresh_is_recoverability_degraded()` when it completes.
        let action = self.state.borrow().required_user_action;
        if passphrase_type != PassphraseType::TrustedVaultPassphrase
            && action == RequiredUserAction::TrustedVaultRecoverabilityDegraded
        {
            self.update_required_user_action_and_notify(RequiredUserAction::NoAction);
        }

        self.delegate.crypto_state_changed();
    }
}

impl<E: CryptoSyncEngine + 'static> DataTypeEncryptionHandler for SyncServiceCrypto<E> {
    /// `HasCryptoError`: whether the DataTypeManager should report crypto
    /// errors for the encrypted data types. This can differ from whether the UI
    /// shows the error.
    fn has_crypto_error(&self) -> bool {
        match self.state.borrow().required_user_action {
            RequiredUserAction::UnknownDuringInitialization
            | RequiredUserAction::NoAction
            | RequiredUserAction::TrustedVaultRecoverabilityDegraded => false,
            RequiredUserAction::FetchingTrustedVaultKeys
            | RequiredUserAction::TrustedVaultKeyRequired
            | RequiredUserAction::TrustedVaultKeyRequiredButFetching
            | RequiredUserAction::PassphraseRequired
            | RequiredUserAction::KeystoreKeysRequired => true,
        }
    }

    fn get_all_encrypted_data_types(&self) -> DataTypeSet {
        let encrypted_types = self.state.borrow().encrypted_types;
        debug_assert!(encrypted_types.has_all(always_encrypted_user_types()));
        // The setup may call this before the engine is initialized. The sensitive
        // types are the default then.
        encrypted_types
    }
}

impl<E: CryptoSyncEngine + 'static> TrustedVaultClientObserver for SyncServiceCrypto<E> {
    fn on_trusted_vault_keys_changed(&self, trigger: Option<TrustedVaultUserActionTriggerForUma>) {
        let action = self.state.borrow().required_user_action;
        match action {
            RequiredUserAction::UnknownDuringInitialization
            | RequiredUserAction::NoAction
            | RequiredUserAction::PassphraseRequired
            | RequiredUserAction::TrustedVaultRecoverabilityDegraded
            | RequiredUserAction::KeystoreKeysRequired => {
                // If no trusted vault keys are required, there is nothing to do.
                // If they become required later, a fetch is started in
                // `on_trusted_vault_key_required()`.
                return;
            }
            RequiredUserAction::FetchingTrustedVaultKeys
            | RequiredUserAction::TrustedVaultKeyRequiredButFetching => {
                // An in-flight fetch may return stale keys, so the fetch is issued
                // again once it becomes possible.
                self.state
                    .borrow_mut()
                    .deferred_trusted_vault_fetch_keys_pending = true;
                return;
            }
            RequiredUserAction::TrustedVaultKeyRequired => {
                self.update_required_user_action_and_notify(
                    RequiredUserAction::TrustedVaultKeyRequiredButFetching,
                );
            }
        }

        self.fetch_trusted_vault_keys(false, trigger);
    }

    fn on_trusted_vault_recoverability_changed(&self) {
        // Calls during engine initialization are ignored. The recoverability is
        // refreshed in `set_sync_engine()`.
        if self.state.borrow().engine.is_none() {
            return;
        }
        self.refresh_is_recoverability_degraded();
    }
}

#[cfg(test)]
mod test_support;

#[cfg(test)]
mod tests;
