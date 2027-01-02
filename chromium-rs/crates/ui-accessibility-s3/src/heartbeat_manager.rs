// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/gcm/engine/heartbeat_manager.{h,cc}`: sends heartbeats
//! on the MCS connection, and resets the connection when one is not answered.
//!
//! The C++ uses these, which are not in a crate in the form the class needs:
//!
//! - `base::RetainingOneShotTimer` is [`OneShotTimer`], a delayed task of
//!   [`TaskQueue`] that is kept while it is pending.
//! - `base::PowerMonitor` is the [`PowerMonitorSource`] of
//!   `services-device-s2`, which the caller passes to [`HeartbeatManager::new`]
//!   instead of using the global. The class is a [`PowerSuspendObserver`].
//! - `base::Time::Now()` and `base::TimeTicks::Now()` are the [`Clock`] given to
//!   [`HeartbeatManager::new`].
//! - `net::NetworkChangeNotifier::GetConnectionType()` is the static of
//!   `net-base-s5`.
//! - `mcs_proto::HeartbeatConfig` is [`HeartbeatConfig`], with the fields of
//!   `mcs.proto`.
//!
//! The polling check for a missed heartbeat is the Linux branch of the C++. It
//! is switched on by the `poll_for_missed_heartbeat` argument of
//! [`HeartbeatManager::new`]: Linux passes `true`, and the other systems, which
//! report suspend and resume, pass `false`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chrome_browser_s21::connection_factory::ConnectionResetReason;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use net_base_s5::network_change_notifier::{ConnectionType, NetworkChangeNotifier};
use services_device_s2::power_monitor_message_broadcaster::{
    PowerMonitorSource, PowerSuspendObserver,
};

/// The default heartbeat when on a mobile or unknown network, 28 minutes.
const CELL_HEARTBEAT_DEFAULT_MS: i32 = 1000 * 60 * 28;
/// The default heartbeat when on WiFi, also used for ethernet, 15 minutes.
const WIFI_HEARTBEAT_DEFAULT_MS: i32 = 1000 * 60 * 15;
/// The default heartbeat ack interval, 1 minute.
const HEARTBEAT_ACK_DEFAULT_MS: i32 = 1000 * 60;
/// Minimum time spent sleeping before a new heartbeat is forced, 10 seconds.
const MIN_SUSPEND_TIME_MS: i32 = 1000 * 10;
/// The period of the check for a missed heartbeat, 5 minutes (Linux only).
const HEARTBEAT_MISSED_CHECK_MS: i32 = 1000 * 60 * 5;

/// `mcs_proto::HeartbeatConfig` of `google_apis/gcm/protocol/mcs.proto`. Its
/// fields are all optional, so it has no required field to be missing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HeartbeatConfig {
    pub upload_stat: Option<bool>,
    pub ip: Option<String>,
    pub interval_ms: Option<i32>,
}

impl HeartbeatConfig {
    /// `IsInitialized()`. There are no required fields, so it is always true.
    pub fn is_initialized(&self) -> bool {
        true
    }
}

/// `base::RepeatingCallback<void(ConnectionResetReason)>`.
pub type ReconnectCallback = Rc<dyn Fn(ConnectionResetReason)>;

/// `base::RetainingOneShotTimer`, on a task queue. Starting it while it runs
/// restarts it, and `is_running` is false once the task has run.
struct OneShotTimer {
    queue: TaskQueue,
    clock: Rc<dyn Clock>,
    task: Option<TaskId>,
    desired_run_time: TimeTicks,
}

impl OneShotTimer {
    fn is_running(&self) -> bool {
        self.task.is_some_and(|id| self.queue.is_pending(id))
    }

    fn start(&mut self, delay: TimeDelta, task: impl FnOnce() + 'static) {
        self.stop();
        self.desired_run_time = self.clock.now_ticks() + delay;
        self.task = Some(self.queue.post_delayed(delay, task));
    }

    fn stop(&mut self) {
        if let Some(id) = self.task.take() {
            self.queue.cancel(id);
        }
    }
}

