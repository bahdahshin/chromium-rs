// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/ownership/owner_settings_service.{h,cc}`.
//!
//! [`OwnerSettingsService`] keeps the state that the C++ base class keeps. The
//! pure virtual methods of the C++ class are the required methods of
//! [`OwnerSettings`], which a subclass implements. The setters of the C++ base
//! class (`SetBoolean` and the like) are default methods of that trait.
//!
//! The service is held in an `Rc<RefCell<S>>` when it reloads its keys: the
//! keypair callback keeps only a `Weak` of it ([`reload_keypair`],
//! [`as_weak_ptr`]). The keys are `Arc` handles, and the signing of
//! [`OwnerSettingsService::assemble_and_sign_policy_async`] runs on the task
//! runner, which replies on the thread of the service through a `RemotePoster`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::sync::{Arc, Mutex, PoisonError};

use chromium_base::feature::{Feature, FeatureList};
use chromium_base::observers::ObserverList;
use chromium_base::task::TaskQueue;
use chromium_base::value::Value;
use chromium_proto::components::policy::proto::device_management_backend::{
    PolicyData, PolicyFetchRequest_SignatureType, PolicyFetchResponse,
};
use chromium_proto::wire::Message;
use components_feature_engagement_s1::keyed_service::KeyedService;

use crate::owner_key_util::{OwnerKeyUtil, PrivateKey, PublicKey};

/// `kOwnerSettingsWithSha256`. Enabled on every platform.
pub const OWNER_SETTINGS_WITH_SHA256: Feature = Feature {
    name: "OwnerSettingsWithSha256",
    enabled_by_default: true,
};

/// `OwnerSettingsService::IsOwnerCallback`.
pub type IsOwnerCallback = Box<dyn FnOnce(bool)>;

/// `OwnerSettingsService::AssembleAndSignPolicyAsyncCallback`: the public key
/// of the call, and the response, which is absent when the policy could not be
/// signed. It runs on the thread of the service, so it must be `Send`.
pub type AssembleAndSignPolicyAsyncCallback =
    Box<dyn FnOnce(Arc<Mutex<PublicKey>>, Option<PolicyFetchResponse>) + Send>;

/// The `base::TaskRunner` for the signing of `AssembleAndSignPolicyAsync()`.
/// It runs the task on another thread and returns false when the runner has
/// shut down, as `PostTaskAndReplyWithResult()` does.
pub type BackgroundTaskRunner<'a> = &'a dyn Fn(Box<dyn FnOnce() + Send>) -> bool;

/// `SECOidTag` of the two signature algorithms that policies can use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignatureAlgorithm {
    /// `SEC_OID_PKCS1_SHA1_WITH_RSA_ENCRYPTION`.
    Sha1WithRsaEncryption,
    /// `SEC_OID_PKCS1_SHA256_WITH_RSA_ENCRYPTION`.
    Sha256WithRsaEncryption,
}

/// The signing that `SEC_SignData` does with an NSS private key. `None` is the
/// failure of the call.
pub trait SigningKey: Send + Sync {
    fn sign_data(&self, data: &[u8], algorithm: SignatureAlgorithm) -> Option<Vec<u8>>;
}

/// `SignPolicy()`. Returns `None` when the key is absent or the signing fails.
///
/// # Panics
///
/// Panics for [`PolicyFetchRequest_SignatureType::NONE`], which the C++ rejects
/// with `NOTREACHED()`.
pub fn sign_policy<K: SigningKey>(
    private_key: &PrivateKey<K>,
    policy: &[u8],
    signature_type: PolicyFetchRequest_SignatureType,
) -> Option<Vec<u8>> {
    let algorithm = if signature_type == PolicyFetchRequest_SignatureType::SHA1_RSA {
        SignatureAlgorithm::Sha1WithRsaEncryption
    } else if signature_type == PolicyFetchRequest_SignatureType::SHA256_RSA {
        SignatureAlgorithm::Sha256WithRsaEncryption
    } else {
        unreachable!("NOTREACHED: no signature type");
    };
    private_key.key()?.sign_data(policy, algorithm)
}

