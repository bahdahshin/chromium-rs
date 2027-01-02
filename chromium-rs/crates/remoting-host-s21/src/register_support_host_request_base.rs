// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/register_support_host_request_base.h` and
//! `remoting/host/register_support_host_request_base.cc`.
//!
//! The C++ class is a base class with two pure virtual methods, `RegisterHost`
//! and `CancelPendingRequests`. Here they are the trait [`RegisterHostBackend`],
//! and [`RegisterSupportHostRequestBase`] holds one backend.
//!
//! ## Differences from the C++
//!
//! - The C++ passes `STRINGIZE(VERSION)` and the operating system values from
//!   the build and the system. They are the fields of [`HostEnvironment`].
//! - The C++ callbacks hold `this` unretained. Here they hold a `Weak` to the
//!   shared state, so a callback that arrives after the request was dropped does
//!   nothing.
//! - The C++ listener is the object itself. Here a small target holds a `Weak`
//!   to the shared state and passes the calls on, so the signal strategy does not
//!   keep the request alive.
//! - A result that the backend reports from inside its `RegisterHost` call is
//!   handled after that call returns, since the backend is borrowed while it
//!   runs. The callback runs in the same call to `OnSignalingStateChanged` in
//!   both cases.
//! - `LOG(ERROR)` messages are not ported.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::time::TimeDelta;
use crypto_s2::keypair::KeyLibrary;
use remoting_base_s1::errors::ErrorCode;
use remoting_base_s1::http_status::{Code, HttpStatus};
use remoting_base_s1::rsa_key_pair::RsaKeyPair;
use remoting_base_s6::environment_details::{
    get_build_version, get_operating_system_name, get_operating_system_version,
};
use remoting_host_s12::signal_strategy::{
    Listener as SignalListener, SignalStrategy, State as SignalState,
};
pub use remoting_host_s20::register_support_host_request::RegisterCallback;
use remoting_host_s20::register_support_host_request::RegisterSupportHostRequest;
use remoting_protocol_s3::remote_support_service::RemoteSupportHostStruct;
use sandbox_linux_s1::chromeos_enterprise_params::ChromeOsEnterpriseParams;

/// The values that the C++ reads from the build and from the system.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostEnvironment {
    /// `STRINGIZE(VERSION)`: the version of the host.
    pub version: String,
    /// Whether the build is for ChromeOS. The C++ picks the operating system
    /// name with `BUILDFLAG(IS_CHROMEOS)`.
    pub is_chromeos: bool,
    /// `base::GetLinuxDistro()`, which is the operating system version on Linux
    /// and ChromeOS.
    pub linux_distro: String,
}

/// The callback of [`RegisterHostBackend::register_host`]: the status, the
/// support ID (empty when the status is not OK), and its lifetime.
/// `RegisterHostCallback` in C++.
pub type RegisterHostCallback = Box<dyn FnOnce(&HttpStatus, &str, TimeDelta)>;

/// The two methods that a subclass of `RegisterSupportHostRequestBase` provides.
pub trait RegisterHostBackend {
    /// `RegisterHost`: sends the request. `callback` runs once, with the result.
    /// It may run before this method returns.
    fn register_host(
        &mut self,
        host: &RemoteSupportHostStruct,
        enterprise_params: Option<&ChromeOsEnterpriseParams>,
        callback: RegisterHostCallback,
    );

    /// `CancelPendingRequests`: the callbacks of the requests that are still
    /// running do not run.
    fn cancel_pending_requests(&mut self);
}

/// The signal strategies that this request can use. Its listener is the trait
/// object of the messages of the strategy, so the request can add itself as a
/// listener.
pub trait RegisterSignalStrategy:
    'static
    + SignalStrategy<
        Listener = dyn SignalListener<
            JingleMessage = <Self as SignalStrategy>::JingleMessage,
            JingleMessageReply = <Self as SignalStrategy>::JingleMessageReply,
        >,
    >
{
}

impl<S> RegisterSignalStrategy for S where
    S: 'static
        + SignalStrategy<
            Listener = dyn SignalListener<
                JingleMessage = <S as SignalStrategy>::JingleMessage,
                JingleMessageReply = <S as SignalStrategy>::JingleMessageReply,
            >,
        >
{
}