/// Everything that the C++ object keeps, behind `Rc<RefCell<...>>`. No borrow
/// of it is held while a callback runs.
struct State {
    io_task_runner: TaskQueue,
    clock: Rc<dyn Clock>,
    power_monitor: Rc<dyn PowerMonitorSource>,
    /// The suspend observer that is registered with the power monitor. It holds
    /// the state weakly.
    suspend_observer: Rc<dyn PowerSuspendObserver>,
    /// `heartbeat_expected_time_`. `None` is the null time.
    heartbeat_expected_time: Option<Time>,
    /// Whether the last heartbeat ping sent has been acknowledged or not.
    waiting_for_ack: bool,
    /// The current heartbeat interval.
    heartbeat_interval_ms: i32,
    /// The most recent server-provided interval, 0 if none was provided.
    server_interval_ms: i32,
    heartbeat_timer: OneShotTimer,
    /// When the machine was last suspended.
    suspend_time: Time,
    /// `send_heartbeat_callback_`. `None` until `start`.
    send_heartbeat_callback: Option<Rc<dyn Fn()>>,
    /// `trigger_reconnect_callback_`. `None` until `start`.
    trigger_reconnect_callback: Option<ReconnectCallback>,
    /// Counts `InvalidateWeakPtrs()`. A task posted in one epoch does nothing
    /// in a later one, as a `WeakPtr` of the C++ does.
    weak_epoch: u64,
    /// Whether the restarted timer also posts the polling check for a missed
    /// heartbeat. The C++ does this on Linux only.
    poll_for_missed_heartbeat: bool,
}

/// The suspend observer of a manager. It does not own the manager's state.
struct SuspendObserver(Weak<RefCell<State>>);

impl PowerSuspendObserver for SuspendObserver {
    fn on_suspend(&self) {
        if let Some(state) = self.0.upgrade() {
            on_suspend(&state);
        }
    }

    fn on_resume(&self) {
        if let Some(state) = self.0.upgrade() {
            on_resume(&state);
        }
    }
}

/// A heartbeat manager: sends heartbeats and triggers reconnection when they
/// are not acknowledged.
pub struct HeartbeatManager {
    state: Rc<RefCell<State>>,
}

impl HeartbeatManager {
    /// `io_task_runner` runs the IO tasks. `maybe_power_wrapped_io_task_runner`
    /// runs the heartbeat timer, so that a delayed task can wake the system.
    /// `poll_for_missed_heartbeat` is true where the C++ polls, which is Linux.
    pub fn new(
        io_task_runner: TaskQueue,
        maybe_power_wrapped_io_task_runner: TaskQueue,
        clock: Rc<dyn Clock>,
        power_monitor: Rc<dyn PowerMonitorSource>,
        poll_for_missed_heartbeat: bool,
    ) -> Self {
        let state = Rc::new_cyclic(|weak: &Weak<RefCell<State>>| {
            RefCell::new(State {
                io_task_runner,
                clock: Rc::clone(&clock),
                power_monitor,
                suspend_observer: Rc::new(SuspendObserver(weak.clone())),
                heartbeat_expected_time: None,
                waiting_for_ack: false,
                heartbeat_interval_ms: 0,
                server_interval_ms: 0,
                heartbeat_timer: OneShotTimer {
                    queue: maybe_power_wrapped_io_task_runner,
                    clock,
                    task: None,
                    desired_run_time: TimeTicks::default(),
                },
                suspend_time: Time::default(),
                send_heartbeat_callback: None,
                trigger_reconnect_callback: None,
                weak_epoch: 0,
                poll_for_missed_heartbeat,
            })
        });
        Self { state }
    }

