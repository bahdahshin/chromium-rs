// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/attestation/attestation_features.{h,cc}`.
//!
//! The C++ singleton reads the attestation client and the current thread's task
//! runner from globals. Here the caller passes them in: `initialize` takes the
//! client and a [`DelayedTasks`] queue, and `set_for_testing` takes the queue
//! too. The singleton itself is per thread.

use std::cell::{Cell, RefCell};
use std::marker::PhantomData;
use std::rc::{Rc, Weak};

use chromeos_ash_s14::attestation_client::{
    AttestationClient, AttestationMessages, AttestationStatus,
};
use chromium_base::task::TaskQueue;
use chromium_base::time::{TimeDelta, TimeTicks};

/// `kPrepareFeaturesTimeout`.
pub const PREPARE_FEATURES_TIMEOUT: TimeDelta = TimeDelta::from_secs(60);
/// `kGetFeaturesTimeout`.
pub const GET_FEATURES_TIMEOUT: TimeDelta = TimeDelta::from_secs(60);
/// `kRetryDelay`.
pub const RETRY_DELAY: TimeDelta = TimeDelta::from_secs(1);

/// The task runner of `base::SingleThreadTaskRunner::GetCurrentDefault()`: the
/// delayed posting and the clock that the C++ reads with `TimeTicks::Now()`.
pub trait DelayedTasks {
    /// `base::TimeTicks::Now()`.
    fn now_ticks(&self) -> TimeTicks;

    /// `PostDelayedTask`.
    fn post_delayed(&self, delay: TimeDelta, task: Box<dyn FnOnce()>);
}

impl DelayedTasks for TaskQueue {
    fn now_ticks(&self) -> TimeTicks {
        chromium_base::time::Clock::now_ticks(self)
    }

    fn post_delayed(&self, delay: TimeDelta, task: Box<dyn FnOnce()>) {
        TaskQueue::post_delayed(self, delay, task);
    }
}

/// The key types of `::attestation::GetFeaturesReply::supported_key_types`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SupportedKeyType {
    /// `KEY_TYPE_RSA`.
    Rsa,
    /// `KEY_TYPE_ECC`.
    Ecc,
    /// Any other value: the C++ switch ignores it.
    Other,
}

/// The reply of `GetFeatures`, as the C++ reads it.
pub trait FeaturesReply {
    /// `status()`.
    fn status(&self) -> AttestationStatus;
    /// `is_available()`.
    fn is_available(&self) -> bool;
    /// `supported_key_types()`.
    fn supported_key_types(&self) -> Vec<SupportedKeyType>;
}

/// The two calls of the attestation client that the features use.
pub trait FeaturesClient {
    /// `::attestation::GetFeaturesRequest`.
    type GetFeaturesRequest: Default;
    /// `::attestation::GetFeaturesReply`.
    type GetFeaturesReply: FeaturesReply;

    /// `WaitForServiceToBeAvailable`.
    fn wait_for_service_to_be_available(&self, callback: Box<dyn FnOnce(bool)>);

    /// `GetFeatures`.
    fn get_features(
        &self,
        request: &Self::GetFeaturesRequest,
        callback: Box<dyn FnOnce(Self::GetFeaturesReply)>,
    );
}

/// Uses an [`AttestationClient`] as a [`FeaturesClient`], with the messages `M`.
pub struct ClientFeatures<M, C> {
    /// The client that the calls go to.
    pub client: C,
    _messages: PhantomData<fn() -> M>,
}

impl<M, C> ClientFeatures<M, C> {
    /// Wraps `client`.
    pub fn new(client: C) -> Self {
        Self {
            client,
            _messages: PhantomData,
        }
    }
}

impl<M, C> FeaturesClient for ClientFeatures<M, C>
where
    M: AttestationMessages,
    C: AttestationClient<M>,
    M::GetFeaturesRequest: Default,
    M::GetFeaturesReply: FeaturesReply,
{
    type GetFeaturesRequest = M::GetFeaturesRequest;
    type GetFeaturesReply = M::GetFeaturesReply;

    fn wait_for_service_to_be_available(&self, callback: Box<dyn FnOnce(bool)>) {
        AttestationClient::wait_for_service_to_be_available(&self.client, callback);
    }

    fn get_features(
        &self,
        request: &Self::GetFeaturesRequest,
        callback: Box<dyn FnOnce(Self::GetFeaturesReply)>,
    ) {
        AttestationClient::get_features(&self.client, request, callback);
    }
}

/// `AttestationFeatures`. Implementations: the real one, and the stub.
pub trait AttestationFeatures {
    /// `Init`.
    fn init(&self);

