// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/ftl_signaling_connector.{h,cc}`: keeps the FTL
//! signaling connection of the host open.
//!
//! The connector listens to the signal strategy and to the network. When the
//! connection drops, it reconnects with an exponential back-off. A connection
//! that stays up for 30 seconds resets the back-off. When the network comes
//! back, it reconnects 5 seconds later. When the strategy reports an
//! authentication failure while signing in, the connector calls the
//! authentication failure callback and does not reconnect.
//!
//! The structure is the one of `CorpSignalingConnector` in `remoting-host-s18`:
//! the strategy is shared through an `Rc<RefCell<..>>`,
//! the connector is an `Rc<RefCell<..>>` that the strategy keeps a `Weak` to, and
//! the network observer is kept alive by the connector.
//!
//! The C++ reads the error of the strategy in `OnSignalingStateChanged`, and the
//! strategy notifies its listeners from inside its own calls. When the strategy
//! is busy with such a call, its state cannot be read yet. The port then makes
//! the decision in a task that runs once the call is over. That is the only
//! difference in when the decision is made, and the back-off is counted at once,
//! as in the C++.
//!
//! The back-off entry reads the clock of the task queue, which is the time that
//! the timers run on, as the C++ back-off reads the mocked time of the tests.
//!
//! The C++ logging of the state changes is not ported.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, TimeDelta};
use net_base_s3::backoff_entry::{BackoffEntry, Policy};
use net_base_s5::network_change_notifier::{
    ConnectionType, NetworkChangeNotifier, NetworkChangeObserver,
};
use remoting_host_s12::signal_strategy::{Error, Listener, SignalStrategy, State};

/// `kBackoffResetDelay`: a connection that stays up this long resets the back-off.
pub const BACKOFF_RESET_DELAY: TimeDelta = TimeDelta::from_secs(30);

/// `kNetworkChangeDelay`: the delay before reconnecting after a network change.
pub const NETWORK_CHANGE_DELAY: TimeDelta = TimeDelta::from_secs(5);

/// `kBackoffPolicy`.
pub static BACKOFF_POLICY: Policy = Policy {
    // Number of initial errors (in sequence) to ignore before applying
    // exponential back-off rules.
    num_errors_to_ignore: 0,
    // Initial delay for exponential back-off in ms. (1s)
    initial_delay_ms: 1000,
    // Factor by which the waiting time will be multiplied.
    multiply_factor: 2.0,
    // Fuzzing percentage. ex: 10% will spread requests randomly
    // between 90%-100% of the calculated time.
    jitter_factor: 0.5,
    // Maximum amount of time we are willing to delay our request in ms. (1m)
    maximum_backoff_ms: 60000,
    // Time to keep an entry from being discarded even when it has no
    // significant state, -1 to never discard.
    entry_lifetime_ms: -1,
    // Starts with initial delay.
    always_use_initial_delay: false,
};

/// `SignalStrategyErrorToString()`: the name of an error of the strategy, for
/// the log messages of the C++. An unknown value gives the empty string.
pub fn signal_strategy_error_to_string(error: Error) -> &'static str {
    match error {
        Error::Ok => "OK",
        Error::AuthenticationFailed => "AUTHENTICATION_FAILED",
        Error::NetworkError => "NETWORK_ERROR",
        Error::ProtocolError => "PROTOCOL_ERROR",
    }
}

/// The signal strategy, as the connector uses it.
pub type SharedSignalStrategy<J, R> = Rc<
    RefCell<
        dyn SignalStrategy<
            JingleMessage = J,
            JingleMessageReply = R,
            Listener = dyn Listener<JingleMessage = J, JingleMessageReply = R>,
        >,
    >,
>;

/// The listener type of the signal strategy.
type DynListener<J, R> = dyn Listener<JingleMessage = J, JingleMessageReply = R>;

