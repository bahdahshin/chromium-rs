// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/heartbeat_sender.{h,cc}`.
//!
//! Timers are posted to the `TaskQueue` that the sender is given, and cancelled
//! to stop them. Every callback holds a `Weak` pointer to the sender's state,
//! and no `RefCell` borrow of that state is held while a delegate, an observer,
//! the service client, the OAuth token getter or the signal strategy is called.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use net_base_s3::backoff_entry::{BackoffEntry, Policy};
use remoting_base_s1::http_status::{Code, HttpStatus};
use remoting_base_s1::oauth_token_getter::OAuthTokenGetter;
use remoting_host_s12::signal_strategy::{Listener as SignalListener, SignalStrategy, State};
use remoting_host_s2::heartbeat_service_client::{
    HeartbeatResponseCallback, HeartbeatServiceClient,
};

/// Minimum time between two heartbeats (`kMinimumHeartbeatInterval`).
const MINIMUM_HEARTBEAT_INTERVAL: TimeDelta = TimeDelta::from_minutes(3);
/// Delay before a heartbeat that failed with `NOT_FOUND`
/// (`kResendDelayOnHostNotFound`).
const RESEND_DELAY_ON_HOST_NOT_FOUND: TimeDelta = TimeDelta::from_secs(10);
/// Delay before a heartbeat that failed with `UNAUTHENTICATED`
/// (`kResendDelayOnUnauthenticated`).
const RESEND_DELAY_ON_UNAUTHENTICATED: TimeDelta = TimeDelta::from_secs(10);
/// `kMaxResendOnHostNotFoundCount`: 2 minutes (12 x 10 seconds).
const MAX_RESEND_ON_HOST_NOT_FOUND_COUNT: i32 = 12;
/// `kMaxResendOnUnauthenticatedCount`: 1 minute (6 x 10 seconds).
const MAX_RESEND_ON_UNAUTHENTICATED_COUNT: i32 = 6;

/// `kBackoffPolicy`.
static BACKOFF_POLICY: Policy = Policy {
    // Number of initial errors (in sequence) to ignore before applying
    // exponential back-off rules.
    num_errors_to_ignore: 0,
    // Initial delay for exponential back-off in ms. (10s)
    initial_delay_ms: 10000,
    // Factor by which the waiting time will be multiplied.
    multiply_factor: 2.0,
    // Fuzzing percentage. ex: 10% will spread requests randomly
    // between 90%-100% of the calculated time.
    jitter_factor: 0.5,
    // Maximum amount of time we are willing to delay our request in ms. (10m)
    maximum_backoff_ms: 600000,
    // Time to keep an entry from being discarded even when it
    // has no significant state, -1 to never discard.
    entry_lifetime_ms: -1,
    // Starts with initial delay.
    always_use_initial_delay: false,
};

/// `HeartbeatSender::Delegate`.
pub trait Delegate {
    /// Invoked after the first successful heartbeat.
    fn on_first_heartbeat_successful(&mut self);
    /// Invoked when the host owner changes.
    fn on_update_host_owner(&mut self, host_owner: &str);
    /// Invoked when `require_session_authorization` is set in HeartbeatResponse.
    fn on_update_require_session_authorization(&mut self, require: bool);
    /// Invoked when the host is not found in the directory.
    fn on_host_not_found(&mut self);
    /// Invoked when the heartbeat sender permanently fails to authenticate the
    /// requests.
    fn on_auth_failed(&mut self);
}

/// `HeartbeatSender::Observer`: tracks heartbeat events for diagnosis.
pub trait Observer {
    /// Invoked when the heartbeat sender has sent a heartbeat.
    fn on_heartbeat_sent(&mut self);
}

/// A signal strategy whose listener is a trait object of its messages, as the
/// sender needs to add itself as a listener.
pub trait HeartbeatSignalStrategy:
    'static
    + SignalStrategy<
        Listener = dyn SignalListener<
            JingleMessage = <Self as SignalStrategy>::JingleMessage,
            JingleMessageReply = <Self as SignalStrategy>::JingleMessageReply,
        >,
    >
{
}

impl<S> HeartbeatSignalStrategy for S where
    S: 'static
        + SignalStrategy<
            Listener = dyn SignalListener<
                JingleMessage = <S as SignalStrategy>::JingleMessage,
                JingleMessageReply = <S as SignalStrategy>::JingleMessageReply,
            >,
        >
{
}

/// The state of a `HeartbeatSender`, shared with its timers and its listener.
struct Inner<S: HeartbeatSignalStrategy> {
    delegate: Weak<RefCell<dyn Delegate>>,
    signal_strategy: Rc<RefCell<S>>,
    oauth_token_getter: Weak<RefCell<dyn OAuthTokenGetter>>,
    service_client: Rc<RefCell<Box<dyn HeartbeatServiceClient>>>,
    observer: Weak<RefCell<dyn Observer>>,
    task_queue: TaskQueue,

    /// `heartbeat_timer_`: the pending heartbeat, if any.
    heartbeat_timer: Option<TaskId>,
    backoff: BackoffEntry<'static>,
    initial_heartbeat_sent: bool,

    /// Fields to send and indicate completion of sending host-offline-reason.
    host_offline_reason: String,
    host_offline_reason_ack_callback: Option<Box<dyn FnOnce(bool)>>,
    host_offline_reason_timeout_timer: Option<TaskId>,
}

/// The `SignalStrategy::Listener` of a `HeartbeatSender`. It holds only a weak
/// pointer to the state, so the signal strategy does not keep the sender alive.
struct SenderListener<S: HeartbeatSignalStrategy> {
    sender: Weak<RefCell<Inner<S>>>,
}