/// `RegisterSupportHostRequestBase::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RegistrationState {
    NotStarted,
    Registering,
    Registered,
}

/// The state of a request, which the listener and the callbacks share.
struct Inner<S: RegisterSignalStrategy, L: KeyLibrary> {
    signal_strategy: Option<Rc<RefCell<S>>>,
    key_pair: Option<Rc<RsaKeyPair<L>>>,
    callback: Option<RegisterCallback>,
    enterprise_params: Option<ChromeOsEnterpriseParams>,
    authorized_helper: String,
    state: RegistrationState,
    // Set while the backend's `register_host` runs. A result that comes back
    // during that call is kept in `pending_result` until the call has returned.
    registering: bool,
    pending_result: Option<(HttpStatus, String, TimeDelta)>,
}

/// The state of a request, with its backend. The listener and the callbacks
/// hold a `Weak` to it.
pub(crate) struct Shared<S, L, B>
where
    S: RegisterSignalStrategy,
    L: KeyLibrary + 'static,
    B: RegisterHostBackend + 'static,
{
    inner: RefCell<Inner<S, L>>,
    backend: RefCell<B>,
    environment: HostEnvironment,
    // The listener of the signal strategy. The request holds it, so that the
    // strategy only holds a `Weak` to it.
    listener: Rc<RefCell<ListenerTarget<S, L, B>>>,
}

/// The `SignalStrategy::Listener` of a request. It holds a `Weak` to the state,
/// and passes the calls on.
struct ListenerTarget<S, L, B>
where
    S: RegisterSignalStrategy,
    L: KeyLibrary + 'static,
    B: RegisterHostBackend + 'static,
{
    shared: Weak<Shared<S, L, B>>,
}

impl<S, L, B> SignalListener for ListenerTarget<S, L, B>
where
    S: RegisterSignalStrategy,
    L: KeyLibrary + 'static,
    B: RegisterHostBackend + 'static,
{
    type JingleMessage = S::JingleMessage;
    type JingleMessageReply = S::JingleMessageReply;

    fn on_signaling_state_changed(&mut self, state: SignalState) {
        if let Some(shared) = self.shared.upgrade() {
            on_signaling_state_changed(&shared, state);
        }
    }
}

/// `RegisterSupportHostRequestBase`: waits for the signaling connection, then
/// calls `RegisterHost` of its backend once.
pub struct RegisterSupportHostRequestBase<S, L, B>
where
    S: RegisterSignalStrategy,
    L: KeyLibrary + 'static,
    B: RegisterHostBackend + 'static,
{
    shared: Rc<Shared<S, L, B>>,
}

impl<S, L, B> RegisterSupportHostRequestBase<S, L, B>
where
    S: RegisterSignalStrategy,
    L: KeyLibrary + 'static,
    B: RegisterHostBackend + 'static,
{
    /// Makes a request with `backend`, which registers the host, and the values
    /// of `environment`.
    pub fn new(backend: B, environment: HostEnvironment) -> Self {
        let shared = Rc::new_cyclic(|weak: &Weak<Shared<S, L, B>>| Shared {
            inner: RefCell::new(Inner {
                signal_strategy: None,
                key_pair: None,
                callback: None,
                enterprise_params: None,
                authorized_helper: String::new(),
                state: RegistrationState::NotStarted,
                registering: false,
                pending_result: None,
            }),
            backend: RefCell::new(backend),
            environment,
            listener: Rc::new(RefCell::new(ListenerTarget {
                shared: weak.clone(),
            })),
        });
        Self { shared }
    }

    /// Runs `f` with the backend. The backend is not borrowed while the request
    /// calls back into it.
    pub fn with_backend<R>(&self, f: impl FnOnce(&mut B) -> R) -> R {
        f(&mut self.shared.backend.borrow_mut())
    }
}