    /// Starts the heartbeat logic. `send_heartbeat_callback` sends a heartbeat,
    /// and only one can be outstanding at a time.
    pub fn start(
        &self,
        send_heartbeat_callback: Rc<dyn Fn()>,
        trigger_reconnect_callback: ReconnectCallback,
    ) {
        let (power_monitor, observer) = {
            let mut state = self.state.borrow_mut();
            state.send_heartbeat_callback = Some(send_heartbeat_callback);
            state.trigger_reconnect_callback = Some(trigger_reconnect_callback);
            (
                Rc::clone(&state.power_monitor),
                Rc::clone(&state.suspend_observer),
            )
        };
        // Listen for system suspend and resume events.
        power_monitor.add_power_suspend_observer(observer);

        // Calculates the heartbeat interval just before the timer starts.
        update_heartbeat_interval(&self.state);

        // Kicks off the timer.
        self.state.borrow_mut().waiting_for_ack = false;
        restart_timer(&self.state);
    }

    /// Immediately sends a heartbeat and starts the ack timeout timer if no
    /// heartbeat ack is already pending. Must only be called after `start`.
    ///
    /// # Panics
    ///
    /// If `start` has not been called, as the C++ `CHECK`s.
    pub fn send_immediate_heartbeat(&self) {
        {
            let state = self.state.borrow();
            assert!(state.heartbeat_interval_ms > 0);
            assert!(state.send_heartbeat_callback.is_some());
            assert!(state.trigger_reconnect_callback.is_some());
            if !state.heartbeat_timer.is_running() || state.waiting_for_ack {
                return;
            }
        }
        on_heartbeat_triggered(&self.state);
    }

    /// Stops the timer. `start` must be called again to send heartbeats.
    pub fn stop(&self) {
        stop(&self.state);
    }

    /// Resets the heartbeat timer. Valid even when no heartbeat is associated
    /// with the ack.
    pub fn on_heartbeat_acked(&self) {
        if !self.state.borrow().heartbeat_timer.is_running() {
            return;
        }
        self.state.borrow_mut().waiting_for_ack = false;
        restart_timer(&self.state);
    }

    /// Updates the current heartbeat interval. A config without an interval, or
    /// with one that is not positive, is ignored.
    pub fn update_heartbeat_config(&self, config: &HeartbeatConfig) {
        let interval_ms = match config.interval_ms {
            Some(interval_ms) if config.is_initialized() && interval_ms > 0 => interval_ms,
            _ => return,
        };
        self.state.borrow_mut().server_interval_ms = interval_ms;

        // The interval is recalculated when a new server interval is available.
        update_heartbeat_interval(&self.state);
    }

    /// The time at which the next heartbeat timer fires, or the null time if
    /// no heartbeat is pending.
    pub fn get_next_heartbeat_time_for_testing(&self) -> TimeTicks {
        let state = self.state.borrow();
        if state.heartbeat_timer.is_running() {
            state.heartbeat_timer.desired_run_time
        } else {
            TimeTicks::default()
        }
    }

    /// `OnSuspend()`: records the time, so that on resume the suspended time is
    /// known.
    pub fn on_suspend(&self) {
        on_suspend(&self.state);
    }

    /// `OnResume()`: forces a heartbeat after a long enough suspend.
    pub fn on_resume(&self) {
        on_resume(&self.state);
    }
}

impl Drop for HeartbeatManager {
    /// Stops listening for system suspend and resume events.
    fn drop(&mut self) {
        let (power_monitor, observer) = {
            let state = self.state.borrow();
            (
                Rc::clone(&state.power_monitor),
                Rc::clone(&state.suspend_observer),
            )
        };
        power_monitor.remove_power_suspend_observer(&observer);
    }
}

fn on_suspend(state: &Rc<RefCell<State>>) {
    let clock = Rc::clone(&state.borrow().clock);
    let now = clock.now();
    state.borrow_mut().suspend_time = now;
}

fn on_resume(state: &Rc<RefCell<State>>) {
    let (clock, suspend_time, has_send_callback) = {
        let state = state.borrow();
        (
            Rc::clone(&state.clock),
            state.suspend_time,
            state.send_heartbeat_callback.is_some(),
        )
    };
    let elapsed = clock.now() - suspend_time;

    // Makes sure a minimum amount of time has passed before forcing a heartbeat,
    // to avoid a tight loop. If the manager has not been started, nothing is
    // done.
    if elapsed > TimeDelta::from_millis(i64::from(MIN_SUSPEND_TIME_MS)) && has_send_callback {
        on_heartbeat_triggered(state);
    }
}

