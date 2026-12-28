// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/corp_signaling_connector.{h,cc}`.
//!
//! [`CorpSignalingConnector`] keeps the corp signaling connection of the host
//! open. It listens to the signal strategy and to the network. When the
//! connection drops, it reconnects with an exponential back-off. A connection
//! that stays up for 30 seconds resets the back-off. When the network comes
//! back, it reconnects 5 seconds later.
//!
//! The C++ class holds a raw pointer to the strategy, and registers itself as
//! its listener. Here the strategy is shared through an `Rc<RefCell<..>>`, and
//! the connector is an `Rc<RefCell<..>>` as well, since the strategy keeps only
//! a `Weak` to a listener. The connector never calls into the strategy while it
//! holds its own borrow, since a call of the strategy can notify the connector.
//!
//! The back-off entry reads the clock of the task queue, which is the time that
//! the timers run on, as the C++ back-off reads the mocked time of the tests.
//! The timers are the `OneShotTimer`s of C++.
//!
//! The network observer is registered with the global
//! `NetworkChangeNotifier`, which holds only a `Weak`, so the connector keeps
//! the observer alive. The C++ removes the observer in its destructor, and this
//! port does the same in `Drop`.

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
/// the log messages of the C++.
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

/// `CorpSignalingConnector`.
pub struct CorpSignalingConnector<J: 'static, R: 'static> {
    task_queue: TaskQueue,
    /// `signal_strategy_`.
    signal_strategy: SharedSignalStrategy<J, R>,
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

impl<J: 'static, R: 'static> CorpSignalingConnector<J, R> {
    /// The constructor. Registers the connector as a listener of
    /// `signal_strategy` and as a network change observer. The caller keeps the
    /// returned `Rc`. The C++ `signal_strategy` must outlive the connector, which
    /// the shared pointer ensures here.
    pub fn new(
        task_queue: TaskQueue,
        signal_strategy: SharedSignalStrategy<J, R>,
    ) -> Rc<RefCell<Self>> {
        let clock: Rc<dyn Clock> = Rc::new(task_queue.clone());
        let connector = Rc::new_cyclic(|weak: &Weak<RefCell<Self>>| {
            RefCell::new(Self {
                task_queue,
                signal_strategy: signal_strategy.clone(),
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
                let delay = {
                    let mut backoff = self.backoff.borrow_mut();
                    backoff.inform_of_request(false);
                    backoff.get_time_until_release()
                };
                self.try_reconnect(delay);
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

/// `DoReconnect()`: connects again if the strategy is still disconnected. The
/// connector is not borrowed during the call to the strategy.
fn do_reconnect<J: 'static, R: 'static>(weak: &Weak<RefCell<CorpSignalingConnector<J, R>>>) {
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

impl<J: 'static, R: 'static> Listener for CorpSignalingConnector<J, R> {
    type JingleMessage = J;
    type JingleMessageReply = R;

    fn on_signaling_state_changed(&mut self, state: State) {
        self.on_signaling_state_changed_inner(state);
    }
}

impl<J: 'static, R: 'static> Drop for CorpSignalingConnector<J, R> {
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
    connector: Weak<RefCell<CorpSignalingConnector<J, R>>>,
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
    use std::cell::RefCell;
    use std::rc::{Rc, Weak};

    use chromium_base::task::TaskQueue;
    use chromium_base::time::TimeDelta;
    use net_base_s5::network_change_notifier::ConnectionType;
    use remoting_host_s12::signal_strategy::{Error, Listener, SignalStrategy, State};
    use remoting_signaling_4::signaling_address::SignalingAddress;

    use super::{signal_strategy_error_to_string, CorpSignalingConnector, SharedSignalStrategy};

    type FakeListener = dyn Listener<JingleMessage = (), JingleMessageReply = ()>;

    /// `FakeSignalStrategy`, with the behaviour that the tests use: `connect()`
    /// goes to CONNECTED at once, or to CONNECTING with two-stage connect, and
    /// each change of the state notifies the listeners.
    struct FakeSignalStrategy {
        state: State,
        error: Error,
        two_stage_connect: bool,
        local_address: SignalingAddress,
        listeners: Vec<Weak<RefCell<FakeListener>>>,
        next_id: u64,
    }

    impl FakeSignalStrategy {
        fn set_state(&mut self, state: State) {
            self.state = state;
            // Copy the listeners out, so that a listener can reach the strategy.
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
            self.next_id += 1;
            self.next_id.to_string()
        }
    }

    struct Fixture {
        queue: TaskQueue,
        strategy: Rc<RefCell<FakeSignalStrategy>>,
        connector: Rc<RefCell<CorpSignalingConnector<(), ()>>>,
    }

    impl Fixture {
        fn new() -> Self {
            let strategy = Rc::new(RefCell::new(FakeSignalStrategy {
                state: State::Connected,
                error: Error::Ok,
                two_stage_connect: false,
                local_address: SignalingAddress::from_id("local_user@domain.com/chromoting_abc123"),
                listeners: Vec::new(),
                next_id: 0,
            }));
            // SimulateTwoStageConnect(); Disconnect();
            strategy.borrow_mut().two_stage_connect = true;
            strategy.borrow_mut().set_state(State::Disconnected);
            let queue = TaskQueue::default();
            let shared: SharedSignalStrategy<(), ()> = strategy.clone();
            let connector = CorpSignalingConnector::new(queue.clone(), shared);
            Self {
                queue,
                strategy,
                connector,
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

        fn failure_count(&self) -> i32 {
            self.connector.borrow().backoff.borrow().failure_count()
        }

        fn state(&self) -> State {
            self.strategy.borrow().get_state()
        }

        fn reset_timer_running(&self) -> bool {
            match self.connector.borrow().backoff_reset_timer {
                Some(id) => self.queue.is_pending(id),
                None => false,
            }
        }

        fn time_until_release(&self) -> TimeDelta {
            self.connector
                .borrow()
                .backoff
                .borrow()
                .get_time_until_release()
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            self.fast_forward_until_no_tasks_remain();
        }
    }

    #[test]
    fn start_and_succeed() {
        let fixture = Fixture::new();
        fixture.connector.borrow_mut().start();
        fixture.fast_forward_until_no_tasks_remain();
        assert_eq!(fixture.state(), State::Connecting);

        fixture.strategy.borrow_mut().set_state(State::Connected);
        assert_eq!(fixture.state(), State::Connected);
        assert!(fixture.reset_timer_running());
    }

    #[test]
    fn start_and_failed_then_retry_and_succeeded() {
        let fixture = Fixture::new();
        assert_eq!(fixture.failure_count(), 0);
        fixture.connector.borrow_mut().start();
        fixture.fast_forward_until_no_tasks_remain();
        assert_eq!(fixture.state(), State::Connecting);

        fixture.strategy.borrow_mut().error = Error::NetworkError;
        fixture.strategy.borrow_mut().set_state(State::Disconnected);
        assert_eq!(fixture.failure_count(), 1);

        fixture.queue.fast_forward_by(fixture.time_until_release());
        assert_eq!(fixture.state(), State::Connecting);
        fixture.strategy.borrow_mut().set_state(State::Connected);

        // The failure count is not reset immediately.
        assert_eq!(fixture.failure_count(), 1);
        // It is reset after the connection stayed up.
        fixture.fast_forward_until_no_tasks_remain();
        assert_eq!(fixture.failure_count(), 0);
    }

    #[test]
    fn start_and_immediately_disconnected_retry_with_backoff() {
        let fixture = Fixture::new();
        assert_eq!(fixture.failure_count(), 0);
        fixture.connector.borrow_mut().start();
        fixture.fast_forward_until_no_tasks_remain();
        assert_eq!(fixture.state(), State::Connecting);

        fixture.strategy.borrow_mut().set_state(State::Connected);
        assert_eq!(fixture.failure_count(), 0);
        fixture.strategy.borrow_mut().set_state(State::Disconnected);
        assert_eq!(fixture.failure_count(), 1);

        fixture.queue.fast_forward_by(fixture.time_until_release());
        assert_eq!(fixture.state(), State::Connecting);
        fixture.strategy.borrow_mut().set_state(State::Connected);

        assert_eq!(fixture.failure_count(), 1);
        fixture.fast_forward_until_no_tasks_remain();
        assert_eq!(fixture.failure_count(), 0);
    }

    #[test]
    fn auto_connect_on_network_change() {
        let fixture = Fixture::new();
        let observer = fixture
            .connector
            .borrow()
            .network_observer
            .clone()
            .unwrap_or_else(|| panic!("the observer is registered"));
        observer.on_network_changed(ConnectionType::Ethernet);

        // Reconnection starts with some delay.
        assert_eq!(fixture.state(), State::Disconnected);
        fixture.fast_forward_until_no_tasks_remain();
        assert_eq!(fixture.state(), State::Connecting);
    }

    #[test]
    fn error_names() {
        assert_eq!(signal_strategy_error_to_string(Error::Ok), "OK");
        assert_eq!(
            signal_strategy_error_to_string(Error::AuthenticationFailed),
            "AUTHENTICATION_FAILED"
        );
        assert_eq!(
            signal_strategy_error_to_string(Error::NetworkError),
            "NETWORK_ERROR"
        );
        assert_eq!(
            signal_strategy_error_to_string(Error::ProtocolError),
            "PROTOCOL_ERROR"
        );
    }

    #[test]
    fn no_reconnect_when_network_is_none() {
        let fixture = Fixture::new();
        let observer = fixture
            .connector
            .borrow()
            .network_observer
            .clone()
            .unwrap_or_else(|| panic!("the observer is registered"));
        observer.on_network_changed(ConnectionType::None);
        fixture.fast_forward_until_no_tasks_remain();
        assert_eq!(fixture.state(), State::Disconnected);
    }
}