    /// `IsAttestationAvailable`: the availability of the attestation service,
    /// for example preparation, enrollment and certification.
    fn is_attestation_available(&self) -> bool;

    /// `IsRsaSupported`.
    fn is_rsa_supported(&self) -> bool;

    /// `IsEccSupported`.
    fn is_ecc_supported(&self) -> bool;
}

/// The callback of `GetFeatures`: the features, or `None` if they could not be
/// prepared in time.
pub type AttestationFeaturesCallback = Box<dyn FnOnce(Option<Rc<dyn AttestationFeatures>>)>;

/// `g_attestation_features`, `g_is_ready` and the related flags.
#[derive(Default)]
struct Global {
    features: Option<Rc<dyn AttestationFeatures>>,
    is_ready: bool,
    using_attestation_features_for_testing: bool,
    tasks: Option<Rc<dyn DelayedTasks>>,
}

thread_local! {
    static GLOBAL: RefCell<Global> = RefCell::new(Global::default());
}

/// `GetFeaturesInternal`. Runs `callback` at once if the features are ready,
/// or with `None` after `end_time`. Otherwise it retries once a second.
fn get_features_internal(end_time: TimeTicks, callback: AttestationFeaturesCallback) {
    let (is_ready, features, tasks) = GLOBAL.with(|global| {
        let global = global.borrow();
        (
            global.is_ready,
            global.features.clone(),
            global.tasks.clone(),
        )
    });
    if is_ready {
        callback(features);
        return;
    }
    let Some(tasks) = tasks else {
        callback(None);
        return;
    };
    if tasks.now_ticks() >= end_time {
        callback(None);
        return;
    }
    let retry_tasks = tasks.clone();
    retry_tasks.post_delayed(
        RETRY_DELAY,
        Box::new(move || get_features_internal(end_time, callback)),
    );
}

/// `AttestationFeatures::Initialize`: installs the real features, then calls
/// `Init()` on them. Does nothing while a test instance is installed.
///
/// # Panics
///
/// Panics in debug builds if the features are already installed (`DCHECK`).
pub fn initialize<C>(client: C, tasks: Rc<dyn DelayedTasks>)
where
    C: FeaturesClient + 'static,
{
    let using_for_testing =
        GLOBAL.with(|global| global.borrow().using_attestation_features_for_testing);
    if using_for_testing {
        return;
    }
    debug_assert!(GLOBAL.with(|global| global.borrow().features.is_none()));
    let imp: Rc<dyn AttestationFeatures> = Rc::new(AttestationFeaturesImpl::new(client));
    GLOBAL.with(|global| {
        let mut global = global.borrow_mut();
        global.features = Some(imp.clone());
        global.tasks = Some(tasks);
    });
    imp.init();
}

/// `AttestationFeatures::IsInitialized`.
pub fn is_initialized() -> bool {
    GLOBAL.with(|global| global.borrow().features.is_some())
}

/// `AttestationFeatures::Shutdown`.
///
/// # Panics
///
/// Panics in debug builds if the features are not installed (`DCHECK`).
pub fn shutdown() {
    let using_for_testing =
        GLOBAL.with(|global| global.borrow().using_attestation_features_for_testing);
    if using_for_testing {
        return;
    }
    let features = GLOBAL.with(|global| {
        let mut global = global.borrow_mut();
        global.is_ready = false;
        global.features.take()
    });
    debug_assert!(features.is_some());
    drop(features);
}

/// `AttestationFeatures::Get`. The C++ `DCHECK`s that the features are installed;
/// here `None` is returned instead.
pub fn get() -> Option<Rc<dyn AttestationFeatures>> {
    GLOBAL.with(|global| global.borrow().features.clone())
}

/// `AttestationFeatures::GetFeatures`: runs `callback` with the features once
/// they are prepared, or with `None` if they are not installed or are not
/// prepared within 60 seconds.
pub fn get_features(callback: AttestationFeaturesCallback) {
    let (features, tasks) = GLOBAL.with(|global| {
        let global = global.borrow();
        (global.features.clone(), global.tasks.clone())
    });
    let (Some(_), Some(tasks)) = (features, tasks) else {
        // LOG(ERROR): the features have not been initialized.
        callback(None);
        return;
    };
    let end_time = tasks.now_ticks() + GET_FEATURES_TIMEOUT;
    get_features_internal(end_time, callback);
}