/// `FtlSignalingConnector`.
pub struct FtlSignalingConnector<J: 'static, R: 'static> {
    task_queue: TaskQueue,
    /// `signal_strategy_`.
    signal_strategy: SharedSignalStrategy<J, R>,
    /// `auth_failed_callback_`. Called at most once, and then unset.
    auth_failed_callback: Option<Box<dyn FnOnce()>>,
    /// `backoff_`. Shared with the back-off reset task.
    backoff: Rc<RefCell<BackoffEntry<'static>>>,
    /// The pending task of `timer_`, the reconnect timer.
    timer: Option<TaskId>,
    /// The pending task of `backoff_reset_timer_`.
    backoff_reset_timer: Option<TaskId>,
    /// The listener that was registered with the strategy, for its removal.
    listener: Option<Weak<RefCell<DynListener<J, R>>>>,
    /// The network observer. The global notifier keeps only a `Weak` to it.
    network_observer: Option<Rc<dyn NetworkChangeObserver>>,
    /// The connector itself, for the tasks that it posts.
    self_weak: Weak<RefCell<Self>>,
}

impl<J: 'static, R: 'static> FtlSignalingConnector<J, R> {
    /// The constructor. `signal_strategy` must outlive the connector, which the
    /// shared pointer ensures here. `auth_failed_callback` is called when
    /// authentication fails, and then the connector does not reconnect any more.
    /// Registers the connector as a listener of `signal_strategy` and as a
    /// network change observer. The caller keeps the returned `Rc`.
    pub fn new(
        task_queue: TaskQueue,
        signal_strategy: SharedSignalStrategy<J, R>,
        auth_failed_callback: Box<dyn FnOnce()>,
    ) -> Rc<RefCell<Self>> {
        let clock: Rc<dyn Clock> = Rc::new(task_queue.clone());
        let connector = Rc::new_cyclic(|weak: &Weak<RefCell<Self>>| {
            RefCell::new(Self {
                task_queue,
                signal_strategy: signal_strategy.clone(),
                auth_failed_callback: Some(auth_failed_callback),
                backoff: Rc::new(RefCell::new(BackoffEntry::with_shared_clock(
                    &BACKOFF_POLICY,
                    clock,
                ))),
                timer: None,
                backoff_reset_timer: None,
                listener: None,
                network_observer: None,
                self_weak: weak.clone(),
            })
        });
        let listener: Weak<RefCell<DynListener<J, R>>> = {
            let as_listener: Rc<RefCell<DynListener<J, R>>> = connector.clone();
            Rc::downgrade(&as_listener)
        };
        let observer: Rc<dyn NetworkChangeObserver> = Rc::new(NetworkObserver {
            connector: Rc::downgrade(&connector),
        });
        NetworkChangeNotifier::add_network_change_observer(&observer);
        signal_strategy.borrow_mut().add_listener(listener.clone());
        {
            let mut this = connector.borrow_mut();
            this.listener = Some(listener);
            this.network_observer = Some(observer);
        }
        connector
    }

    /// `Start()`: connects at once.
    pub fn start(&mut self) {
        self.try_reconnect(TimeDelta::default());
    }

    /// `TryReconnect(delay)`: restarts the reconnect timer.
    fn try_reconnect(&mut self, delay: TimeDelta) {
        let weak = self.self_weak.clone();
        let id = self.task_queue.post_delayed(delay, move || {
            do_reconnect(&weak);
        });
        if let Some(previous) = self.timer.replace(id) {
            self.task_queue.cancel(previous);
        }
    }

    /// Whether the strategy failed to sign in with an authentication error.
    /// `None` if the strategy is busy with a call, so it cannot be read now.
    fn authentication_failed(&self) -> Option<bool> {
        let strategy = self.signal_strategy.try_borrow().ok()?;
        Some(strategy.is_sign_in_error() && strategy.get_error() == Error::AuthenticationFailed)
    }

    /// Takes the authentication failure callback, if it has not been called.
    /// The caller runs it, after it has released the borrow of the connector.
    fn take_auth_failed_callback(&mut self) -> Option<Box<dyn FnOnce()>> {
        self.auth_failed_callback.take()
    }

    /// Reconnects when the back-off releases the connection, as the C++ does
    /// after a disconnection.
    fn reconnect_after_disconnect(&mut self) {
        let delay = self.backoff.borrow().get_time_until_release();
        self.try_reconnect(delay);
    }