impl<S, L, B> Drop for Shared<S, L, B>
where
    S: RegisterSignalStrategy,
    L: KeyLibrary + 'static,
    B: RegisterHostBackend + 'static,
{
    fn drop(&mut self) {
        // The C++ destructor removes the request from the signal strategy.
        let signal_strategy = self.inner.get_mut().signal_strategy.take();
        if let Some(signal_strategy) = signal_strategy {
            signal_strategy
                .borrow_mut()
                .remove_listener(&listener_weak(&self.listener));
        }
    }
}

impl<S, L, B> RegisterSupportHostRequest<S, L> for RegisterSupportHostRequestBase<S, L, B>
where
    S: RegisterSignalStrategy,
    L: KeyLibrary + 'static,
    B: RegisterHostBackend + 'static,
{
    fn start_request(
        &mut self,
        signal_strategy: Rc<RefCell<S>>,
        key_pair: Rc<RsaKeyPair<L>>,
        authorized_helper: &str,
        params: Option<ChromeOsEnterpriseParams>,
        callback: RegisterCallback,
    ) {
        {
            let mut inner = self.shared.inner.borrow_mut();
            inner.signal_strategy = Some(Rc::clone(&signal_strategy));
            inner.key_pair = Some(key_pair);
            inner.callback = Some(callback);
            inner.enterprise_params = params;
            inner.authorized_helper = authorized_helper.to_string();
        }
        signal_strategy
            .borrow_mut()
            .add_listener(listener_weak(&self.shared.listener));
    }
}

/// The `Weak` of a listener, as the signal strategy of `S` takes it.
fn listener_weak<S, L, B>(
    listener: &Rc<RefCell<ListenerTarget<S, L, B>>>,
) -> Weak<RefCell<S::Listener>>
where
    S: RegisterSignalStrategy,
    L: KeyLibrary + 'static,
    B: RegisterHostBackend + 'static,
{
    Rc::downgrade(listener) as _
}

/// `MapError`: the error code of a failed registration.
fn map_error(status_code: Code) -> ErrorCode {
    match status_code {
        Code::OK => ErrorCode::Ok,
        Code::DEADLINE_EXCEEDED => ErrorCode::OperationTimeout,
        Code::INVALID_ARGUMENT => ErrorCode::InvalidArgument,
        Code::PERMISSION_DENIED => ErrorCode::UnauthorizedAccount,
        Code::UNAUTHENTICATED => ErrorCode::AuthenticationFailed,
        Code::FAILED_PRECONDITION => ErrorCode::InvalidState,
        Code::NETWORK_ERROR => ErrorCode::NetworkFailure,
        _ => ErrorCode::UnknownError,
    }
}

/// `OnSignalingStateChanged`.
fn on_signaling_state_changed<S, L, B>(shared: &Rc<Shared<S, L, B>>, state: SignalState)
where
    S: RegisterSignalStrategy,
    L: KeyLibrary + 'static,
    B: RegisterHostBackend + 'static,
{
    match state {
        SignalState::Connected => register_host_internal(shared),
        SignalState::Disconnected => {
            run_callback(shared, "", TimeDelta::ZERO, ErrorCode::SignalingError)
        }
        _ => {
            // Do nothing.
        }
    }
}

/// `RegisterHostInternal`: registers the host once the signaling is connected.
fn register_host_internal<S, L, B>(shared: &Rc<Shared<S, L, B>>)
where
    S: RegisterSignalStrategy,
    L: KeyLibrary + 'static,
    B: RegisterHostBackend + 'static,
{
    let (signal_strategy, key_pair, authorized_helper, enterprise_params) = {
        let mut inner = shared.inner.borrow_mut();
        if inner.state != RegistrationState::NotStarted {
            return;
        }
        let (Some(signal_strategy), Some(key_pair)) =
            (inner.signal_strategy.clone(), inner.key_pair.clone())
        else {
            return;
        };
        inner.state = RegistrationState::Registering;
        (
            signal_strategy,
            key_pair,
            inner.authorized_helper.clone(),
            inner.enterprise_params.clone(),
        )
    };

    let mut host = RemoteSupportHostStruct {
        public_key: key_pair.get_public_key(),
        version: get_build_version(&shared.environment.version),
        authorized_helper_email: authorized_helper,
        ..Default::default()
    };
    host.operating_system_info.name = get_operating_system_name(shared.environment.is_chromeos);
    host.operating_system_info.version =
        get_operating_system_version(&shared.environment.linux_distro);

    let local_address = signal_strategy.borrow().get_local_address().clone();
    if let Some((account_id, registration_id)) = local_address.get_ftl_info() {
        host.tachyon_account_info.account_id = account_id;
        host.tachyon_account_info.registration_id = registration_id;
    }
    // Otherwise the local signaling ID is not a valid Tachyon ID. The C++ logs
    // that here.

    shared.inner.borrow_mut().registering = true;
    let callback = register_host_callback(Rc::downgrade(shared));
    shared
        .backend
        .borrow_mut()
        .register_host(&host, enterprise_params.as_ref(), callback);

    // The backend may have answered during the call. Its result is handled now.
    let pending = {
        let mut inner = shared.inner.borrow_mut();
        inner.registering = false;
        inner.pending_result.take()
    };
    if let Some((status, support_id, lifetime)) = pending {
        finish_register_host_result(shared, &status, &support_id, lifetime);
    }
}