/// `AttestationFeatures::SetForTesting`: installs `test_instance`, which is
/// ready at once. Call [`shutdown_for_testing`] before the instance is dropped.
///
/// # Panics
///
/// Panics in debug builds if features are installed or a test instance is in use.
pub fn set_for_testing(test_instance: Rc<dyn AttestationFeatures>, tasks: Rc<dyn DelayedTasks>) {
    GLOBAL.with(|global| {
        let mut global = global.borrow_mut();
        debug_assert!(global.features.is_none());
        debug_assert!(!global.using_attestation_features_for_testing);
        global.features = Some(test_instance);
        global.tasks = Some(tasks);
        global.is_ready = true;
        global.using_attestation_features_for_testing = true;
    });
}

/// `AttestationFeatures::ShutdownForTesting`. The test instance is not dropped
/// here: the owner keeps it.
///
/// # Panics
///
/// Panics in debug builds if no test instance is in use.
pub fn shutdown_for_testing() {
    GLOBAL.with(|global| {
        let mut global = global.borrow_mut();
        debug_assert!(global.using_attestation_features_for_testing);
        global.features = None;
        global.is_ready = false;
        global.using_attestation_features_for_testing = false;
    });
}

/// The state of `AttestationFeaturesImpl`. Callbacks hold a `Weak` to it, as the
/// C++ holds a `WeakPtr`: they do nothing once the impl is dropped.
struct ImplState<C> {
    client: C,
    is_available: Cell<bool>,
    is_rsa_supported: Cell<bool>,
    is_ecc_supported: Cell<bool>,
}

/// `AttestationFeaturesImpl`: the real features, prepared from the client.
pub struct AttestationFeaturesImpl<C> {
    state: Rc<ImplState<C>>,
}

impl<C> AttestationFeaturesImpl<C>
where
    C: FeaturesClient + 'static,
{
    /// `AttestationFeaturesImpl(AttestationClient*)`.
    pub fn new(client: C) -> Self {
        Self {
            state: Rc::new(ImplState {
                client,
                is_available: Cell::new(false),
                is_rsa_supported: Cell::new(false),
                is_ecc_supported: Cell::new(false),
            }),
        }
    }

    /// `OnAttestationServiceAvailable`: waits for the service, then prepares the
    /// features with a 60 second budget.
    fn wait_for_service(&self) {
        let weak: Weak<ImplState<C>> = Rc::downgrade(&self.state);
        self.state
            .client
            .wait_for_service_to_be_available(Box::new(move |_service_is_ready| {
                // LOG(ERROR) when the service is not ready; the features are
                // prepared anyway.
                let Some(state) = weak.upgrade() else {
                    return;
                };
                let Some(tasks) = current_tasks() else {
                    return;
                };
                let end_time = tasks.now_ticks() + PREPARE_FEATURES_TIMEOUT;
                prepare_features(&state, end_time);
            }));
    }
}

/// The task runner of the installed features.
fn current_tasks() -> Option<Rc<dyn DelayedTasks>> {
    GLOBAL.with(|global| global.borrow().tasks.clone())
}

/// `PrepareFeatures`: asks the client for the features.
fn prepare_features<C>(state: &Rc<ImplState<C>>, end_time: TimeTicks)
where
    C: FeaturesClient + 'static,
{
    let weak = Rc::downgrade(state);
    let request = C::GetFeaturesRequest::default();
    state.client.get_features(
        &request,
        Box::new(move |reply| {
            if let Some(state) = weak.upgrade() {
                on_prepare_features_complete(&state, end_time, &reply);
            }
        }),
    );
}

/// `OnPrepareFeaturesComplete`: records the reply. A failed reply is retried
/// once a second until `end_time`.
fn on_prepare_features_complete<C>(
    state: &Rc<ImplState<C>>,
    end_time: TimeTicks,
    reply: &C::GetFeaturesReply,
) where
    C: FeaturesClient + 'static,
{
    if reply.status() != AttestationStatus::STATUS_SUCCESS {
        // LOG(ERROR): failed to get the features.
        if let Some(tasks) = current_tasks() {
            if tasks.now_ticks() < end_time {
                let weak = Rc::downgrade(state);
                tasks.post_delayed(
                    RETRY_DELAY,
                    Box::new(move || {
                        if let Some(state) = weak.upgrade() {
                            prepare_features(&state, end_time);
                        }
                    }),
                );
            }
        }
        return;
    }
    state.is_available.set(reply.is_available());
    for supported_type in reply.supported_key_types() {
        match supported_type {
            SupportedKeyType::Rsa => state.is_rsa_supported.set(true),
            SupportedKeyType::Ecc => state.is_ecc_supported.set(true),
            SupportedKeyType::Other => {}
        }
    }
    GLOBAL.with(|global| global.borrow_mut().is_ready = true);
}