    /// `OnSignalingStateChanged()`: the state of the strategy changed.
    fn on_signaling_state_changed_inner(&mut self, state: State) {
        match state {
            State::Connected => {
                // A connection that stays up resets the back-off.
                let backoff = self.backoff.clone();
                let id = self
                    .task_queue
                    .post_delayed(BACKOFF_RESET_DELAY, move || backoff.borrow_mut().reset());
                if let Some(previous) = self.backoff_reset_timer.replace(id) {
                    self.task_queue.cancel(previous);
                }
            }
            State::Disconnected => {
                if let Some(id) = self.backoff_reset_timer.take() {
                    self.task_queue.cancel(id);
                }
                self.backoff.borrow_mut().inform_of_request(false);
                match self.authentication_failed() {
                    Some(true) => {
                        // The callback runs while the connector is borrowed by
                        // the strategy's notification. It must not reach the
                        // connector.
                        if let Some(callback) = self.take_auth_failed_callback() {
                            callback();
                        }
                    }
                    Some(false) => self.reconnect_after_disconnect(),
                    None => {
                        // The strategy is in a call that notified this
                        // connector. The decision is made in a task, which runs
                        // after that call.
                        let weak = self.self_weak.clone();
                        self.task_queue.post(move || decide_after_disconnect(&weak));
                    }
                }
            }
            State::Connecting => {}
        }
    }

    /// `OnNetworkChanged()`.
    fn on_network_changed_inner(&mut self, connection_type: ConnectionType) {
        if connection_type == ConnectionType::None {
            return;
        }
        let disconnected = self.signal_strategy.borrow().get_state() == State::Disconnected;
        if disconnected {
            self.try_reconnect(NETWORK_CHANGE_DELAY);
        }
    }
}

/// The decision of `OnSignalingStateChanged()` for a disconnection, made after
/// the strategy has finished its call. The back-off was counted already.
fn decide_after_disconnect<J: 'static, R: 'static>(
    weak: &Weak<RefCell<FtlSignalingConnector<J, R>>>,
) {
    let Some(connector) = weak.upgrade() else {
        return;
    };
    let callback = {
        let mut this = connector.borrow_mut();
        match this.authentication_failed() {
            Some(true) => this.take_auth_failed_callback(),
            // If the strategy is still busy, the connector reconnects, as the C++
            // does for an error other than an authentication failure.
            Some(false) | None => {
                this.reconnect_after_disconnect();
                None
            }
        }
    };
    drop(connector);
    if let Some(callback) = callback {
        callback();
    }
}

/// `DoReconnect()`: connects again if the strategy is still disconnected. The
/// connector is not borrowed during the call to the strategy.
fn do_reconnect<J: 'static, R: 'static>(weak: &Weak<RefCell<FtlSignalingConnector<J, R>>>) {
    let Some(connector) = weak.upgrade() else {
        return;
    };
    let strategy = {
        let mut this = connector.borrow_mut();
        this.timer = None;
        this.signal_strategy.clone()
    };
    drop(connector);
    let disconnected = strategy.borrow().get_state() == State::Disconnected;
    if disconnected {
        strategy.borrow_mut().connect();
    }
}

impl<J: 'static, R: 'static> Listener for FtlSignalingConnector<J, R> {
    type JingleMessage = J;
    type JingleMessageReply = R;

    fn on_signaling_state_changed(&mut self, state: State) {
        self.on_signaling_state_changed_inner(state);
    }
}

impl<J: 'static, R: 'static> Drop for FtlSignalingConnector<J, R> {
    /// `~FtlSignalingConnector()`: removes the listener and the network observer.
    fn drop(&mut self) {
        if let Some(id) = self.timer.take() {
            self.task_queue.cancel(id);
        }
        if let Some(id) = self.backoff_reset_timer.take() {
            self.task_queue.cancel(id);
        }
        if let Some(listener) = self.listener.take() {
            // The strategy compares the listeners by address, so a `Weak` whose
            // connector is being dropped can still be removed.
            if let Ok(mut strategy) = self.signal_strategy.try_borrow_mut() {
                strategy.remove_listener(&listener);
            }
        }
        // The network observer is dropped with the connector, and the notifier
        // then ignores it.
        self.network_observer.take();
    }
}

/// The network observer of the connector. It holds a `Weak` to the connector.
struct NetworkObserver<J: 'static, R: 'static> {
    connector: Weak<RefCell<FtlSignalingConnector<J, R>>>,
}

