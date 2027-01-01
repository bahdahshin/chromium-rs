// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/unexportable_keys/unexportable_key_loader.h` and `.cc`.
//!
//! `UnexportableKeyLoader` loads a signing key from the service in the
//! background, and lets callers wait for it. The C++ `WeakPtrFactory` is a
//! `Weak` reference to the shared state here: the service callback only runs
//! the load if the loader is still alive.
//!
//! The C++ `UnexportableKeyService&` is a `&dyn UnexportableKeyService`. The
//! loader does not own the service, so the service must outlive the loader, as
//! in C++.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use components_prefs_s1::background_task_priority::BackgroundTaskPriority;
use components_prefs_s1::service_error::{ServiceError, ServiceErrorOr};
use components_prefs_s1::unexportable_key_id::UnexportableSigningKeyId;
use components_prefs_s1::unexportable_key_service::UnexportableKeyService;
use third_party_api::crypto::SignatureKind;

/// A callback that receives the key id, or the error, once the key is loaded.
pub type KeyLoadedCallback = Box<dyn FnOnce(ServiceErrorOr<UnexportableSigningKeyId>)>;

/// `UnexportableKeyLoader::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// The load has not started.
    NotStarted,
    /// The load was started and has not finished.
    Loading,
    /// The load has finished, and the result is stored.
    Ready,
}

/// The state that the loader and the service callback share.
struct Inner {
    /// `key_id_or_error_`: starts as `kKeyNotReady`.
    key_id_or_error: ServiceErrorOr<UnexportableSigningKeyId>,
    state: State,
    /// `on_load_callbacks_`: run once, when the key is loaded.
    on_load_callbacks: Vec<KeyLoadedCallback>,
}

impl Drop for Inner {
    /// Runs the callbacks that are still waiting, with `kOperationCancelled`.
    fn drop(&mut self) {
        for callback in std::mem::take(&mut self.on_load_callbacks) {
            callback(Err(ServiceError::kOperationCancelled));
        }
    }
}

/// `UnexportableKeyLoader`.
pub struct UnexportableKeyLoader {
    inner: Rc<RefCell<Inner>>,
}

impl UnexportableKeyLoader {
    /// `CreateFromWrappedKey`: loads the key that `wrapped_key` wraps.
    pub fn create_from_wrapped_key(
        service: &dyn UnexportableKeyService,
        wrapped_key: &[u8],
        priority: BackgroundTaskPriority,
    ) -> Self {
        let loader = Self::new();
        loader.load_from_wrapped_key(service, wrapped_key, priority);
        loader
    }

    /// `CreateWithNewKey`: generates a new key.
    pub fn create_with_new_key(
        service: &dyn UnexportableKeyService,
        acceptable_algorithms: &[SignatureKind],
        priority: BackgroundTaskPriority,
    ) -> Self {
        let loader = Self::new();
        loader.generate_new_key(service, acceptable_algorithms, priority);
        loader
    }

    fn new() -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                key_id_or_error: Err(ServiceError::kKeyNotReady),
                state: State::NotStarted,
                on_load_callbacks: Vec::new(),
            })),
        }
    }

    /// `InvokeCallbackAfterKeyLoaded`: runs `callback` now if the key is
    /// loaded, and otherwise once it is loaded. The C++ `CHECK`s that the state
    /// is loading, which is a panic here.
    ///
    /// # Panics
    ///
    /// If the state is [`State::NotStarted`], which the C++ `CHECK_EQ` rejects.
    pub fn invoke_callback_after_key_loaded(&self, callback: KeyLoadedCallback) {
        let mut inner = self.inner.borrow_mut();
        if inner.state == State::Ready {
            let result = inner.key_id_or_error.clone();
            // The borrow is released before the callback runs, so it can use
            // the loader.
            drop(inner);
            callback(result);
            return;
        }
        assert_eq!(inner.state, State::Loading, "CHECK_EQ(state_, kLoading)");
        inner.on_load_callbacks.push(callback);
    }

    /// `GetKeyIdOrError`.
    pub fn get_key_id_or_error(&self) -> ServiceErrorOr<UnexportableSigningKeyId> {
        self.inner.borrow().key_id_or_error.clone()
    }

    /// `GetStateForTesting`.
    pub fn get_state_for_testing(&self) -> State {
        self.inner.borrow().state
    }

    fn load_from_wrapped_key(
        &self,
        service: &dyn UnexportableKeyService,
        wrapped_key: &[u8],
        priority: BackgroundTaskPriority,
    ) {
        self.start_loading();
        service.from_wrapped_signing_key_slowly_async(
            wrapped_key,
            priority,
            self.on_key_loaded_callback(),
        );
    }

    fn generate_new_key(
        &self,
        service: &dyn UnexportableKeyService,
        acceptable_algorithms: &[SignatureKind],
        priority: BackgroundTaskPriority,
    ) {
        self.start_loading();
        service.generate_signing_key_slowly_async(
            acceptable_algorithms,
            priority,
            self.on_key_loaded_callback(),
        );
    }

    /// Moves the state from not started to loading. The C++ `CHECK_EQ`s that
    /// the state is not started.
    ///
    /// # Panics
    ///
    /// If the loader was already started.
    fn start_loading(&self) {
        let mut inner = self.inner.borrow_mut();
        assert_eq!(
            inner.state,
            State::NotStarted,
            "CHECK_EQ(state_, kNotStarted)"
        );
        inner.state = State::Loading;
    }

    /// The callback for the service. It holds only a `Weak`, so it does nothing
    /// once the loader is dropped.
    fn on_key_loaded_callback(&self) -> KeyLoadedCallback {
        let weak: Weak<RefCell<Inner>> = Rc::downgrade(&self.inner);
        Box::new(move |result| {
            if let Some(inner) = weak.upgrade() {
                on_key_loaded(&inner, result);
            }
        })
    }
}