/// `AssembleAndSignPolicy()`: the policy, its signature and the new public key.
/// Returns `None` when the policy cannot be encoded or no signature is made in
/// five attempts.
///
/// # Panics
///
/// Debug builds panic when the private key has no key, as the C++ `DCHECK` does.
pub fn assemble_and_sign_policy<K: SigningKey>(
    policy: &PolicyData,
    public_key: &PublicKey,
    private_key: &PrivateKey<K>,
    sha256_enabled: bool,
) -> Option<PolicyFetchResponse> {
    debug_assert!(private_key.key().is_some());

    // Assemble the policy.
    let mut policy_response = PolicyFetchResponse {
        new_public_key: Some(public_key.as_string().to_vec()),
        ..PolicyFetchResponse::default()
    };
    if !policy.is_initialized() {
        // "Failed to encode policy payload."
        return None;
    }
    policy_response.policy_data = Some(policy.encode());

    // Retry signature generation several times. At the low level this is
    // performed by Chaps which implements the PKCS#11 interface. It's expected
    // that some operations might fail because PKCS#11 sessions can get closed. In
    // such cases the caller should retry the request. This is not expected to
    // happen too often, 5 attempts should be enough.
    const MAX_SIGNATURE_ATTEMPTS: u32 = 5;
    let signature_type = if sha256_enabled {
        PolicyFetchRequest_SignatureType::SHA256_RSA
    } else {
        PolicyFetchRequest_SignatureType::SHA1_RSA
    };
    let mut attempt_counter = 0;
    let signature = loop {
        attempt_counter += 1;
        let data = policy_response.policy_data();
        let signature = sign_policy(private_key, data, signature_type);
        if signature.is_some() || attempt_counter >= MAX_SIGNATURE_ATTEMPTS {
            break signature;
        }
    };
    // "Failed to create policy signature."
    let signature = signature?;

    policy_response.policy_data_signature = Some(signature);
    if sha256_enabled {
        policy_response.policy_data_signature_type = Some(signature_type);
    }
    Some(policy_response)
}

/// `OwnerSettingsService::Observer`.
pub trait OwnerSettingsObserver {
    fn on_signed_policy_stored(&self, _success: bool) {}
    fn on_tentative_changes_in_policy(&self, _policy_data: &PolicyData) {}
    fn on_service_shutdown(&self) {}
}

/// The state of `OwnerSettingsService` that the C++ base class keeps.
pub struct OwnerSettingsService<U: OwnerKeyUtil> {
    public_key: Option<Arc<Mutex<PublicKey>>>,
    private_key: Option<Arc<PrivateKey<U::Key>>>,
    owner_key_util: Rc<U>,
    pending_is_owner_callbacks: Vec<IsOwnerCallback>,
    observers: ObserverList<dyn OwnerSettingsObserver>,
    task_queue: Rc<TaskQueue>,
}

impl<U: OwnerKeyUtil> OwnerSettingsService<U> {
    /// `OwnerSettingsService(owner_key_util)`. `task_queue` is the current
    /// thread's task runner, on which `IsOwnerAsync` replies.
    pub fn new(owner_key_util: Rc<U>, task_queue: Rc<TaskQueue>) -> Self {
        Self {
            public_key: None,
            private_key: None,
            owner_key_util,
            pending_is_owner_callbacks: Vec::new(),
            observers: ObserverList::default(),
            task_queue,
        }
    }

    /// `owner_key_util_`.
    pub fn owner_key_util(&self) -> &Rc<U> {
        &self.owner_key_util
    }

    /// `public_key_`: `None` until the keys were loaded.
    pub fn public_key(&self) -> Option<&Arc<Mutex<PublicKey>>> {
        self.public_key.as_ref()
    }

    /// `private_key_`: `None` until the keys were loaded.
    pub fn private_key(&self) -> Option<&Arc<PrivateKey<U::Key>>> {
        self.private_key.as_ref()
    }

    /// `AddObserver()`.
    pub fn add_observer(&self, observer: &Rc<dyn OwnerSettingsObserver>) {
        if !self.observers.has(observer) {
            self.observers.add(observer);
        }
    }

