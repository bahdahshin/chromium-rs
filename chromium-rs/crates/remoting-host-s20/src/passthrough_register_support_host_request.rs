// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/passthrough_register_support_host_request.{h,cc}`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::time::TimeDelta;
use crypto_s2::keypair::KeyLibrary;
use remoting_base_s1::errors::ErrorCode;
use remoting_base_s1::rsa_key_pair::RsaKeyPair;
use remoting_host_s12::signal_strategy::{Listener as SignalListener, SignalStrategy, State};
use sandbox_linux_s1::chromeos_enterprise_params::ChromeOsEnterpriseParams;

use crate::register_support_host_request::{RegisterCallback, RegisterSupportHostRequest};

/// A signal strategy whose listener is a trait object of its messages, as
/// `PassthroughRegisterSupportHostRequest` needs to add itself as a listener.
pub trait PassthroughSignalStrategy:
    'static
    + SignalStrategy<
        Listener = dyn SignalListener<
            JingleMessage = <Self as SignalStrategy>::JingleMessage,
            JingleMessageReply = <Self as SignalStrategy>::JingleMessageReply,
        >,
    >
{
}

impl<S> PassthroughSignalStrategy for S where
    S: 'static
        + SignalStrategy<
            Listener = dyn SignalListener<
                JingleMessage = <S as SignalStrategy>::JingleMessage,
                JingleMessageReply = <S as SignalStrategy>::JingleMessageReply,
            >,
        >
{
}

/// The state that the listener and the request share.
struct RequestState<S: PassthroughSignalStrategy> {
    support_id: String,
    callback: Option<RegisterCallback>,
    signal_strategy: Option<Rc<RefCell<S>>>,
}

/// `PassthroughRegisterSupportHostRequest::RunCallback`: removes the request
/// from the listeners of the strategy, then runs the callback. Runs it at most
/// once.
fn run_callback<S: PassthroughSignalStrategy>(
    state: &RefCell<RequestState<S>>,
    listener: &Rc<RefCell<PassthroughListener<S>>>,
    support_id: &str,
    lifetime: TimeDelta,
    error_code: ErrorCode,
) {
    // The borrow ends before the strategy and the callback are called, since
    // both may call back into this request.
    let (callback, strategy) = {
        let mut state = state.borrow_mut();
        let Some(callback) = state.callback.take() else {
            // Callback has already been run, so just return.
            return;
        };
        (callback, state.signal_strategy.take())
    };
    if let Some(strategy) = strategy {
        let weak = listener_weak::<S>(listener);
        strategy.borrow_mut().remove_listener(&weak);
    }
    callback(support_id, lifetime, error_code);
}

/// The weak pointer to `listener` that a strategy keeps.
fn listener_weak<S: PassthroughSignalStrategy>(
    listener: &Rc<RefCell<PassthroughListener<S>>>,
) -> Weak<RefCell<S::Listener>> {
    Rc::downgrade(listener) as Weak<RefCell<S::Listener>>
}

/// The `SignalStrategy::Listener` part of `PassthroughRegisterSupportHostRequest`.
/// It holds only a weak pointer to the state, so the strategy does not keep the
/// request alive.
struct PassthroughListener<S: PassthroughSignalStrategy> {
    state: Weak<RefCell<RequestState<S>>>,
    /// The listener as the request holds it, for `run_callback`.
    self_listener: Weak<RefCell<PassthroughListener<S>>>,
}

impl<S: PassthroughSignalStrategy> SignalListener for PassthroughListener<S> {
    type JingleMessage = S::JingleMessage;
    type JingleMessageReply = S::JingleMessageReply;

    /// `OnSignalingStateChanged`.
    fn on_signaling_state_changed(&mut self, state: State) {
        let (Some(request_state), Some(listener)) =
            (self.state.upgrade(), self.self_listener.upgrade())
        else {
            return;
        };
        match state {
            State::Connected => {
                let support_id = request_state.borrow().support_id.clone();
                run_callback(
                    &request_state,
                    &listener,
                    &support_id,
                    TimeDelta::ZERO,
                    ErrorCode::Ok,
                );
            }
            State::Disconnected => {
                run_callback(
                    &request_state,
                    &listener,
                    "",
                    TimeDelta::ZERO,
                    ErrorCode::SignalingError,
                );
            }
            // No work is needed until signaling connects or errors out.
            State::Connecting => {}
        }
    }
}

/// `PassthroughRegisterSupportHostRequest`: takes the support ID that was given
/// to the host, and reports success when signaling connects. It uses no key
/// pair and no authorized helper.
pub struct PassthroughRegisterSupportHostRequest<S: PassthroughSignalStrategy> {
    state: Rc<RefCell<RequestState<S>>>,
    listener: Rc<RefCell<PassthroughListener<S>>>,
}

impl<S: PassthroughSignalStrategy> PassthroughRegisterSupportHostRequest<S> {
    /// `PassthroughRegisterSupportHostRequest(const std::string& support_id)`.
    pub fn new(support_id: &str) -> Self {
        let state = Rc::new(RefCell::new(RequestState {
            support_id: support_id.to_string(),
            callback: None,
            signal_strategy: None,
        }));
        let listener = Rc::new_cyclic(|self_listener| {
            RefCell::new(PassthroughListener {
                state: Rc::downgrade(&state),
                self_listener: self_listener.clone(),
            })
        });
        Self { state, listener }
    }
}

impl<S: PassthroughSignalStrategy, L: KeyLibrary> RegisterSupportHostRequest<S, L>
    for PassthroughRegisterSupportHostRequest<S>
{
    /// `StartRequest`. The key pair, the authorized helper and the enterprise
    /// parameters are not used.
    fn start_request(
        &mut self,
        signal_strategy: Rc<RefCell<S>>,
        _key_pair: Rc<RsaKeyPair<L>>,
        _authorized_helper: &str,
        _params: Option<ChromeOsEnterpriseParams>,
        callback: RegisterCallback,
    ) {
        let weak = listener_weak::<S>(&self.listener);
        {
            let mut state = self.state.borrow_mut();
            state.signal_strategy = Some(Rc::clone(&signal_strategy));
            state.callback = Some(callback);
        }
        signal_strategy.borrow_mut().add_listener(weak);
    }
}

impl<S: PassthroughSignalStrategy> Drop for PassthroughRegisterSupportHostRequest<S> {
    /// `~PassthroughRegisterSupportHostRequest`: removes the listener, if the
    /// request is still waiting.
    fn drop(&mut self) {
        let strategy = self.state.borrow_mut().signal_strategy.take();
        if let Some(strategy) = strategy {
            let weak = listener_weak::<S>(&self.listener);
            strategy.borrow_mut().remove_listener(&weak);
        }
    }
}