/// `OnKeyLoaded`: stores the result and runs the waiting callbacks. The
/// borrow is released before the callbacks run.
///
/// # Panics
///
/// If the state is not loading, which the C++ `CHECK_EQ` rejects.
fn on_key_loaded(inner: &Rc<RefCell<Inner>>, result: ServiceErrorOr<UnexportableSigningKeyId>) {
    let callbacks = {
        let mut inner = inner.borrow_mut();
        assert_eq!(inner.state, State::Loading, "CHECK_EQ(state_, kLoading)");
        inner.state = State::Ready;
        inner.key_id_or_error = result.clone();
        std::mem::take(&mut inner.on_load_callbacks)
    };
    for callback in callbacks {
        callback(result.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::Time;
    use chromium_mojom::components::unexportable_keys::mojom::unexportable_key_service::AttestationStatement;
    use components_prefs_s1::unexportable_key_id::UnexportableAttestationKeyId;
    use std::cell::Cell;
    use std::collections::VecDeque;

    /// A service that does not do the work in the call. It queues each result
    /// and gives it on [`FakeService::run_background_tasks`], as the C++
    /// `QUEUED` task environment does. Its key provider can be missing, which
    /// makes key generation fail.
    struct FakeService {
        pending: RefCell<VecDeque<Box<dyn FnOnce()>>>,
        provider_available: Cell<bool>,
    }

    impl FakeService {
        fn new() -> Self {
            Self {
                pending: RefCell::new(VecDeque::new()),
                provider_available: Cell::new(true),
            }
        }

        fn run_background_tasks(&self) {
            loop {
                let next = self.pending.borrow_mut().pop_front();
                match next {
                    Some(task) => task(),
                    None => break,
                }
            }
        }

        fn result(&self) -> ServiceErrorOr<UnexportableSigningKeyId> {
            if self.provider_available.get() {
                Ok(UnexportableSigningKeyId::default())
            } else {
                Err(ServiceError::kNoKeyProvider)
            }
        }
    }

    impl UnexportableKeyService for FakeService {
        fn generate_signing_key_slowly_async(
            &self,
            _acceptable_algorithms: &[SignatureKind],
            _priority: BackgroundTaskPriority,
            callback: KeyLoadedCallback,
        ) {
            let result = self.result();
            self.pending
                .borrow_mut()
                .push_back(Box::new(move || callback(result)));
        }

        fn from_wrapped_signing_key_slowly_async(
            &self,
            _wrapped_key: &[u8],
            _priority: BackgroundTaskPriority,
            callback: KeyLoadedCallback,
        ) {
            let result = self.result();
            self.pending
                .borrow_mut()
                .push_back(Box::new(move || callback(result)));
        }

        fn generate_attestation_key_slowly_async(
            &self,
            _acceptable_algorithms: &[SignatureKind],
            _priority: BackgroundTaskPriority,
            _callback: Box<dyn FnOnce(ServiceErrorOr<UnexportableAttestationKeyId>)>,
        ) {
            panic!("not used by the loader tests");
        }

        fn from_wrapped_attestation_key_slowly_async(
            &self,
            _wrapped_key: &[u8],
            _priority: BackgroundTaskPriority,
            _callback: Box<dyn FnOnce(ServiceErrorOr<UnexportableAttestationKeyId>)>,
        ) {
            panic!("not used by the loader tests");
        }

        fn get_all_keys_for_garbage_collection_slowly_async(
            &self,
            _priority: BackgroundTaskPriority,
            _callback: Box<dyn FnOnce(ServiceErrorOr<Vec<UnexportableSigningKeyId>>)>,
        ) {
            panic!("not used by the loader tests");
        }

        /// The fake signature is the data itself, so a test can check it.
        fn sign_slowly_async(
            &self,
            _key_id: UnexportableSigningKeyId,
            data: &[u8],
            _priority: BackgroundTaskPriority,
            callback: Box<dyn FnOnce(ServiceErrorOr<Vec<u8>>)>,
        ) {
            let result = Ok(data.to_vec());
            self.pending
                .borrow_mut()
                .push_back(Box::new(move || callback(result)));
        }

        fn certify_slowly_async(
            &self,
            _attestation_key_id: UnexportableAttestationKeyId,
            _signing_key_id: UnexportableSigningKeyId,
            _challenge: &[u8],
            _priority: BackgroundTaskPriority,
            _callback: Box<dyn FnOnce(ServiceErrorOr<AttestationStatement>)>,
        ) {
            panic!("not used by the loader tests");
        }

        fn delete_keys_slowly_async(
            &self,
            _key_ids: &[UnexportableSigningKeyId],
            _priority: BackgroundTaskPriority,
            _callback: Box<dyn FnOnce(ServiceErrorOr<usize>)>,
        ) {
            panic!("not used by the loader tests");
        }

        fn delete_all_keys_slowly_async(&self, _callback: Box<dyn FnOnce(ServiceErrorOr<usize>)>) {
            panic!("not used by the loader tests");
        }

        fn get_subject_public_key_info(
            &self,
            _key_id: &UnexportableSigningKeyId,
        ) -> ServiceErrorOr<Vec<u8>> {
            panic!("not used by the loader tests");
        }

        fn get_wrapped_key(&self, _key_id: &UnexportableSigningKeyId) -> ServiceErrorOr<Vec<u8>> {
            panic!("not used by the loader tests");
        }

        fn get_algorithm(
            &self,
            _key_id: &UnexportableSigningKeyId,
        ) -> ServiceErrorOr<SignatureKind> {
            panic!("not used by the loader tests");
        }

        fn get_key_tag(&self, _key_id: &UnexportableSigningKeyId) -> ServiceErrorOr<String> {
            panic!("not used by the loader tests");
        }

        fn get_creation_time(&self, _key_id: &UnexportableSigningKeyId) -> ServiceErrorOr<Time> {
            panic!("not used by the loader tests");
        }
    }

    fn new_key_loader(service: &FakeService) -> UnexportableKeyLoader {
        UnexportableKeyLoader::create_with_new_key(
            service,
            &[SignatureKind::EcdsaSha256],
            BackgroundTaskPriority::kUserVisible,
        )
    }

    /// Holds the outcome of a callback in a shared cell, as a `TestFuture` does.
    fn future() -> (
        KeyLoadedCallback,
        Rc<RefCell<Option<ServiceErrorOr<UnexportableSigningKeyId>>>>,
    ) {
        let slot = Rc::new(RefCell::new(None));
        let writer = Rc::clone(&slot);
        (
            Box::new(move |result| *writer.borrow_mut() = Some(result)),
            slot,
        )
    }

    /// Tests that a key loaded from a wrapped key is cached: loading completes
    /// asynchronously, and a later callback runs at once.
    #[test]
    fn create_from_wrapped_key_cached() {
        let service = FakeService::new();
        let loader = UnexportableKeyLoader::create_from_wrapped_key(
            &service,
            &[1, 2, 3],
            BackgroundTaskPriority::kUserVisible,
        );
        assert_eq!(loader.get_state_for_testing(), State::Loading);
        assert_eq!(
            loader.get_key_id_or_error(),
            Err(ServiceError::kKeyNotReady)
        );
        service.run_background_tasks();
        assert_eq!(loader.get_state_for_testing(), State::Ready);
        assert!(loader.get_key_id_or_error().is_ok());
        let (callback, slot) = future();
        loader.invoke_callback_after_key_loaded(callback);
        assert_eq!(*slot.borrow(), Some(loader.get_key_id_or_error()));
    }

    /// Tests that a key loaded from a wrapped key completes its callback later.
    #[test]
    fn create_from_wrapped_key_async() {
        let service = FakeService::new();
        let loader = UnexportableKeyLoader::create_from_wrapped_key(
            &service,
            &[1, 2, 3],
            BackgroundTaskPriority::kUserVisible,
        );
        assert_eq!(loader.get_state_for_testing(), State::Loading);
        assert_eq!(
            loader.get_key_id_or_error(),
            Err(ServiceError::kKeyNotReady)
        );
        let (callback, slot) = future();
        loader.invoke_callback_after_key_loaded(callback);
        assert!(slot.borrow().is_none());
        service.run_background_tasks();
        assert_eq!(loader.get_state_for_testing(), State::Ready);
        assert!(loader.get_key_id_or_error().is_ok());
        assert_eq!(*slot.borrow(), Some(loader.get_key_id_or_error()));
    }

    /// Tests that every callback registered before loading runs once loaded.
    #[test]
    fn create_from_wrapped_key_multiple_callbacks() {
        let service = FakeService::new();
        let loader = UnexportableKeyLoader::create_from_wrapped_key(
            &service,
            &[1, 2, 3],
            BackgroundTaskPriority::kUserVisible,
        );
        let futures: Vec<_> = (0..5)
            .map(|_| {
                let (callback, slot) = future();
                loader.invoke_callback_after_key_loaded(callback);
                slot
            })
            .collect();
        for slot in &futures {
            assert!(slot.borrow().is_none());
        }
        service.run_background_tasks();
        assert_eq!(loader.get_state_for_testing(), State::Ready);
        for slot in &futures {
            assert_eq!(*slot.borrow(), Some(loader.get_key_id_or_error()));
        }
    }

    /// Tests that a new key is generated and its callback runs once loaded.
    #[test]
    fn create_with_new_key() {
        let service = FakeService::new();
        let loader = new_key_loader(&service);
        assert_eq!(loader.get_state_for_testing(), State::Loading);
        assert_eq!(
            loader.get_key_id_or_error(),
            Err(ServiceError::kKeyNotReady)
        );
        let (callback, slot) = future();
        loader.invoke_callback_after_key_loaded(callback);
        assert!(slot.borrow().is_none());
        service.run_background_tasks();
        assert_eq!(loader.get_state_for_testing(), State::Ready);
        assert!(loader.get_key_id_or_error().is_ok());
        assert_eq!(*slot.borrow(), Some(loader.get_key_id_or_error()));
    }

    /// Tests that a failure to generate a key is stored as the result.
    #[test]
    fn create_with_new_key_failure() {
        let service = FakeService::new();
        service.provider_available.set(false);
        let loader = new_key_loader(&service);
        assert_eq!(loader.get_state_for_testing(), State::Loading);
        assert_eq!(
            loader.get_key_id_or_error(),
            Err(ServiceError::kKeyNotReady)
        );
        service.run_background_tasks();
        assert_eq!(loader.get_state_for_testing(), State::Ready);
        assert_eq!(
            loader.get_key_id_or_error(),
            Err(ServiceError::kNoKeyProvider)
        );
    }

    /// `SignDataAfterLoading`: a callback that the loader runs once the key is
    /// loaded signs data with the loaded key. The fake service signs with the
    /// data itself.
    #[test]
    fn sign_data_after_loading() {
        let service = Rc::new(FakeService::new());
        let loader = new_key_loader(&service);
        let sign_slot: Rc<RefCell<Option<ServiceErrorOr<Vec<u8>>>>> = Rc::new(RefCell::new(None));
        let sign_writer = Rc::clone(&sign_slot);
        let service_in_callback = Rc::clone(&service);
        loader.invoke_callback_after_key_loaded(Box::new(move |key_id_or_error| {
            let key_id = key_id_or_error.expect("the key is loaded");
            service_in_callback.sign_slowly_async(
                key_id,
                &[1, 2, 3],
                BackgroundTaskPriority::kUserVisible,
                Box::new(move |signature| *sign_writer.borrow_mut() = Some(signature)),
            );
        }));
        assert!(sign_slot.borrow().is_none());
        service.run_background_tasks();
        assert_eq!(*sign_slot.borrow(), Some(Ok(vec![1, 2, 3])));
    }

    /// Tests that dropping the loader while loading cancels the waiting
    /// callbacks. The service callback then does nothing.
    #[test]
    fn deletion_while_loading() {
        let service = FakeService::new();
        let loader = new_key_loader(&service);
        assert_eq!(loader.get_state_for_testing(), State::Loading);
        let (callback, slot) = future();
        loader.invoke_callback_after_key_loaded(callback);
        assert!(slot.borrow().is_none());
        drop(loader);
        assert_eq!(*slot.borrow(), Some(Err(ServiceError::kOperationCancelled)));
        // The pending service callback must not touch the dropped loader.
        service.run_background_tasks();
    }
}