impl<J: 'static, R: 'static> NetworkChangeObserver for NetworkObserver<J, R> {
    /// `OnNetworkChanged(type)`.
    fn on_network_changed(&self, connection_type: ConnectionType) {
        if let Some(connector) = self.connector.upgrade() {
            connector
                .borrow_mut()
                .on_network_changed_inner(connection_type);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    use remoting_signaling_4::signaling_address::SignalingAddress;

    type FakeListener = dyn Listener<JingleMessage = (), JingleMessageReply = ()>;

    /// `FakeSignalStrategy`: `connect()` goes to CONNECTED at once, or to
    /// CONNECTING with two-stage connect. Each change of the state notifies the
    /// listeners, while the strategy is borrowed, as the C++ fake does.
    struct FakeSignalStrategy {
        state: State,
        error: Error,
        is_sign_in_error: bool,
        two_stage_connect: bool,
        local_address: SignalingAddress,
        listeners: Vec<Weak<RefCell<FakeListener>>>,
    }

    impl FakeSignalStrategy {
        fn set_state(&mut self, state: State) {
            if state == self.state {
                return;
            }
            self.state = state;
            let listeners: Vec<_> = self.listeners.iter().filter_map(Weak::upgrade).collect();
            for listener in listeners {
                listener.borrow_mut().on_signaling_state_changed(state);
            }
        }
    }

    impl SignalStrategy for FakeSignalStrategy {
        type JingleMessage = ();
        type JingleMessageReply = ();
        type Listener = FakeListener;

        fn connect(&mut self) {
            let state = if self.two_stage_connect {
                State::Connecting
            } else {
                State::Connected
            };
            self.set_state(state);
        }

        fn disconnect(&mut self) {
            self.set_state(State::Disconnected);
        }

        fn get_state(&self) -> State {
            self.state
        }

        fn get_error(&self) -> Error {
            self.error
        }

        fn get_local_address(&self) -> &SignalingAddress {
            &self.local_address
        }

        fn add_listener(&mut self, listener: Weak<RefCell<FakeListener>>) {
            self.listeners.push(listener);
        }

        fn remove_listener(&mut self, listener: &Weak<RefCell<FakeListener>>) {
            self.listeners.retain(|l| !Weak::ptr_eq(l, listener));
        }

        fn send_message(&mut self, _message: ()) -> bool {
            true
        }

        fn send_reply(&mut self, _message: ()) -> bool {
            true
        }

        fn get_next_id(&mut self) -> String {
            String::new()
        }

        fn is_sign_in_error(&self) -> bool {
            self.is_sign_in_error
        }
    }

    const LOCAL_FTL_ID: &str = "local_user@domain.com/chromoting_ftl_abc123";

    struct Fixture {
        queue: TaskQueue,
        strategy: Rc<RefCell<FakeSignalStrategy>>,
        connector: Rc<RefCell<FtlSignalingConnector<(), ()>>>,
        auth_failed_calls: Rc<Cell<i32>>,
    }

    impl Fixture {
        fn new() -> Self {
            let strategy = Rc::new(RefCell::new(FakeSignalStrategy {
                state: State::Connected,
                error: Error::Ok,
                is_sign_in_error: false,
                two_stage_connect: false,
                local_address: SignalingAddress::from_id(LOCAL_FTL_ID),
                listeners: Vec::new(),
            }));
            // SimulateTwoStageConnect(); Disconnect();
            strategy.borrow_mut().two_stage_connect = true;
            strategy.borrow_mut().set_state(State::Disconnected);
            let queue = TaskQueue::default();
            let auth_failed_calls = Rc::new(Cell::new(0));
            let calls = auth_failed_calls.clone();
            let shared: SharedSignalStrategy<(), ()> = strategy.clone();
            let connector = FtlSignalingConnector::new(
                queue.clone(),
                shared,
                Box::new(move || calls.set(calls.get() + 1)),
            );
            Self {
                queue,
                strategy,
                connector,
                auth_failed_calls,
            }
        }

        /// `FastForwardUntilNoTasksRemain()`.
        fn fast_forward_until_no_tasks_remain(&self) {
            for _ in 0..10_000 {
                if self.queue.pending_count() == 0 {
                    return;
                }
                self.queue.fast_forward_by(TimeDelta::from_minutes(10));
            }
        }

        fn state(&self) -> State {
            self.strategy.borrow().get_state()
        }

        fn set_state(&self, state: State) {
            self.strategy.borrow_mut().set_state(state);
        }

        fn backoff_failure_count(&self) -> i32 {
            self.connector.borrow().backoff.borrow().failure_count()
        }

        fn backoff_time_until_release(&self) -> TimeDelta {
            self.connector
                .borrow()
                .backoff
                .borrow()
                .get_time_until_release()
        }

        /// `backoff_reset_timer_.IsRunning()`.
        fn backoff_reset_timer_is_running(&self) -> bool {
            let connector = self.connector.borrow();
            connector
                .backoff_reset_timer
                .is_some_and(|id| self.queue.is_pending(id))
        }
    }

    #[test]
    fn start_and_succeed() {
        let fixture = Fixture::new();
        fixture.connector.borrow_mut().start();
        fixture.fast_forward_until_no_tasks_remain();
        assert_eq!(fixture.state(), State::Connecting);
        fixture.set_state(State::Connected);
        assert_eq!(fixture.state(), State::Connected);
        assert!(fixture.backoff_reset_timer_is_running());
    }

    #[test]
    fn start_and_auth_failed() {
        let fixture = Fixture::new();
        fixture.connector.borrow_mut().start();
        fixture.fast_forward_until_no_tasks_remain();
        assert_eq!(fixture.state(), State::Connecting);
        {
            let mut strategy = fixture.strategy.borrow_mut();
            strategy.is_sign_in_error = true;
            strategy.error = Error::AuthenticationFailed;
        }
        // The strategy is busy while it notifies the connector, so the decision
        // is made in a task after the call.
        fixture.set_state(State::Disconnected);
        assert_eq!(fixture.auth_failed_calls.get(), 0);
        fixture.fast_forward_until_no_tasks_remain();
        assert_eq!(fixture.auth_failed_calls.get(), 1);
        // The connector does not reconnect after an authentication failure.
        assert_eq!(fixture.state(), State::Disconnected);
    }

    #[test]
    fn start_and_failed_then_retry_and_succeeded() {
        let fixture = Fixture::new();
        assert_eq!(fixture.backoff_failure_count(), 0);
        fixture.connector.borrow_mut().start();
        fixture.fast_forward_until_no_tasks_remain();
        assert_eq!(fixture.state(), State::Connecting);
        fixture.strategy.borrow_mut().error = Error::NetworkError;
        fixture.set_state(State::Disconnected);
        assert_eq!(fixture.backoff_failure_count(), 1);
        fixture
            .queue
            .fast_forward_by(fixture.backoff_time_until_release());
        assert_eq!(fixture.state(), State::Connecting);
        fixture.set_state(State::Connected);
        // The failure count is not reset at once.
        assert_eq!(fixture.backoff_failure_count(), 1);
        // The failure count is reset to zero later.
        fixture.fast_forward_until_no_tasks_remain();
        assert_eq!(fixture.backoff_failure_count(), 0);
    }

    #[test]
    fn start_and_immediately_disconnected_retry_with_backoff() {
        let fixture = Fixture::new();
        assert_eq!(fixture.backoff_failure_count(), 0);
        fixture.connector.borrow_mut().start();
        fixture.fast_forward_until_no_tasks_remain();
        assert_eq!(fixture.state(), State::Connecting);
        fixture.set_state(State::Connected);
        assert_eq!(fixture.backoff_failure_count(), 0);
        fixture.set_state(State::Disconnected);
        assert_eq!(fixture.backoff_failure_count(), 1);
        fixture
            .queue
            .fast_forward_by(fixture.backoff_time_until_release());
        assert_eq!(fixture.state(), State::Connecting);
        fixture.set_state(State::Connected);
        assert_eq!(fixture.backoff_failure_count(), 1);
        fixture.fast_forward_until_no_tasks_remain();
        assert_eq!(fixture.backoff_failure_count(), 0);
    }

    #[test]
    fn auto_connect_on_network_change() {
        let fixture = Fixture::new();
        fixture
            .connector
            .borrow_mut()
            .on_network_changed_inner(ConnectionType::Ethernet);
        // Reconnection starts with some delay.
        assert_eq!(fixture.state(), State::Disconnected);
        fixture.fast_forward_until_no_tasks_remain();
        assert_eq!(fixture.state(), State::Connecting);
    }
}