impl<S: HeartbeatSignalStrategy> SignalListener for SenderListener<S> {
    type JingleMessage = S::JingleMessage;
    type JingleMessageReply = S::JingleMessageReply;

    /// `OnSignalingStateChanged`.
    fn on_signaling_state_changed(&mut self, state: State) {
        if let Some(this) = self.sender.upgrade() {
            on_signaling_state_changed(&this, state);
        }
    }
}

/// `HeartbeatSender`: sends heartbeats to the directory while the signaling
/// connection is up, and schedules the next one from the response.
pub struct HeartbeatSender<S: HeartbeatSignalStrategy> {
    inner: Rc<RefCell<Inner<S>>>,
    listener: Rc<RefCell<SenderListener<S>>>,
}

impl<S: HeartbeatSignalStrategy> HeartbeatSender<S> {
    /// `HeartbeatSender(...)`: adds the sender as a listener of the signal
    /// strategy, and sends a heartbeat if the strategy is connected. The
    /// delegate, the token getter and the observer must outlive the sender. The
    /// timers run on `task_queue`.
    ///
    /// The C++ constructor also takes a `SharedURLLoaderFactory` and a
    /// `set_fqdn` flag. The factory is not used, and `set_fqdn` is stored but
    /// never read, so the port takes neither. The C++ keeps `host_id` but never
    /// reads it, so the port takes it without keeping it.
    pub fn new(
        delegate: Weak<RefCell<dyn Delegate>>,
        _host_id: &str,
        signal_strategy: Rc<RefCell<S>>,
        oauth_token_getter: Weak<RefCell<dyn OAuthTokenGetter>>,
        service_client: Box<dyn HeartbeatServiceClient>,
        observer: Weak<RefCell<dyn Observer>>,
        task_queue: TaskQueue,
    ) -> Self {
        let backoff_clock: Rc<dyn chromium_base::time::Clock> = Rc::new(task_queue.clone());
        let inner = Rc::new(RefCell::new(Inner {
            delegate,
            signal_strategy: Rc::clone(&signal_strategy),
            oauth_token_getter,
            service_client: Rc::new(RefCell::new(service_client)),
            observer,
            task_queue,
            heartbeat_timer: None,
            backoff: BackoffEntry::with_shared_clock(&BACKOFF_POLICY, backoff_clock),
            initial_heartbeat_sent: false,
            host_offline_reason: String::new(),
            host_offline_reason_ack_callback: None,
            host_offline_reason_timeout_timer: None,
        }));
        let listener = Rc::new(RefCell::new(SenderListener {
            sender: Rc::downgrade(&inner),
        }));
        let weak: Weak<RefCell<S::Listener>> = Rc::downgrade(&listener) as _;
        signal_strategy.borrow_mut().add_listener(weak);
        let state = signal_strategy.borrow().get_state();
        on_signaling_state_changed(&inner, state);
        Self { inner, listener }
    }

    /// `SetHostOfflineReason`: sets the host offline reason for the future
    /// heartbeats, and sends a heartbeat right away if the signaling connection
    /// is up. `ack_callback` runs when the server acknowledges the reason, or
    /// with `false` when `timeout` has passed.
    pub fn set_host_offline_reason(
        &mut self,
        host_offline_reason: &str,
        timeout: TimeDelta,
        ack_callback: Box<dyn FnOnce(bool)>,
    ) {
        let this = &self.inner;
        debug_assert!(this.borrow().host_offline_reason_ack_callback.is_none());
        let queue = {
            let mut inner = this.borrow_mut();
            inner.host_offline_reason = host_offline_reason.to_string();
            inner.host_offline_reason_ack_callback = Some(ack_callback);
            inner.task_queue.clone()
        };
        let weak = Rc::downgrade(this);
        let id = queue.post_delayed(timeout, move || {
            if let Some(this) = weak.upgrade() {
                on_host_offline_reason_timeout(&this);
            }
        });
        let old = this
            .borrow_mut()
            .host_offline_reason_timeout_timer
            .replace(id);
        if let Some(old) = old {
            queue.cancel(old);
        }
        let strategy = Rc::clone(&this.borrow().signal_strategy);
        let state = strategy.borrow().get_state();
        if state == State::Connected {
            send_full_heartbeat(this);
        }
    }

    /// The pending heartbeat timer, for tests.
    #[cfg(test)]
    fn heartbeat_timer_running(&self) -> bool {
        let inner = self.inner.borrow();
        inner
            .heartbeat_timer
            .is_some_and(|id| inner.task_queue.is_pending(id))
    }
}

impl<S: HeartbeatSignalStrategy> Drop for HeartbeatSender<S> {
    /// `~HeartbeatSender`: removes the sender from the listeners of the signal
    /// strategy.
    fn drop(&mut self) {
        let strategy = Rc::clone(&self.inner.borrow().signal_strategy);
        let weak: Weak<RefCell<S::Listener>> = Rc::downgrade(&self.listener) as _;
        strategy.borrow_mut().remove_listener(&weak);
    }
}

/// `OnSignalingStateChanged`.
fn on_signaling_state_changed<S: HeartbeatSignalStrategy>(
    this: &Rc<RefCell<Inner<S>>>,
    state: State,
) {
    match state {
        State::Connected => send_full_heartbeat(this),
        State::Disconnected => {
            let client = Rc::clone(&this.borrow().service_client);
            client.borrow_mut().cancel_pending_requests();
            stop_heartbeat_timer(this);
        }
        // Do nothing.
        State::Connecting => {}
    }
}

/// `OnHostOfflineReasonTimeout`: the server did not acknowledge the reason in
/// time.
fn on_host_offline_reason_timeout<S: HeartbeatSignalStrategy>(this: &Rc<RefCell<Inner<S>>>) {
    let ack = {
        let mut inner = this.borrow_mut();
        inner.host_offline_reason_timeout_timer = None;
        inner.host_offline_reason_ack_callback.take()
    };
    if let Some(ack) = ack {
        ack(false);
    }
}