    /// `RemoveObserver()`.
    pub fn remove_observer(&self, observer: &Rc<dyn OwnerSettingsObserver>) {
        self.observers.remove(observer);
    }

    /// `IsReady()`: the keys were loaded, whether or not there is a key in them.
    pub fn is_ready(&self) -> bool {
        self.private_key.is_some()
    }

    /// `IsOwner()`.
    pub fn is_owner(&self) -> bool {
        self.private_key
            .as_ref()
            .is_some_and(|private_key| private_key.key().is_some())
    }

    /// `IsOwnerAsync()`: once the keys are loaded, the callback is posted to the
    /// task queue with the answer at this moment. Before that, it waits.
    pub fn is_owner_async(&mut self, callback: IsOwnerCallback) {
        if self.private_key.is_some() {
            let is_owner = self.is_owner();
            let _ = self.task_queue.post(move || callback(is_owner));
        } else {
            self.pending_is_owner_callbacks.push(callback);
        }
    }

    /// `RunPendingIsOwnerCallbacksForTesting()`.
    pub fn run_pending_is_owner_callbacks_for_testing(&mut self, is_owner: bool) {
        let callbacks = std::mem::take(&mut self.pending_is_owner_callbacks);
        for callback in callbacks {
            callback(is_owner);
        }
    }

    /// The state part of `OnKeypairLoaded()`. A missing key becomes an empty
    /// public key and a private key without a key. Returns the callbacks that
    /// wait for the answer, and the answer, which the caller runs.
    pub fn take_loaded_keys(
        &mut self,
        public_key: Option<PublicKey>,
        private_key: Option<PrivateKey<U::Key>>,
    ) -> (Vec<IsOwnerCallback>, bool) {
        self.public_key = Some(Arc::new(Mutex::new(
            public_key.unwrap_or_else(|| PublicKey::new(false, Vec::new())),
        )));
        self.private_key = Some(Arc::new(private_key.unwrap_or_else(PrivateKey::empty)));
        let callbacks = std::mem::take(&mut self.pending_is_owner_callbacks);
        (callbacks, self.is_owner())
    }
}

impl<U: OwnerKeyUtil> OwnerSettingsService<U>
where
    U::Key: SigningKey,
{
    /// `AssembleAndSignPolicyAsync()`: signs `policy` on `task_runner`, and replies
    /// on the thread of this service through `callback`. Returns false, and does
    /// not reply, when there is no runner, when this is not the owner, or when the
    /// runner has shut down.
    pub fn assemble_and_sign_policy_async(
        &self,
        task_runner: Option<BackgroundTaskRunner<'_>>,
        policy: PolicyData,
        callback: AssembleAndSignPolicyAsyncCallback,
    ) -> bool {
        let Some(task_runner) = task_runner else {
            return false;
        };
        if !self.is_owner() {
            return false;
        }
        let (Some(public_key), Some(private_key)) =
            (self.public_key.clone(), self.private_key.clone())
        else {
            return false;
        };
        // The C++ reads the feature on the background thread. Feature lists are
        // per thread here, so the flag is read on this thread, at the call.
        let sha256_enabled = FeatureList::default().is_enabled(&OWNER_SETTINGS_WITH_SHA256);
        let poster = self.task_queue.remote_poster();
        task_runner(Box::new(move || {
            let response = {
                let key = public_key.lock().unwrap_or_else(PoisonError::into_inner);
                assemble_and_sign_policy(&policy, &key, &private_key, sha256_enabled)
            };
            // The reply carries the public key of the call, as the C++ binds it.
            // A queue that is gone drops the reply.
            let _ = poster.post(move || callback(public_key, response));
        }))
    }
}

impl<U: OwnerKeyUtil> KeyedService for OwnerSettingsService<U> {
    /// `Shutdown()`: tells every observer.
    fn shutdown(&mut self) {
        self.observers
            .notify(|observer| observer.on_service_shutdown());
    }
}