/// Sends a heartbeat, or resets the connection if the last one was not
/// acknowledged.
fn on_heartbeat_triggered(state: &Rc<RefCell<State>>) {
    // Invalidates the weak pointers that the heartbeat checks hold.
    let waiting_for_ack = {
        let mut state = state.borrow_mut();
        state.weak_epoch += 1;
        state.waiting_for_ack
    };
    if waiting_for_ack {
        // LOG(WARNING) is left out.
        reset_connection(state, ConnectionResetReason::HeartbeatFailure);
        return;
    }

    state.borrow_mut().waiting_for_ack = true;
    restart_timer(state);
    // The callback runs with no borrow of the state held.
    let send = state.borrow().send_heartbeat_callback.clone();
    if let Some(send) = send {
        send();
    }
}

/// Restarts the heartbeat timer. Where polling is on, also posts the check for
/// a missed heartbeat.
fn restart_timer(state: &Rc<RefCell<State>>) {
    let (interval_ms, io_task_runner, epoch, poll) = {
        let mut state = state.borrow_mut();
        // Read here so that the ack interval is used while an ack is pending.
        let interval_ms = if state.waiting_for_ack {
            HEARTBEAT_ACK_DEFAULT_MS
        } else {
            state.heartbeat_interval_ms
        };
        let now = state.clock.now();
        let delay = TimeDelta::from_millis(i64::from(interval_ms));
        state.heartbeat_expected_time = Some(now + delay);
        (
            interval_ms,
            state.io_task_runner.clone(),
            state.weak_epoch,
            state.poll_for_missed_heartbeat,
        )
    };

    let weak = Rc::downgrade(state);
    let timer_weak = weak.clone();
    state.borrow_mut().heartbeat_timer.start(
        TimeDelta::from_millis(i64::from(interval_ms)),
        move || {
            if let Some(state) = timer_weak.upgrade() {
                if state.borrow().weak_epoch == epoch {
                    on_heartbeat_triggered(&state);
                }
            }
        },
    );

    if poll {
        post_missed_heartbeat_check(&io_task_runner, weak, epoch);
    }
}

/// Posts `check_for_missed_heartbeat` after the poll period, if the epoch is
/// still current when it runs.
fn post_missed_heartbeat_check(io_task_runner: &TaskQueue, weak: Weak<RefCell<State>>, epoch: u64) {
    io_task_runner.post_delayed(
        TimeDelta::from_millis(i64::from(HEARTBEAT_MISSED_CHECK_MS)),
        move || {
            if let Some(state) = weak.upgrade() {
                if state.borrow().weak_epoch == epoch {
                    check_for_missed_heartbeat(&state);
                }
            }
        },
    );
}

/// Triggers the heartbeat if its time has passed, and polls again otherwise.
fn check_for_missed_heartbeat(state: &Rc<RefCell<State>>) {
    let (expected, clock, io_task_runner, epoch, poll) = {
        let state = state.borrow();
        (
            state.heartbeat_expected_time,
            Rc::clone(&state.clock),
            state.io_task_runner.clone(),
            state.weak_epoch,
            state.poll_for_missed_heartbeat,
        )
    };
    // No heartbeat is pending.
    let Some(expected) = expected else {
        return;
    };

    // The heartbeat has been missed, so it is triggered by hand.
    if clock.now() > expected {
        on_heartbeat_triggered(state);
        return;
    }

    // Checks again later, where polling is on.
    if poll {
        post_missed_heartbeat_check(&io_task_runner, Rc::downgrade(state), epoch);
    }
}

/// Calculates and sets the current heartbeat interval.
fn update_heartbeat_interval(state: &Rc<RefCell<State>>) {
    let needs_default = {
        let state = state.borrow();
        state.server_interval_ms == 0 && state.heartbeat_interval_ms == 0
    };
    let default = if needs_default {
        Some(default_heartbeat_interval())
    } else {
        None
    };
    let mut state = state.borrow_mut();
    if state.server_interval_ms != 0 {
        // A server interval overrides the local one.
        state.heartbeat_interval_ms = state.server_interval_ms;
    } else if let Some(default) = default {
        // With no interval, it is calculated from the network type.
        state.heartbeat_interval_ms = default;
    }
    debug_assert!(state.heartbeat_interval_ms > 0);
}