/// `OnHostOfflineReasonAck`: the server acknowledged the reason.
fn on_host_offline_reason_ack<S: HeartbeatSignalStrategy>(this: &Rc<RefCell<Inner<S>>>) {
    let (ack, queue, timer) = {
        let mut inner = this.borrow_mut();
        let Some(ack) = inner.host_offline_reason_ack_callback.take() else {
            debug_assert!(inner.host_offline_reason_timeout_timer.is_none());
            return;
        };
        (
            ack,
            inner.task_queue.clone(),
            inner.host_offline_reason_timeout_timer.take(),
        )
    };
    debug_assert!(timer.is_some_and(|id| queue.is_pending(id)));
    if let Some(timer) = timer {
        queue.cancel(timer);
    }
    ack(true);
}

/// `ClearHeartbeatTimer`: drops the previous heartbeat request and timer, so
/// that they do not interfere with the current one.
fn clear_heartbeat_timer<S: HeartbeatSignalStrategy>(this: &Rc<RefCell<Inner<S>>>) {
    let client = Rc::clone(&this.borrow().service_client);
    client.borrow_mut().cancel_pending_requests();
    stop_heartbeat_timer(this);
}

/// `heartbeat_timer_.Stop()`.
fn stop_heartbeat_timer<S: HeartbeatSignalStrategy>(this: &Rc<RefCell<Inner<S>>>) {
    let (queue, timer) = {
        let mut inner = this.borrow_mut();
        (inner.task_queue.clone(), inner.heartbeat_timer.take())
    };
    if let Some(timer) = timer {
        queue.cancel(timer);
    }
}

/// `heartbeat_timer_.Start(FROM_HERE, delay, SendLiteHeartbeat(use_lite))`.
/// Starting a running timer replaces it.
fn start_heartbeat_timer<S: HeartbeatSignalStrategy>(
    this: &Rc<RefCell<Inner<S>>>,
    delay: TimeDelta,
    use_lite_heartbeat: bool,
) {
    let (queue, old) = {
        let mut inner = this.borrow_mut();
        (inner.task_queue.clone(), inner.heartbeat_timer.take())
    };
    if let Some(old) = old {
        queue.cancel(old);
    }
    let weak = Rc::downgrade(this);
    let id = queue.post_delayed(delay, move || {
        if let Some(this) = weak.upgrade() {
            send_lite_heartbeat(&this, use_lite_heartbeat);
        }
    });
    this.borrow_mut().heartbeat_timer = Some(id);
}

/// The host offline reason and the signaling ID, as the full heartbeat sends
/// them. An empty value is not sent.
fn heartbeat_fields<S: HeartbeatSignalStrategy>(
    this: &Rc<RefCell<Inner<S>>>,
) -> (Option<String>, Option<String>) {
    let offline_reason = {
        let inner = this.borrow();
        (!inner.host_offline_reason.is_empty()).then(|| inner.host_offline_reason.clone())
    };
    let strategy = Rc::clone(&this.borrow().signal_strategy);
    let signaling_id = strategy.borrow().get_local_address().id().to_string();
    let signaling_id = (!signaling_id.is_empty()).then_some(signaling_id);
    (signaling_id, offline_reason)
}

/// Calls `SendFullHeartbeat` on the service client, then notifies the observer.
/// The client is called without a borrow of the state, since it may answer
/// right away.
fn send_legacy_heartbeat<S: HeartbeatSignalStrategy>(this: &Rc<RefCell<Inner<S>>>) {
    let (signaling_id, offline_reason) = heartbeat_fields(this);
    let (is_initial, client, observer) = {
        let inner = this.borrow();
        (
            !inner.initial_heartbeat_sent,
            Rc::clone(&inner.service_client),
            inner.observer.clone(),
        )
    };
    let weak = Rc::downgrade(this);
    let callback: HeartbeatResponseCallback = Box::new(
        move |status, wait_interval, primary_user_email, require_session_auth, use_lite| {
            if let Some(this) = weak.upgrade() {
                on_legacy_heartbeat_response(
                    &this,
                    status,
                    wait_interval,
                    &primary_user_email,
                    require_session_auth,
                    use_lite,
                );
            }
        },
    );
    client
        .borrow_mut()
        .send_full_heartbeat(is_initial, signaling_id, offline_reason, callback);
    if let Some(observer) = observer.upgrade() {
        observer.borrow_mut().on_heartbeat_sent();
    }
}

/// `SendFullHeartbeat`.
fn send_full_heartbeat<S: HeartbeatSignalStrategy>(this: &Rc<RefCell<Inner<S>>>) {
    let strategy = Rc::clone(&this.borrow().signal_strategy);
    if strategy.borrow().get_state() != State::Connected {
        // Not sending heartbeat because the signal strategy is not connected.
        return;
    }
    clear_heartbeat_timer(this);
    send_legacy_heartbeat(this);
}

/// `SendLiteHeartbeat(bool use_lite_heartbeat)`.
fn send_lite_heartbeat<S: HeartbeatSignalStrategy>(
    this: &Rc<RefCell<Inner<S>>>,
    use_lite_heartbeat: bool,
) {
    let strategy = Rc::clone(&this.borrow().signal_strategy);
    if strategy.borrow().get_state() != State::Connected {
        // Not sending heartbeat because the signal strategy is not connected.
        return;
    }
    clear_heartbeat_timer(this);
    if use_lite_heartbeat {
        let (client, observer) = {
            let inner = this.borrow();
            (Rc::clone(&inner.service_client), inner.observer.clone())
        };
        let weak = Rc::downgrade(this);
        let callback: HeartbeatResponseCallback = Box::new(
            move |status, wait_interval, primary_user_email, require_session_auth, use_lite| {
                if let Some(this) = weak.upgrade() {
                    on_send_heartbeat_response(
                        &this,
                        status,
                        wait_interval,
                        &primary_user_email,
                        require_session_auth,
                        use_lite,
                    );
                }
            },
        );
        client.borrow_mut().send_lite_heartbeat(callback);
        if let Some(observer) = observer.upgrade() {
            observer.borrow_mut().on_heartbeat_sent();
        }
    } else {
        send_legacy_heartbeat(this);
    }
}