/// The callback of `ReloadKeypairImpl()`: the public key and the private key,
/// each of which may be absent.
pub type KeypairCallback<U> =
    Box<dyn FnOnce(Option<PublicKey>, Option<PrivateKey<<U as OwnerKeyUtil>::Key>>)>;

/// The virtual methods of `OwnerSettingsService`, which a subclass implements,
/// and the setters of the base class that call them.
pub trait OwnerSettings: KeyedService {
    /// The key utility type of the service.
    type KeyUtil: OwnerKeyUtil;

    /// The base state of the service.
    fn base(&self) -> &OwnerSettingsService<Self::KeyUtil>;

    /// The base state of the service, for writing.
    fn base_mut(&mut self) -> &mut OwnerSettingsService<Self::KeyUtil>;

    /// `ReloadKeypairImpl()`: loads the keys, and gives them to `callback`. The
    /// callback must not run inside this call, since the caller holds the borrow
    /// of the service: post it to the task queue, as the C++ does.
    fn reload_keypair_impl(&mut self, callback: KeypairCallback<Self::KeyUtil>);

    /// `HandlesSetting()`.
    fn handles_setting(&self, setting: &str) -> bool;

    /// `Set()`.
    fn set(&mut self, setting: &str, value: &Value) -> bool;

    /// `AppendToList()`.
    fn append_to_list(&mut self, setting: &str, value: &Value) -> bool;

    /// `RemoveFromList()`.
    fn remove_from_list(&mut self, setting: &str, value: &Value) -> bool;

    /// `CommitTentativeDeviceSettings()`.
    fn commit_tentative_device_settings(&mut self, policy: PolicyData) -> bool;

    /// `OnPostKeypairLoadedActions()`.
    fn on_post_keypair_loaded_actions(&mut self);

    /// `OnKeypairLoaded()`, without the weak binding that `ReloadKeypair` adds.
    /// The waiting callbacks run with the answer, and then the post-load actions
    /// of the subclass run.
    fn on_keypair_loaded(
        &mut self,
        public_key: Option<PublicKey>,
        private_key: Option<PrivateKey<<Self::KeyUtil as OwnerKeyUtil>::Key>>,
    ) {
        let (callbacks, is_owner) = self.base_mut().take_loaded_keys(public_key, private_key);
        for callback in callbacks {
            callback(is_owner);
        }
        self.on_post_keypair_loaded_actions();
    }

    /// `SetBoolean()`.
    fn set_boolean(&mut self, setting: &str, value: bool) -> bool {
        self.set(setting, &Value::Bool(value))
    }

    /// `SetInteger()`.
    fn set_integer(&mut self, setting: &str, value: i32) -> bool {
        self.set(setting, &Value::Int(value))
    }

    /// `SetDouble()`. `base::Value(double)` stores 0.0 for NaN and the infinities.
    fn set_double(&mut self, setting: &str, value: f64) -> bool {
        let value = if value.is_finite() { value } else { 0.0 };
        self.set(setting, &Value::Double(value))
    }

    /// `SetString()`.
    fn set_string(&mut self, setting: &str, value: &str) -> bool {
        self.set(setting, &Value::String(value.to_owned()))
    }
}

/// `OwnerSettingsService::as_weak_ptr()` for a service held in an
/// `Rc<RefCell<S>>`. The pointer is empty once the service is dropped.
pub fn as_weak_ptr<S>(service: &Rc<RefCell<S>>) -> Weak<RefCell<S>> {
    Rc::downgrade(service)
}

/// `OwnerSettingsService::OnKeypairLoaded()` for a service held in an
/// `Rc<RefCell<S>>`. The waiting callbacks run with no borrow of the service held,
/// so that they may use it; then the post-load actions of the subclass run.
pub fn on_keypair_loaded_shared<S: OwnerSettings>(
    service: &Rc<RefCell<S>>,
    public_key: Option<PublicKey>,
    private_key: Option<PrivateKey<<S::KeyUtil as OwnerKeyUtil>::Key>>,
) {
    let (callbacks, is_owner) = service
        .borrow_mut()
        .base_mut()
        .take_loaded_keys(public_key, private_key);
    for callback in callbacks {
        callback(is_owner);
    }
    service.borrow_mut().on_post_keypair_loaded_actions();
}