/// The interval for the current network: the longer cellular one for unknown
/// connections, and the WiFi one for WiFi and ethernet.
fn default_heartbeat_interval() -> i32 {
    match NetworkChangeNotifier::get_connection_type() {
        ConnectionType::Wifi | ConnectionType::Ethernet => WIFI_HEARTBEAT_DEFAULT_MS,
        _ => CELL_HEARTBEAT_DEFAULT_MS,
    }
}

/// Stops the heartbeat and triggers a connection reset with `reason`.
fn reset_connection(state: &Rc<RefCell<State>>, reason: ConnectionResetReason) {
    stop(state);
    let reconnect = state.borrow().trigger_reconnect_callback.clone();
    if let Some(reconnect) = reconnect {
        reconnect(reason);
    }
}

/// `Stop()`: clears the timer and the state, and stops listening for suspend.
fn stop(state: &Rc<RefCell<State>>) {
    let (power_monitor, observer) = {
        let mut state_ref = state.borrow_mut();
        state_ref.heartbeat_expected_time = None;
        state_ref.heartbeat_interval_ms = 0;
        state_ref.heartbeat_timer.stop();
        state_ref.waiting_for_ack = false;
        (
            Rc::clone(&state_ref.power_monitor),
            Rc::clone(&state_ref.suspend_observer),
        )
    };
    power_monitor.remove_power_suspend_observer(&observer);
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use chromium_base::time::TestClock;
    use chromium_mojom::mojo::public::mojom::base::battery_power_status::BatteryPowerStatus;
    use services_device_s2::power_monitor_message_broadcaster::PowerStateObserver;
    use std::cell::Cell;

    /// Records the observers that are added and removed.
    #[derive(Default)]
    struct FakePowerMonitor {
        suspend_observers: RefCell<Vec<Rc<dyn PowerSuspendObserver>>>,
    }

    impl PowerMonitorSource for FakePowerMonitor {
        fn is_initialized(&self) -> bool {
            true
        }

        fn battery_power_status(&self) -> BatteryPowerStatus {
            BatteryPowerStatus::default()
        }

        fn add_power_state_observer(&self, _observer: Rc<dyn PowerStateObserver>) {}

        fn remove_power_state_observer(&self, _observer: &Rc<dyn PowerStateObserver>) {}

        fn add_power_suspend_observer(&self, observer: Rc<dyn PowerSuspendObserver>) {
            self.suspend_observers.borrow_mut().push(observer);
        }

        fn remove_power_suspend_observer(&self, observer: &Rc<dyn PowerSuspendObserver>) {
            self.suspend_observers
                .borrow_mut()
                .retain(|registered| !Rc::ptr_eq(registered, observer));
        }
    }

    struct TestHeartbeatManager {
        manager: HeartbeatManager,
        clock: TestClock,
        power_monitor: Rc<FakePowerMonitor>,
        heartbeats_sent: Rc<Cell<i32>>,
        reconnects_triggered: Rc<Cell<i32>>,
    }

    impl TestHeartbeatManager {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let clock = TestClock::default();
            let power_monitor = Rc::new(FakePowerMonitor::default());
            let manager = HeartbeatManager::new(
                queue.clone(),
                queue,
                Rc::new(clock.clone()),
                Rc::clone(&power_monitor) as Rc<dyn PowerMonitorSource>,
                true,
            );
            Self {
                manager,
                clock,
                power_monitor,
                heartbeats_sent: Rc::new(Cell::new(0)),
                reconnects_triggered: Rc::new(Cell::new(0)),
            }
        }

        fn start_manager(&self) {
            let sent = Rc::clone(&self.heartbeats_sent);
            let reconnects = Rc::clone(&self.reconnects_triggered);
            self.manager.start(
                Rc::new(move || sent.set(sent.get() + 1)),
                Rc::new(move |_reason| reconnects.set(reconnects.get() + 1)),
            );
        }

        /// Bypasses the heartbeat timer, and sends the heartbeat now.
        fn trigger_heartbeat(&self) {
            on_heartbeat_triggered(&self.manager.state);
        }

        /// Checks for a missed heartbeat now.
        fn trigger_missed_heartbeat_check(&self) {
            check_for_missed_heartbeat(&self.manager.state);
        }

        fn now_ticks(&self) -> TimeTicks {
            self.clock.now_ticks()
        }
    }

    fn config(interval_ms: i32) -> HeartbeatConfig {
        HeartbeatConfig {
            interval_ms: Some(interval_ms),
            ..HeartbeatConfig::default()
        }
    }

    // Basic initialization. No heartbeat should be pending.
    #[test]
    fn init() {
        let test = TestHeartbeatManager::new();
        assert_eq!(
            test.manager.get_next_heartbeat_time_for_testing(),
            TimeTicks::default()
        );
    }

    // Acknowledging a heartbeat before starting the manager has no effect.
    #[test]
    fn ack_before_start() {
        let test = TestHeartbeatManager::new();
        test.manager.on_heartbeat_acked();
        assert_eq!(
            test.manager.get_next_heartbeat_time_for_testing(),
            TimeTicks::default()
        );
    }

    // Starting the manager starts the heartbeat timer.
    #[test]
    fn start() {
        let test = TestHeartbeatManager::new();
        test.start_manager();
        assert!(test.manager.get_next_heartbeat_time_for_testing() > test.now_ticks());
        assert_eq!(test.heartbeats_sent.get(), 0);
        assert_eq!(test.reconnects_triggered.get(), 0);
    }

    // Acking the heartbeat triggers a new heartbeat timer.
    #[test]
    fn acked_heartbeat() {
        let test = TestHeartbeatManager::new();
        test.start_manager();
        test.trigger_heartbeat();
        let heartbeat = test.manager.get_next_heartbeat_time_for_testing();
        assert!(heartbeat > test.now_ticks());
        assert_eq!(test.heartbeats_sent.get(), 1);
        assert_eq!(test.reconnects_triggered.get(), 0);

        test.manager.on_heartbeat_acked();
        assert!(heartbeat < test.manager.get_next_heartbeat_time_for_testing());
        assert_eq!(test.heartbeats_sent.get(), 1);
        assert_eq!(test.reconnects_triggered.get(), 0);

        test.trigger_heartbeat();
        assert_eq!(test.heartbeats_sent.get(), 2);
        assert_eq!(test.reconnects_triggered.get(), 0);
    }

    // Triggering a heartbeat while one is outstanding resets the connection.
    #[test]
    fn unacked_heartbeat() {
        let test = TestHeartbeatManager::new();
        test.start_manager();
        test.trigger_heartbeat();
        assert_eq!(test.heartbeats_sent.get(), 1);
        assert_eq!(test.reconnects_triggered.get(), 0);

        test.trigger_heartbeat();
        assert_eq!(test.heartbeats_sent.get(), 1);
        assert_eq!(test.reconnects_triggered.get(), 1);
    }

    // An interval set before start is used at start.
    #[test]
    fn update_interval_then_start() {
        let interval_ms = 60 * 1000;
        let test = TestHeartbeatManager::new();
        test.manager.update_heartbeat_config(&config(interval_ms));
        assert_eq!(
            test.manager.get_next_heartbeat_time_for_testing(),
            TimeTicks::default()
        );
        test.start_manager();
        assert!(
            test.manager.get_next_heartbeat_time_for_testing() - test.now_ticks()
                <= TimeDelta::from_millis(i64::from(interval_ms))
        );
    }

    // An interval set after start is used from the next heartbeat on.
    #[test]
    fn start_then_update_interval() {
        let interval_ms = 60 * 1000;
        let test = TestHeartbeatManager::new();
        test.start_manager();
        let heartbeat = test.manager.get_next_heartbeat_time_for_testing();
        assert!(heartbeat - test.now_ticks() > TimeDelta::from_millis(i64::from(interval_ms)));

        // Updating the interval does not affect an outstanding heartbeat.
        test.manager.update_heartbeat_config(&config(interval_ms));
        assert_eq!(
            heartbeat,
            test.manager.get_next_heartbeat_time_for_testing()
        );

        // Triggering and acking the heartbeat posts one with the new interval.
        test.trigger_heartbeat();
        test.manager.on_heartbeat_acked();

        assert!(
            test.manager.get_next_heartbeat_time_for_testing() - test.now_ticks()
                <= TimeDelta::from_millis(i64::from(interval_ms))
        );
        assert_ne!(
            heartbeat,
            test.manager.get_next_heartbeat_time_for_testing()
        );
    }

    // Stopping the manager resets the heartbeat timer.
    #[test]
    fn stop() {
        let test = TestHeartbeatManager::new();
        test.start_manager();
        assert!(test.manager.get_next_heartbeat_time_for_testing() > test.now_ticks());

        test.manager.stop();
        assert_eq!(
            test.manager.get_next_heartbeat_time_for_testing(),
            TimeTicks::default()
        );
    }

    // The check for a missed heartbeat sends nothing before its time, and does
    // nothing while stopped.
    #[test]
    fn missed_heartbeat() {
        let test = TestHeartbeatManager::new();
        // Does nothing while stopped.
        test.trigger_missed_heartbeat_check();
        test.start_manager();
        assert_eq!(test.heartbeats_sent.get(), 0);

        // Does nothing before the period is reached.
        test.trigger_missed_heartbeat_check();
        assert_eq!(test.heartbeats_sent.get(), 0);
    }

    // The manager registers itself with the power monitor at start, and removes
    // itself at stop and when dropped.
    #[test]
    fn registers_as_suspend_observer() {
        let test = TestHeartbeatManager::new();
        test.start_manager();
        assert_eq!(test.power_monitor.suspend_observers.borrow().len(), 1);
        test.manager.stop();
        assert!(test.power_monitor.suspend_observers.borrow().is_empty());
        test.start_manager();
        assert_eq!(test.power_monitor.suspend_observers.borrow().len(), 1);
        drop(test.manager);
        assert!(test.power_monitor.suspend_observers.borrow().is_empty());
    }

    #[test]
    fn suspend_then_resume_after_minimum_forces_heartbeat() {
        let test = TestHeartbeatManager::new();
        test.start_manager();
        test.manager.on_suspend();
        test.clock
            .advance(TimeDelta::from_millis(i64::from(MIN_SUSPEND_TIME_MS) / 2));
        test.manager.on_resume();
        assert_eq!(test.heartbeats_sent.get(), 0);
        test.manager.on_suspend();
        test.clock
            .advance(TimeDelta::from_millis(i64::from(MIN_SUSPEND_TIME_MS) + 1));
        test.manager.on_resume();
        assert_eq!(test.heartbeats_sent.get(), 1);
    }

    // Each restart of the timer posts the check for a missed heartbeat only
    // where polling is on, which is Linux in the C++. The timer itself is one
    // task of the queue, so the check makes a second one.
    #[test]
    fn missed_heartbeat_check_is_posted_only_where_polling_is_on() {
        for (poll, pending_tasks) in [(true, 2), (false, 1)] {
            let queue = TaskQueue::default();
            let manager = HeartbeatManager::new(
                queue.clone(),
                queue.clone(),
                Rc::new(TestClock::default()),
                Rc::new(FakePowerMonitor::default()),
                poll,
            );
            manager.start(Rc::new(|| {}), Rc::new(|_reason| {}));
            assert_eq!(queue.pending_count(), pending_tasks);
        }
    }

    #[test]
    fn heartbeat_config_without_a_positive_interval_is_ignored() {
        let test = TestHeartbeatManager::new();
        test.manager
            .update_heartbeat_config(&HeartbeatConfig::default());
        test.manager.update_heartbeat_config(&config(0));
        test.manager.update_heartbeat_config(&config(-5));
        assert_eq!(test.manager.state.borrow().server_interval_ms, 0);
    }
}