/// `CheckHttpStatus`: returns true if the next heartbeat should be scheduled.
fn check_http_status<S: HeartbeatSignalStrategy>(
    this: &Rc<RefCell<Inner<S>>>,
    status: &HttpStatus,
) -> bool {
    if status.ok() {
        let (first, delegate) = {
            let mut inner = this.borrow_mut();
            inner.backoff.reset();
            (!inner.initial_heartbeat_sent, inner.delegate.clone())
        };
        // Notify listener of the first successful heartbeat.
        if first {
            if let Some(delegate) = delegate.upgrade() {
                delegate.borrow_mut().on_first_heartbeat_successful();
            }
            this.borrow_mut().initial_heartbeat_sent = true;
        }
        // Notify caller of SetHostOfflineReason that we got an ack and don't
        // schedule another heartbeat.
        let has_reason = !this.borrow().host_offline_reason.is_empty();
        if has_reason {
            on_host_offline_reason_ack(this);
            return false;
        }
    } else {
        this.borrow_mut().backoff.inform_of_request(false);
    }

    // If the host was registered immediately before it sends a heartbeat,
    // then server-side latency may prevent the server recognizing the host ID
    // in the heartbeat. So even if all of the first few heartbeats get a "host
    // ID not found" error, that's not a good enough reason to exit.
    let (initial_sent, failure_count, delegate, token_getter) = {
        let inner = this.borrow();
        (
            inner.initial_heartbeat_sent,
            inner.backoff.failure_count(),
            inner.delegate.clone(),
            inner.oauth_token_getter.clone(),
        )
    };
    if status.error_code() == Code::NOT_FOUND
        && (initial_sent || failure_count > MAX_RESEND_ON_HOST_NOT_FOUND_COUNT)
    {
        if let Some(delegate) = delegate.upgrade() {
            delegate.borrow_mut().on_host_not_found();
        }
        return false;
    }

    if status.error_code() == Code::UNAUTHENTICATED {
        if let Some(token_getter) = token_getter.upgrade() {
            token_getter.borrow_mut().invalidate_cache();
        }
        if failure_count > MAX_RESEND_ON_UNAUTHENTICATED_COUNT {
            if let Some(delegate) = delegate.upgrade() {
                delegate.borrow_mut().on_auth_failed();
            }
            return false;
        }
    }

    true
}

/// `CalculateDelay`: the time before the next heartbeat.
fn calculate_delay<S: HeartbeatSignalStrategy>(
    this: &Rc<RefCell<Inner<S>>>,
    status: &HttpStatus,
    opt_min_delay: Option<TimeDelta>,
) -> TimeDelta {
    match status.error_code() {
        // A suspicious interval is used as it is. Only the log differs.
        Code::OK => opt_min_delay.unwrap_or(MINIMUM_HEARTBEAT_INTERVAL),
        Code::NOT_FOUND => RESEND_DELAY_ON_HOST_NOT_FOUND,
        Code::UNAUTHENTICATED => RESEND_DELAY_ON_UNAUTHENTICATED,
        // Heartbeat failed due to unexpected error.
        _ => this.borrow().backoff.get_time_until_release(),
    }
}

/// `OnLegacyHeartbeatResponse`.
fn on_legacy_heartbeat_response<S: HeartbeatSignalStrategy>(
    this: &Rc<RefCell<Inner<S>>>,
    status: &HttpStatus,
    wait_interval: Option<TimeDelta>,
    primary_user_email: &str,
    require_session_authorization: Option<bool>,
    use_lite_heartbeat: Option<bool>,
) {
    if !check_http_status(this, status) {
        return;
    }
    let mut use_lite = false;
    if status.error_code() == Code::OK {
        if let Some(lite) = use_lite_heartbeat {
            use_lite = lite;
        }
        let delegate = this.borrow().delegate.clone();
        if let Some(delegate) = delegate.upgrade() {
            if !primary_user_email.is_empty() {
                delegate
                    .borrow_mut()
                    .on_update_host_owner(primary_user_email);
            }
            if let Some(require) = require_session_authorization {
                delegate
                    .borrow_mut()
                    .on_update_require_session_authorization(require);
            }
        }
    }
    let delay = calculate_delay(this, status, wait_interval);
    start_heartbeat_timer(this, delay, use_lite);
}