impl<C> AttestationFeatures for AttestationFeaturesImpl<C>
where
    C: FeaturesClient + 'static,
{
    fn init(&self) {
        self.wait_for_service();
    }

    fn is_attestation_available(&self) -> bool {
        self.state.is_available.get()
    }

    fn is_rsa_supported(&self) -> bool {
        self.state.is_rsa_supported.get()
    }

    fn is_ecc_supported(&self) -> bool {
        self.state.is_ecc_supported.get()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// The reply of the fake client.
    #[derive(Clone, Debug, Default)]
    struct FakeReply {
        status: AttestationStatus,
        is_available: bool,
        supported_key_types: Vec<SupportedKeyType>,
    }

    impl FeaturesReply for FakeReply {
        fn status(&self) -> AttestationStatus {
            self.status
        }

        fn is_available(&self) -> bool {
            self.is_available
        }

        fn supported_key_types(&self) -> Vec<SupportedKeyType> {
            self.supported_key_types.clone()
        }
    }

    /// A client that answers at once: the service is available, and
    /// `GetFeatures` returns `reply`.
    #[derive(Default)]
    struct FakeClient {
        reply: RefCell<FakeReply>,
    }

    impl FeaturesClient for FakeClient {
        type GetFeaturesRequest = ();
        type GetFeaturesReply = FakeReply;

        fn wait_for_service_to_be_available(&self, callback: Box<dyn FnOnce(bool)>) {
            callback(true);
        }

        fn get_features(&self, _request: &(), callback: Box<dyn FnOnce(FakeReply)>) {
            callback(self.reply.borrow().clone());
        }
    }

    /// Runs `GetFeatures` and returns what the callback got.
    fn get_features_now() -> Option<Option<Rc<dyn AttestationFeatures>>> {
        let result = Rc::new(RefCell::new(None));
        let sink = result.clone();
        get_features(Box::new(move |features| {
            *sink.borrow_mut() = Some(features);
        }));
        let out = result.borrow_mut().take();
        out
    }

    /// Creates a fake client with `reply`, installs the features, and returns
    /// the task queue they use.
    fn initialize_with(reply: FakeReply) -> TaskQueue {
        let client = FakeClient::default();
        *client.reply.borrow_mut() = reply;
        let tasks = TaskQueue::default();
        initialize(client, Rc::new(tasks.clone()));
        tasks
    }

    #[test]
    fn get_features_success() {
        initialize_with(FakeReply {
            status: AttestationStatus::STATUS_SUCCESS,
            is_available: true,
            supported_key_types: vec![SupportedKeyType::Rsa, SupportedKeyType::Ecc],
        });
        let features = get_features_now()
            .flatten()
            .expect("the features are prepared");
        assert!(features.is_attestation_available());
        assert!(features.is_ecc_supported());
        assert!(features.is_rsa_supported());
        shutdown();
    }

    #[test]
    fn get_features_no_supported_key() {
        initialize_with(FakeReply {
            status: AttestationStatus::STATUS_SUCCESS,
            is_available: true,
            supported_key_types: Vec::new(),
        });
        let features = get_features_now()
            .flatten()
            .expect("the features are prepared");
        assert!(features.is_attestation_available());
        assert!(!features.is_ecc_supported());
        assert!(!features.is_rsa_supported());
        shutdown();
    }

    #[test]
    fn get_features_attestation_no_available() {
        initialize_with(FakeReply {
            status: AttestationStatus::STATUS_SUCCESS,
            is_available: false,
            supported_key_types: Vec::new(),
        });
        let features = get_features_now()
            .flatten()
            .expect("the features are prepared");
        assert!(!features.is_attestation_available());
        assert!(!features.is_ecc_supported());
        assert!(!features.is_rsa_supported());
        shutdown();
    }

    #[test]
    fn initialize_get_features_failure() {
        // STATUS_UNEXPECTED_DEVICE_ERROR is defined in attestation/interface.proto,
        // which is not in the source tree, so this uses another status that is
        // not success.
        let tasks = initialize_with(FakeReply {
            status: AttestationStatus::STATUS_DBUS_ERROR,
            is_available: true,
            supported_key_types: Vec::new(),
        });
        // Retries run once a second until the 60 second budget is used up.
        let result = Rc::new(RefCell::new(None));
        let sink = result.clone();
        get_features(Box::new(move |features| {
            *sink.borrow_mut() = Some(features.is_none());
        }));
        tasks.fast_forward_by(chromium_base::time::TimeDelta::from_secs(61));
        assert_eq!(*result.borrow(), Some(true));
        shutdown();
    }
}