/// `OwnerSettingsService::ReloadKeypair()`. The keypair callback holds only a
/// weak pointer of the service, as `as_weak_ptr()` binds it in the C++. When the
/// service is gone by the time the keys are loaded, nothing happens.
pub fn reload_keypair<S: OwnerSettings + 'static>(service: &Rc<RefCell<S>>) {
    let weak = as_weak_ptr(service);
    let callback: KeypairCallback<S::KeyUtil> = Box::new(move |public_key, private_key| {
        if let Some(service) = weak.upgrade() {
            on_keypair_loaded_shared(&service, public_key, private_key);
        }
    });
    service.borrow_mut().reload_keypair_impl(callback);
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use std::cell::Cell;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::Duration;

    /// Signs by prefixing the algorithm tag to the reversed data. It fails for
    /// the first `failures` attempts.
    struct FakeKey {
        failures: AtomicU32,
    }

    impl SigningKey for FakeKey {
        fn sign_data(&self, data: &[u8], algorithm: SignatureAlgorithm) -> Option<Vec<u8>> {
            if self
                .failures
                .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
                .is_ok()
            {
                return None;
            }
            let tag = match algorithm {
                SignatureAlgorithm::Sha1WithRsaEncryption => 1,
                SignatureAlgorithm::Sha256WithRsaEncryption => 2,
            };
            let mut signature = vec![tag];
            signature.extend(data.iter().rev());
            Some(signature)
        }
    }

    fn key(failures: u32) -> PrivateKey<FakeKey> {
        PrivateKey::new(FakeKey {
            failures: AtomicU32::new(failures),
        })
    }

    fn policy() -> PolicyData {
        PolicyData {
            policy_type: Some("google/chrome/user".to_owned()),
            ..PolicyData::default()
        }
    }

    #[test]
    fn sign_policy_uses_the_algorithm_of_the_signature_type() {
        let key = key(0);
        assert_eq!(
            Some(vec![2, b'c', b'b', b'a']),
            sign_policy(&key, b"abc", PolicyFetchRequest_SignatureType::SHA256_RSA)
        );
        assert_eq!(
            Some(vec![1, b'c', b'b', b'a']),
            sign_policy(&key, b"abc", PolicyFetchRequest_SignatureType::SHA1_RSA)
        );
        assert_eq!(
            None,
            sign_policy(
                &PrivateKey::<FakeKey>::empty(),
                b"abc",
                PolicyFetchRequest_SignatureType::SHA1_RSA
            )
        );
    }

    #[test]
    fn assemble_and_sign_policy_with_sha256() {
        let public_key = PublicKey::new(false, vec![7, 8]);
        let response = assemble_and_sign_policy(&policy(), &public_key, &key(0), true)
            .expect("policy is signed");
        assert_eq!(Some(vec![7, 8]), response.new_public_key);
        let expected_data = policy().encode();
        assert_eq!(Some(expected_data.clone()), response.policy_data);
        let mut expected_signature = vec![2];
        expected_signature.extend(expected_data.iter().rev());
        assert_eq!(Some(expected_signature), response.policy_data_signature);
        assert_eq!(
            Some(PolicyFetchRequest_SignatureType::SHA256_RSA),
            response.policy_data_signature_type
        );
    }

    #[test]
    fn assemble_and_sign_policy_with_sha1_sets_no_signature_type() {
        let public_key = PublicKey::new(false, vec![1]);
        let response = assemble_and_sign_policy(&policy(), &public_key, &key(0), false)
            .expect("policy is signed");
        assert_eq!(None, response.policy_data_signature_type);
        assert_eq!(
            Some(1),
            response
                .policy_data_signature
                .as_ref()
                .and_then(|s| s.first().copied())
        );
    }

    #[test]
    fn signing_is_retried_up_to_five_attempts() {
        let public_key = PublicKey::new(false, vec![1]);
        // Four failures, then a success on the fifth attempt.
        assert!(assemble_and_sign_policy(&policy(), &public_key, &key(4), true).is_some());
        // Five failures: every attempt failed.
        assert!(assemble_and_sign_policy(&policy(), &public_key, &key(5), true).is_none());
    }

    struct FakeUtil;

    impl OwnerKeyUtil for FakeUtil {
        type Slot = ();
        type Key = FakeKey;

        fn import_public_key(&self) -> Option<PublicKey> {
            None
        }

        fn generate_key_pair(&self, _slot: &()) -> Option<FakeKey> {
            None
        }

        fn find_private_key_in_slot(&self, _key: &[u8], _slot: &()) -> Option<FakeKey> {
            None
        }

        fn is_public_key_present(&self) -> bool {
            false
        }
    }

    struct FakeObserver {
        shutdowns: Cell<u32>,
    }

    impl OwnerSettingsObserver for FakeObserver {
        fn on_service_shutdown(&self) {
            self.shutdowns.set(self.shutdowns.get() + 1);
        }
    }

    struct FakeSettings {
        base: OwnerSettingsService<FakeUtil>,
        set_calls: Vec<(String, Value)>,
        post_loaded_count: u32,
    }

    impl KeyedService for FakeSettings {
        fn shutdown(&mut self) {
            self.base.shutdown();
        }
    }

    impl OwnerSettings for FakeSettings {
        type KeyUtil = FakeUtil;

        fn base(&self) -> &OwnerSettingsService<FakeUtil> {
            &self.base
        }

        fn base_mut(&mut self) -> &mut OwnerSettingsService<FakeUtil> {
            &mut self.base
        }

        fn reload_keypair_impl(&mut self, callback: KeypairCallback<FakeUtil>) {
            // The callback runs on a later task, not inside this call.
            let _ = self.base.task_queue.post(move || callback(None, None));
        }

        fn handles_setting(&self, setting: &str) -> bool {
            setting.starts_with("device.")
        }

        fn set(&mut self, setting: &str, value: &Value) -> bool {
            self.set_calls.push((setting.to_owned(), value.clone()));
            true
        }

        fn append_to_list(&mut self, _setting: &str, _value: &Value) -> bool {
            false
        }

        fn remove_from_list(&mut self, _setting: &str, _value: &Value) -> bool {
            false
        }

        fn commit_tentative_device_settings(&mut self, _policy: PolicyData) -> bool {
            false
        }

        fn on_post_keypair_loaded_actions(&mut self) {
            self.post_loaded_count += 1;
        }
    }

    fn settings(queue: Rc<TaskQueue>) -> FakeSettings {
        FakeSettings {
            base: OwnerSettingsService::new(Rc::new(FakeUtil), queue),
            set_calls: Vec::new(),
            post_loaded_count: 0,
        }
    }

    #[test]
    fn owner_state_follows_the_loaded_keys() {
        let queue = Rc::new(TaskQueue::default());
        let mut service = settings(queue);
        assert!(!service.base().is_ready());
        assert!(!service.base().is_owner());
        assert!(service.base().public_key().is_none());

        // No key on disk: ready, but not the owner.
        service.on_keypair_loaded(None, None);
        assert!(service.base().is_ready());
        assert!(!service.base().is_owner());
        assert_eq!(1, service.post_loaded_count);
        let public_key = service.base().public_key().expect("public key");
        let public_key = public_key.lock().expect("public key lock");
        assert!(public_key.is_empty());
        assert!(!public_key.is_persisted());
        drop(public_key);

        service.on_keypair_loaded(
            Some(PublicKey::new(true, vec![3])),
            Some(PrivateKey::new(FakeKey {
                failures: AtomicU32::new(0),
            })),
        );
        assert!(service.base().is_owner());
        assert_eq!(2, service.post_loaded_count);
    }

    #[test]
    fn pending_is_owner_callbacks_run_when_keys_load() {
        let queue = Rc::new(TaskQueue::default());
        let mut service = settings(queue.clone());
        let answers = Rc::new(RefCell::new(Vec::new()));
        let answers_clone = answers.clone();
        service.base.is_owner_async(Box::new(move |is_owner| {
            answers_clone.borrow_mut().push(is_owner)
        }));
        assert!(answers.borrow().is_empty());

        service.on_keypair_loaded(None, None);
        assert_eq!(vec![false], *answers.borrow());
    }

    #[test]
    fn is_owner_async_posts_the_answer_once_keys_are_loaded() {
        let queue = Rc::new(TaskQueue::default());
        let mut service = settings(queue.clone());
        service.on_keypair_loaded(
            None,
            Some(PrivateKey::new(FakeKey {
                failures: AtomicU32::new(0),
            })),
        );
        let answers = Rc::new(RefCell::new(Vec::new()));
        let answers_clone = answers.clone();
        service.base.is_owner_async(Box::new(move |is_owner| {
            answers_clone.borrow_mut().push(is_owner)
        }));
        assert!(answers.borrow().is_empty());
        queue.run_until_idle();
        assert_eq!(vec![true], *answers.borrow());
    }

    #[test]
    fn run_pending_callbacks_for_testing_uses_the_given_answer() {
        let queue = Rc::new(TaskQueue::default());
        let mut service = settings(queue);
        let answers = Rc::new(RefCell::new(Vec::new()));
        let answers_clone = answers.clone();
        service.base.is_owner_async(Box::new(move |is_owner| {
            answers_clone.borrow_mut().push(is_owner)
        }));
        service
            .base
            .run_pending_is_owner_callbacks_for_testing(true);
        service
            .base
            .run_pending_is_owner_callbacks_for_testing(false);
        assert_eq!(vec![true], *answers.borrow());
    }

    #[test]
    fn observers_are_added_once_removed_and_told_of_shutdown() {
        let queue = Rc::new(TaskQueue::default());
        let mut service = settings(queue);
        let observer = Rc::new(FakeObserver {
            shutdowns: Cell::new(0),
        });
        let as_dyn: Rc<dyn OwnerSettingsObserver> = observer.clone();
        service.base.add_observer(&as_dyn);
        service.base.add_observer(&as_dyn);
        service.shutdown();
        assert_eq!(1, observer.shutdowns.get());

        service.base.remove_observer(&as_dyn);
        service.shutdown();
        assert_eq!(1, observer.shutdowns.get());
    }

    #[test]
    fn setters_call_set_with_the_value_type() {
        let queue = Rc::new(TaskQueue::default());
        let mut service = settings(queue);
        assert!(service.set_boolean("device.a", true));
        assert!(service.set_integer("device.b", -2));
        assert!(service.set_double("device.c", f64::NAN));
        assert!(service.set_string("device.d", "x"));
        assert_eq!(
            vec![
                ("device.a".to_owned(), Value::Bool(true)),
                ("device.b".to_owned(), Value::Int(-2)),
                ("device.c".to_owned(), Value::Double(0.0)),
                ("device.d".to_owned(), Value::String("x".to_owned())),
            ],
            service.set_calls
        );
        assert!(service.handles_setting("device.a"));
        assert!(!service.handles_setting("user.a"));
    }

    #[test]
    fn owner_settings_with_sha256_is_on_by_default() {
        assert!(
            chromium_base::feature::FeatureList::default().is_enabled(&OWNER_SETTINGS_WITH_SHA256)
        );
    }

    /// Runs each task on a new thread, as a background task runner does.
    fn thread_runner(task: Box<dyn FnOnce() + Send>) -> bool {
        drop(std::thread::spawn(task));
        true
    }

    fn owner_settings(queue: Rc<TaskQueue>) -> FakeSettings {
        let mut service = settings(queue);
        service.on_keypair_loaded(
            Some(PublicKey::new(true, vec![7, 8])),
            Some(PrivateKey::new(FakeKey {
                failures: AtomicU32::new(0),
            })),
        );
        service
    }

    #[test]
    fn assemble_and_sign_policy_async_replies_on_the_thread_of_the_queue() {
        let queue = Rc::new(TaskQueue::default());
        let service = owner_settings(queue.clone());
        let (sender, receiver) = std::sync::mpsc::channel();
        let accepted = service.base.assemble_and_sign_policy_async(
            Some(&thread_runner),
            policy(),
            Box::new(move |public_key, response| {
                let _ = sender.send((public_key, response));
            }),
        );
        assert!(accepted);
        assert!(queue.run_until_remote_task(Duration::from_secs(10)));

        let (public_key, response) = receiver.try_recv().expect("the policy is replied");
        // The reply carries the key of the service, which is the same object.
        let service_key = service.base.public_key().expect("public key");
        assert!(Arc::ptr_eq(&public_key, service_key));

        let response = response.expect("policy is signed");
        assert_eq!(Some(vec![7, 8]), response.new_public_key);
        let expected_data = policy().encode();
        assert_eq!(Some(expected_data.clone()), response.policy_data);
        let mut expected_signature = vec![2];
        expected_signature.extend(expected_data.iter().rev());
        assert_eq!(Some(expected_signature), response.policy_data_signature);
        assert_eq!(
            Some(PolicyFetchRequest_SignatureType::SHA256_RSA),
            response.policy_data_signature_type
        );
    }

    #[test]
    fn assemble_and_sign_policy_async_needs_a_runner_and_the_owner_key() {
        let queue = Rc::new(TaskQueue::default());
        let not_owner = settings(queue.clone());
        let owner = owner_settings(queue.clone());
        let runs = Cell::new(0);
        let counting_runner = |task: Box<dyn FnOnce() + Send>| {
            runs.set(runs.get() + 1);
            drop(task);
            true
        };
        let refusing_runner = |_task: Box<dyn FnOnce() + Send>| false;
        let no_reply = || -> AssembleAndSignPolicyAsyncCallback {
            Box::new(|_, _| panic!("no reply expected"))
        };

        // Not the owner: no keys, so nothing runs.
        assert!(!not_owner.base.assemble_and_sign_policy_async(
            Some(&counting_runner),
            policy(),
            no_reply()
        ));
        // No runner, as a null task runner in the C++.
        assert!(!owner
            .base
            .assemble_and_sign_policy_async(None, policy(), no_reply()));
        // A runner that has shut down drops the call.
        assert!(!owner.base.assemble_and_sign_policy_async(
            Some(&refusing_runner),
            policy(),
            no_reply()
        ));
        assert_eq!(0, runs.get());

        // The owner with a runner: the task is handed to the runner.
        assert!(owner.base.assemble_and_sign_policy_async(
            Some(&counting_runner),
            policy(),
            no_reply()
        ));
        assert_eq!(1, runs.get());
        queue.run_until_idle();
    }

    #[test]
    fn as_weak_ptr_is_empty_once_the_service_is_dropped() {
        let queue = Rc::new(TaskQueue::default());
        let service = Rc::new(RefCell::new(settings(queue)));
        let weak = as_weak_ptr(&service);
        assert!(weak.upgrade().is_some());
        drop(service);
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn reload_keypair_loads_the_keys_and_answers_the_pending_callbacks() {
        let queue = Rc::new(TaskQueue::default());
        let service = Rc::new(RefCell::new(settings(queue.clone())));
        let answers = Rc::new(RefCell::new(Vec::new()));
        let answers_clone = answers.clone();
        service
            .borrow_mut()
            .base
            .is_owner_async(Box::new(move |is_owner| {
                answers_clone.borrow_mut().push(is_owner)
            }));

        reload_keypair(&service);
        assert!(!service.borrow().base.is_ready());
        queue.run_until_idle();

        assert!(service.borrow().base.is_ready());
        assert!(!service.borrow().base.is_owner());
        assert_eq!(vec![false], *answers.borrow());
        assert_eq!(1, service.borrow().post_loaded_count);
    }

    #[test]
    fn reload_keypair_does_nothing_once_the_service_is_gone() {
        let queue = Rc::new(TaskQueue::default());
        let service = Rc::new(RefCell::new(settings(queue.clone())));
        let weak = as_weak_ptr(&service);
        reload_keypair(&service);
        // The queued callback holds only a weak pointer: the service is freed.
        drop(service);
        assert!(weak.upgrade().is_none());
        queue.run_until_idle();
        assert!(weak.upgrade().is_none());
    }
}