/// `OnSendHeartbeatResponse`.
fn on_send_heartbeat_response<S: HeartbeatSignalStrategy>(
    this: &Rc<RefCell<Inner<S>>>,
    status: &HttpStatus,
    wait_interval: Option<TimeDelta>,
    _primary_user_email: &str,
    _require_session_authorization: Option<bool>,
    _use_lite_heartbeat: Option<bool>,
) {
    if check_http_status(this, status) {
        let delay = calculate_delay(this, status, wait_interval);
        start_heartbeat_timer(this, delay, true);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;
    use std::rc::{Rc, Weak};

    use chromium_base::task::TaskQueue;
    use chromium_base::time::TimeDelta;
    use remoting_base_s1::http_status::{Code, HttpStatus};
    use remoting_base_s1::oauth_token_getter::{OAuthTokenGetter, TokenCallback};
    use remoting_host_s12::signal_strategy::{
        Error, Listener as SignalListener, SignalStrategy, State,
    };
    use remoting_host_s2::heartbeat_service_client::{
        HeartbeatResponseCallback, HeartbeatServiceClient,
    };
    use remoting_signaling_4::signaling_address::SignalingAddress;

    use super::{Delegate, HeartbeatSender, Observer};

    const HOST_ID: &str = "fake_host_id";
    const FTL_ID: &str = "fake_user@domain.com/chromoting_ftl_abc123";
    const GOOD_INTERVAL: TimeDelta = TimeDelta::from_secs(300);
    const OFFLINE_REASON_TIMEOUT: TimeDelta = TimeDelta::from_secs(123);

    /// The trait object of the signal strategy listeners.
    type Listener = dyn SignalListener<JingleMessage = (), JingleMessageReply = ()>;

    /// A signal strategy that changes its state only through `set_state`, which
    /// tells the listeners.
    struct FakeSignalStrategy {
        state: State,
        address: SignalingAddress,
        listeners: Vec<Weak<RefCell<Listener>>>,
    }

    /// Changes the state of `strategy`, then tells the listeners. No borrow of
    /// the strategy is held while they run.
    fn set_state(strategy: &Rc<RefCell<FakeSignalStrategy>>, state: State) {
        let listeners: Vec<_> = {
            let mut strategy = strategy.borrow_mut();
            if strategy.state == state {
                return;
            }
            strategy.state = state;
            strategy
                .listeners
                .iter()
                .filter_map(Weak::upgrade)
                .collect()
        };
        for listener in listeners {
            listener.borrow_mut().on_signaling_state_changed(state);
        }
    }

    impl SignalStrategy for FakeSignalStrategy {
        type JingleMessage = ();
        type JingleMessageReply = ();
        type Listener = Listener;

        /// Changes the state without telling the listeners: the tests use
        /// `set_state` for that.
        fn connect(&mut self) {
            self.state = State::Connecting;
        }

        fn disconnect(&mut self) {
            self.state = State::Disconnected;
        }

        fn get_state(&self) -> State {
            self.state
        }

        fn get_error(&self) -> Error {
            Error::Ok
        }

        fn get_local_address(&self) -> &SignalingAddress {
            &self.address
        }

        fn add_listener(&mut self, listener: Weak<RefCell<Self::Listener>>) {
            self.listeners.push(listener);
        }

        fn remove_listener(&mut self, listener: &Weak<RefCell<Self::Listener>>) {
            self.listeners.retain(|l| !Weak::ptr_eq(l, listener));
        }

        /// Messages are not used by the sender, so none is sent.
        fn send_message(&mut self, _message: ()) -> bool {
            false
        }

        fn send_reply(&mut self, _message: ()) -> bool {
            false
        }

        fn get_next_id(&mut self) -> String {
            String::new()
        }
    }

    /// One response of the fake service: the status and the arguments of the
    /// response callback.
    #[derive(Clone)]
    struct Reply {
        status: HttpStatus,
        wait_interval: Option<TimeDelta>,
        owner: String,
        require_session_auth: Option<bool>,
        use_lite: Option<bool>,
    }

    impl Reply {
        fn ok(owner: &str, require: Option<bool>, use_lite: Option<bool>) -> Self {
            Self {
                status: HttpStatus::ok_instance().clone(),
                wait_interval: Some(GOOD_INTERVAL),
                owner: owner.to_string(),
                require_session_auth: require,
                use_lite,
            }
        }

        fn error(code: Code, message: &str) -> Self {
            Self {
                status: HttpStatus::new(code, message.to_string()),
                wait_interval: None,
                owner: String::new(),
                require_session_auth: None,
                use_lite: None,
            }
        }
    }

    /// A call of `send_full_heartbeat`.
    #[derive(Debug, PartialEq)]
    struct FullCall {
        is_initial: bool,
        offline_reason: Option<String>,
    }

    /// The state of the fake service client. It answers with `replies` in turn,
    /// then with `default_reply`, and it answers right away, as the C++ mocks do.
    struct ClientState {
        replies: VecDeque<Reply>,
        default_reply: Reply,
        full_calls: Vec<FullCall>,
        lite_calls: usize,
        cancel_calls: usize,
    }

    /// The fake service client, shared with the test.
    struct FakeClient(Rc<RefCell<ClientState>>);

    impl FakeClient {
        /// Runs the response callback with the next reply. The state is not
        /// borrowed while the callback runs, since it calls back into the sender.
        fn respond(&self, callback: HeartbeatResponseCallback) {
            let reply = {
                let mut state = self.0.borrow_mut();
                state
                    .replies
                    .pop_front()
                    .unwrap_or_else(|| state.default_reply.clone())
            };
            callback(
                &reply.status,
                reply.wait_interval,
                reply.owner,
                reply.require_session_auth,
                reply.use_lite,
            );
        }
    }

    impl HeartbeatServiceClient for FakeClient {
        fn send_full_heartbeat(
            &mut self,
            is_initial_heartbeat: bool,
            _signaling_id: Option<String>,
            offline_reason: Option<String>,
            callback: HeartbeatResponseCallback,
        ) {
            self.0.borrow_mut().full_calls.push(FullCall {
                is_initial: is_initial_heartbeat,
                offline_reason,
            });
            self.respond(callback);
        }

        fn send_lite_heartbeat(&mut self, callback: HeartbeatResponseCallback) {
            self.0.borrow_mut().lite_calls += 1;
            self.respond(callback);
        }

        fn cancel_pending_requests(&mut self) {
            self.0.borrow_mut().cancel_calls += 1;
        }
    }

    /// The delegate, which counts the calls that the tests check.
    #[derive(Default)]
    struct RecordingDelegate {
        first_successful: u32,
        host_owners: Vec<String>,
        require_session_auth: Vec<bool>,
        host_not_found: u32,
        auth_failed: u32,
    }

    impl Delegate for RecordingDelegate {
        fn on_first_heartbeat_successful(&mut self) {
            self.first_successful += 1;
        }

        fn on_update_host_owner(&mut self, host_owner: &str) {
            self.host_owners.push(host_owner.to_string());
        }

        fn on_update_require_session_authorization(&mut self, require: bool) {
            self.require_session_auth.push(require);
        }

        fn on_host_not_found(&mut self) {
            self.host_not_found += 1;
        }

        fn on_auth_failed(&mut self) {
            self.auth_failed += 1;
        }
    }

    #[derive(Default)]
    struct CountingObserver {
        heartbeats_sent: u32,
    }

    impl Observer for CountingObserver {
        fn on_heartbeat_sent(&mut self) {
            self.heartbeats_sent += 1;
        }
    }

    /// The OAuth token getter, which counts the cache invalidations.
    #[derive(Default)]
    struct FakeOAuthTokenGetter {
        invalidations: u32,
    }

    impl OAuthTokenGetter for FakeOAuthTokenGetter {
        fn call_with_token(&mut self, on_access_token: TokenCallback) {
            let _ = on_access_token;
        }

        fn invalidate_cache(&mut self) {
            self.invalidations += 1;
        }
    }

    /// The fixture: the sender and the fakes around it. Like the C++ fixture, it
    /// starts disconnected.
    struct Fixture {
        queue: TaskQueue,
        strategy: Rc<RefCell<FakeSignalStrategy>>,
        client: Rc<RefCell<ClientState>>,
        delegate: Rc<RefCell<RecordingDelegate>>,
        observer: Rc<RefCell<CountingObserver>>,
        oauth: Rc<RefCell<FakeOAuthTokenGetter>>,
        sender: HeartbeatSender<FakeSignalStrategy>,
    }

    impl Fixture {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let strategy = Rc::new(RefCell::new(FakeSignalStrategy {
                state: State::Disconnected,
                address: SignalingAddress::from_id(FTL_ID),
                listeners: Vec::new(),
            }));
            let client = Rc::new(RefCell::new(ClientState {
                replies: VecDeque::new(),
                default_reply: Reply::ok("", None, Some(false)),
                full_calls: Vec::new(),
                lite_calls: 0,
                cancel_calls: 0,
            }));
            let delegate = Rc::new(RefCell::new(RecordingDelegate::default()));
            let observer = Rc::new(RefCell::new(CountingObserver::default()));
            let oauth = Rc::new(RefCell::new(FakeOAuthTokenGetter::default()));
            let sender = HeartbeatSender::new(
                Rc::downgrade(&delegate) as Weak<RefCell<dyn Delegate>>,
                HOST_ID,
                Rc::clone(&strategy),
                Rc::downgrade(&oauth) as Weak<RefCell<dyn OAuthTokenGetter>>,
                Box::new(FakeClient(Rc::clone(&client))),
                Rc::downgrade(&observer) as Weak<RefCell<dyn Observer>>,
                queue.clone(),
            );
            Self {
                queue,
                strategy,
                client,
                delegate,
                observer,
                oauth,
                sender,
            }
        }

        fn connect(&self) {
            set_state(&self.strategy, State::Connected);
        }

        fn disconnect(&self) {
            set_state(&self.strategy, State::Disconnected);
        }

        fn replies(&self, replies: Vec<Reply>) {
            self.client.borrow_mut().replies = replies.into();
        }

        fn full_calls(&self) -> Vec<FullCall> {
            self.client
                .borrow()
                .full_calls
                .iter()
                .map(|c| FullCall {
                    is_initial: c.is_initial,
                    offline_reason: c.offline_reason.clone(),
                })
                .collect()
        }

        fn failure_count(&self) -> i32 {
            self.sender.inner.borrow().backoff.failure_count()
        }

        fn time_until_release(&self) -> TimeDelta {
            self.sender.inner.borrow().backoff.get_time_until_release()
        }

        fn fast_forward(&self, delta: TimeDelta) {
            self.queue.fast_forward_by(delta);
        }

        /// Runs the queue until no task is left, in steps of one second.
        fn fast_forward_until_no_tasks(&self) {
            for _ in 0..100_000 {
                if self.queue.pending_count() == 0 {
                    return;
                }
                self.queue.fast_forward_by(TimeDelta::from_secs(1));
            }
            panic!("tasks remain after 100000 seconds");
        }
    }

    /// `SendHeartbeat`: the first heartbeat is an initial one, and the owner
    /// and session authorization are not sent.
    #[test]
    fn send_heartbeat() {
        let f = Fixture::new();
        f.replies(vec![Reply::ok("", None, Some(false))]);
        f.connect();
        f.fast_forward(TimeDelta::from_secs_f64(5.5));

        assert_eq!(
            f.full_calls(),
            vec![FullCall {
                is_initial: true,
                offline_reason: None
            }]
        );
        assert_eq!(f.client.borrow().lite_calls, 0);
        assert_eq!(f.observer.borrow().heartbeats_sent, 1);
        assert_eq!(f.delegate.borrow().first_successful, 1);
        assert!(f.delegate.borrow().host_owners.is_empty());
        assert!(f.delegate.borrow().require_session_auth.is_empty());
    }

    /// `SendHeartbeat_WithOwnerEmail`: a non-empty owner is reported.
    #[test]
    fn send_heartbeat_with_owner_email() {
        let f = Fixture::new();
        f.replies(vec![Reply::ok("email", None, Some(false))]);
        f.connect();
        f.fast_forward(TimeDelta::from_secs_f64(5.5));

        assert_eq!(f.full_calls().len(), 1);
        assert_eq!(f.observer.borrow().heartbeats_sent, 1);
        assert_eq!(f.delegate.borrow().first_successful, 1);
        assert_eq!(f.delegate.borrow().host_owners, vec!["email".to_string()]);
        assert!(f.delegate.borrow().require_session_auth.is_empty());
    }

    /// `SendHeartbeat_RequireSessionAuth`: the requirement is reported.
    #[test]
    fn send_heartbeat_require_session_auth() {
        let f = Fixture::new();
        f.replies(vec![Reply::ok("", Some(true), Some(false))]);
        f.connect();
        f.fast_forward(TimeDelta::from_secs_f64(5.5));

        assert_eq!(f.full_calls().len(), 1);
        assert_eq!(f.observer.borrow().heartbeats_sent, 1);
        assert_eq!(f.delegate.borrow().first_successful, 1);
        assert!(f.delegate.borrow().host_owners.is_empty());
        assert_eq!(f.delegate.borrow().require_session_auth, vec![true]);
    }

    /// `SignalingReconnect_NewHeartbeats`: each reconnect sends a full heartbeat.
    #[test]
    fn signaling_reconnect_new_heartbeats() {
        let f = Fixture::new();
        f.replies(vec![Reply::ok("", None, Some(false))]);
        f.connect();
        f.disconnect();
        f.connect();
        f.disconnect();
        f.connect();

        assert_eq!(
            f.full_calls(),
            vec![
                FullCall {
                    is_initial: true,
                    offline_reason: None
                },
                FullCall {
                    is_initial: false,
                    offline_reason: None
                },
                FullCall {
                    is_initial: false,
                    offline_reason: None
                },
            ]
        );
        assert_eq!(f.client.borrow().lite_calls, 0);
        assert_eq!(f.observer.borrow().heartbeats_sent, 3);
        assert_eq!(f.delegate.borrow().first_successful, 1);
        assert!(f.delegate.borrow().host_owners.is_empty());
        assert!(f.delegate.borrow().require_session_auth.is_empty());
    }

    /// `SignalingReconnect_NewHeartbeats_Lite`: the reconnects send full
    /// heartbeats, since the host keeps reconnecting.
    #[test]
    fn signaling_reconnect_new_heartbeats_lite() {
        let f = Fixture::new();
        f.replies(vec![Reply::ok("", None, Some(true))]);
        f.connect();
        f.disconnect();
        f.connect();
        f.disconnect();
        f.connect();

        assert_eq!(f.full_calls().len(), 3);
        assert_eq!(f.client.borrow().lite_calls, 0);
        assert_eq!(f.observer.borrow().heartbeats_sent, 3);
        assert_eq!(f.delegate.borrow().first_successful, 1);
        assert!(f.delegate.borrow().host_owners.is_empty());
        assert!(f.delegate.borrow().require_session_auth.is_empty());
    }

    /// `Signaling_MultipleHeartbeats`: the legacy heartbeat repeats every 300
    /// seconds, and the third one is at 600 seconds.
    #[test]
    fn signaling_multiple_heartbeats() {
        let f = Fixture::new();
        f.replies(vec![Reply::ok("", None, Some(false))]);
        f.connect();
        f.fast_forward(TimeDelta::from_secs(700));

        let calls = f.full_calls();
        assert_eq!(calls.len(), 3);
        assert!(calls[0].is_initial);
        assert!(!calls[1].is_initial);
        assert!(!calls[2].is_initial);
        assert_eq!(f.client.borrow().lite_calls, 0);
        assert_eq!(f.observer.borrow().heartbeats_sent, 3);
        assert_eq!(f.delegate.borrow().first_successful, 1);
        assert!(f.delegate.borrow().host_owners.is_empty());
        assert!(f.delegate.borrow().require_session_auth.is_empty());
    }

    /// `Signaling_MultipleHeartbeats_Lite`: the lite heartbeats follow the first
    /// full one.
    #[test]
    fn signaling_multiple_heartbeats_lite() {
        let f = Fixture::new();
        f.replies(vec![Reply::ok("", None, Some(true))]);
        f.connect();
        f.fast_forward(TimeDelta::from_secs(700));

        assert_eq!(f.full_calls().len(), 1);
        assert_eq!(f.client.borrow().lite_calls, 2);
        assert_eq!(f.observer.borrow().heartbeats_sent, 3);
        assert_eq!(f.delegate.borrow().first_successful, 1);
        assert!(f.delegate.borrow().host_owners.is_empty());
        assert!(f.delegate.borrow().require_session_auth.is_empty());
    }

    /// `SetHostOfflineReason`: the reason is sent with the first heartbeat, and
    /// its acknowledgement runs the callback once.
    #[test]
    fn set_host_offline_reason() {
        let mut f = Fixture::new();
        let acks = Rc::new(RefCell::new(Vec::new()));
        let ack_sink = Rc::clone(&acks);
        f.sender.set_host_offline_reason(
            "test_error",
            OFFLINE_REASON_TIMEOUT,
            Box::new(move |success| ack_sink.borrow_mut().push(success)),
        );
        // Not connected, so nothing is sent yet.
        assert!(acks.borrow().is_empty());
        assert!(f.full_calls().is_empty());

        f.replies(vec![Reply::ok("", None, Some(false))]);
        f.connect();

        assert_eq!(
            f.full_calls(),
            vec![FullCall {
                is_initial: true,
                offline_reason: Some("test_error".to_string())
            }]
        );
        assert_eq!(f.observer.borrow().heartbeats_sent, 1);
        assert_eq!(*acks.borrow(), vec![true]);
        assert_eq!(f.delegate.borrow().first_successful, 1);
        assert!(f.delegate.borrow().host_owners.is_empty());
        assert!(f.delegate.borrow().require_session_auth.is_empty());
    }

    /// `SetHostOfflineReason` when the server does not acknowledge the reason:
    /// the callback runs with `false` when the timeout passes.
    #[test]
    fn set_host_offline_reason_times_out() {
        let mut f = Fixture::new();
        let acks = Rc::new(RefCell::new(Vec::new()));
        let ack_sink = Rc::clone(&acks);
        f.sender.set_host_offline_reason(
            "test_error",
            OFFLINE_REASON_TIMEOUT,
            Box::new(move |success| ack_sink.borrow_mut().push(success)),
        );
        f.client.borrow_mut().default_reply = Reply::error(Code::UNAVAILABLE, "unavailable");
        f.connect();
        assert!(acks.borrow().is_empty());

        f.fast_forward(OFFLINE_REASON_TIMEOUT);
        assert_eq!(*acks.borrow(), vec![false]);
    }

    /// `UnknownHostId`: `NOT_FOUND` is retried until the sender gives up.
    #[test]
    fn unknown_host_id() {
        let f = Fixture::new();
        f.client.borrow_mut().default_reply = Reply::error(Code::NOT_FOUND, "not found");
        f.connect();
        f.fast_forward_until_no_tasks();

        assert_eq!(f.delegate.borrow().host_not_found, 1);
        assert_eq!(f.delegate.borrow().first_successful, 0);
        assert!(f.observer.borrow().heartbeats_sent > 1);
    }

    /// `FailedToHeartbeat_Backoff`: a failure is retried after the backoff, and
    /// success resets the count.
    #[test]
    fn failed_to_heartbeat_backoff() {
        let f = Fixture::new();
        f.replies(vec![
            Reply::error(Code::UNAVAILABLE, "unavailable"),
            Reply::error(Code::UNAVAILABLE, "unavailable"),
            Reply::ok("", None, Some(false)),
        ]);
        assert_eq!(f.failure_count(), 0);
        f.connect();
        assert_eq!(f.failure_count(), 1);
        f.fast_forward(f.time_until_release());
        assert_eq!(f.failure_count(), 2);
        f.fast_forward(f.time_until_release());
        assert_eq!(f.failure_count(), 0);

        let calls = f.full_calls();
        assert_eq!(calls.len(), 3);
        assert!(calls[0].is_initial);
        assert_eq!(f.client.borrow().lite_calls, 0);
        assert_eq!(f.delegate.borrow().first_successful, 1);
    }

    /// `HostComesBackOnlineAfterServiceOutage`: a long outage is retried 20
    /// times, then the host comes back.
    #[test]
    fn host_comes_back_online_after_service_outage() {
        let f = Fixture::new();
        let retry_attempts = 20;
        let mut replies = vec![Reply::error(Code::UNAVAILABLE, "unavailable"); retry_attempts];
        replies.push(Reply::ok("", None, Some(false)));
        f.replies(replies);

        assert_eq!(f.failure_count(), 0);
        f.connect();
        for i in 1..=retry_attempts as i32 {
            assert_eq!(f.failure_count(), i);
            f.fast_forward(f.time_until_release());
        }
        assert_eq!(f.failure_count(), 0);

        let calls = f.full_calls();
        assert_eq!(calls.len(), retry_attempts + 1);
        assert!(calls[0].is_initial);
        assert_eq!(f.delegate.borrow().first_successful, 1);
    }

    /// `Unauthenticated`: the credentials are invalidated on each failure, and
    /// after enough of them the sender gives up.
    #[test]
    fn unauthenticated() {
        let f = Fixture::new();
        f.client.borrow_mut().default_reply =
            Reply::error(Code::UNAUTHENTICATED, "unauthenticated");
        f.connect();
        f.fast_forward_until_no_tasks();

        assert_eq!(f.delegate.borrow().auth_failed, 1);
        // Should retry heartbeating at least once.
        assert!(f.full_calls().len() > 1);
        assert_eq!(
            f.oauth.borrow().invalidations as usize,
            f.full_calls().len()
        );
    }

    /// The sender is a listener of the strategy only while it lives.
    #[test]
    fn dropping_the_sender_removes_its_listener() {
        let f = Fixture::new();
        assert_eq!(f.strategy.borrow().listeners.len(), 1);
        let Fixture {
            strategy, sender, ..
        } = f;
        drop(sender);
        assert!(strategy.borrow().listeners.is_empty());
    }

    /// Heartbeats are only sent while connected, so a timer fired while
    /// disconnected sends nothing.
    #[test]
    fn heartbeat_timer_is_stopped_on_disconnect() {
        let f = Fixture::new();
        f.replies(vec![Reply::ok("", None, Some(false))]);
        f.connect();
        assert!(f.sender.heartbeat_timer_running());
        f.disconnect();
        assert!(!f.sender.heartbeat_timer_running());
        assert!(f.client.borrow().cancel_calls > 0);
        f.fast_forward(TimeDelta::from_secs(700));
        assert_eq!(f.full_calls().len(), 1);
    }

    /// The ack callback is not run twice, even if the timeout was set before.
    #[test]
    fn offline_reason_ack_runs_callback_once() {
        let mut f = Fixture::new();
        let count = Rc::new(Cell::new(0));
        let sink = Rc::clone(&count);
        f.sender.set_host_offline_reason(
            "reason",
            OFFLINE_REASON_TIMEOUT,
            Box::new(move |_| sink.set(sink.get() + 1)),
        );
        f.replies(vec![Reply::ok("", None, Some(false))]);
        f.connect();
        f.fast_forward(TimeDelta::from_secs(246));
        assert_eq!(count.get(), 1);
    }
}