/// The callback that the backend gets. It holds a `Weak` to the state.
fn register_host_callback<S, L, B>(shared: Weak<Shared<S, L, B>>) -> RegisterHostCallback
where
    S: RegisterSignalStrategy,
    L: KeyLibrary + 'static,
    B: RegisterHostBackend + 'static,
{
    Box::new(
        move |status: &HttpStatus, support_id: &str, lifetime: TimeDelta| {
            if let Some(shared) = shared.upgrade() {
                on_register_host_result(&shared, status, support_id, lifetime);
            }
        },
    )
}

/// `OnRegisterHostResult`.
fn on_register_host_result<S, L, B>(
    shared: &Rc<Shared<S, L, B>>,
    status: &HttpStatus,
    support_id: &str,
    lifetime: TimeDelta,
) where
    S: RegisterSignalStrategy,
    L: KeyLibrary + 'static,
    B: RegisterHostBackend + 'static,
{
    {
        let mut inner = shared.inner.borrow_mut();
        if inner.registering {
            // The backend is still in its `register_host` call, so the result
            // is handled when that call returns.
            inner.pending_result = Some((status.clone(), support_id.to_string(), lifetime));
            return;
        }
    }
    finish_register_host_result(shared, status, support_id, lifetime);
}

/// The part of `OnRegisterHostResult` after the check for a running call.
fn finish_register_host_result<S, L, B>(
    shared: &Rc<Shared<S, L, B>>,
    status: &HttpStatus,
    support_id: &str,
    lifetime: TimeDelta,
) where
    S: RegisterSignalStrategy,
    L: KeyLibrary + 'static,
    B: RegisterHostBackend + 'static,
{
    if !status.ok() {
        shared.inner.borrow_mut().state = RegistrationState::NotStarted;
        // The C++ logs the error message and the code here.
        run_callback(shared, "", TimeDelta::ZERO, map_error(status.error_code()));
        return;
    }
    shared.inner.borrow_mut().state = RegistrationState::Registered;
    run_callback(shared, support_id, lifetime, ErrorCode::Ok);
}

/// `RunCallback`: runs the callback of the request once. It first cancels the
/// pending requests of the backend, and removes the request from the signal
/// strategy.
fn run_callback<S, L, B>(
    shared: &Rc<Shared<S, L, B>>,
    support_id: &str,
    lifetime: TimeDelta,
    error_code: ErrorCode,
) where
    S: RegisterSignalStrategy,
    L: KeyLibrary + 'static,
    B: RegisterHostBackend + 'static,
{
    let (callback, signal_strategy) = {
        let mut inner = shared.inner.borrow_mut();
        // The callback has already been run, so there is nothing to do.
        let Some(callback) = inner.callback.take() else {
            return;
        };
        (callback, inner.signal_strategy.take())
    };

    // Cleanup state before calling the callback.
    shared.backend.borrow_mut().cancel_pending_requests();
    if let Some(signal_strategy) = signal_strategy {
        signal_strategy
            .borrow_mut()
            .remove_listener(&listener_weak(&shared.listener));
    }
    callback(support_id, lifetime, error_code);
}

#[cfg(test)]
mod tests;
