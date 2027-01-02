// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/zombie_host_detector.{h,cc}`.
//!
//! The C++ reads the connection type from `net::NetworkChangeNotifier` and the
//! time from `base::TimeTicks::Now()`. The port takes the connection type as a
//! function, which the caller passes as `NetworkChangeNotifier::get_connection_type`,
//! and it reads the time from the `TaskQueue` that runs the check timer.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use net_base_s5::network_change_notifier::ConnectionType;
use remoting_signaling_4::signaling_tracker::SignalingTracker;

use crate::heartbeat_sender::Observer as HeartbeatObserver;

/// `ZombieHostDetector::kZombieStateDetectionInterval`.
pub const ZOMBIE_STATE_DETECTION_INTERVAL: TimeDelta = TimeDelta::from_minutes(5);
/// `ZombieHostDetector::kMaxHeartbeatInterval`.
pub const MAX_HEARTBEAT_INTERVAL: TimeDelta = TimeDelta::from_minutes(15);
/// `ZombieHostDetector::kMaxSignalingActiveInterval`.
pub const MAX_SIGNALING_ACTIVE_INTERVAL: TimeDelta = TimeDelta::from_minutes(1);

/// Returns the connection type, as `NetworkChangeNotifier::GetConnectionType`.
pub type ConnectionTypeGetter = Box<dyn Fn() -> ConnectionType>;

/// The state that the detector and its timer share.
struct DetectorState {
    queue: TaskQueue,
    connection_type: ConnectionTypeGetter,
    on_zombie_state_detected: Option<Box<dyn FnOnce()>>,
    /// The pending check, which repeats every `ZOMBIE_STATE_DETECTION_INTERVAL`.
    check_timer: Option<TaskId>,
    /// `check_zombie_state_timer_.desired_run_time()`.
    desired_run_time: TimeTicks,
    /// `last_heartbeat_time_`. A null value means that there was none.
    last_heartbeat_time: TimeTicks,
    /// `last_signaling_active_time_`. A null value means that there was none.
    last_signaling_active_time: TimeTicks,
    previously_offline: bool,
}

/// `IsMaxDurationExceeded`: true if the event happened more than `max_duration`
/// ago. A null event time is never exceeded.
fn is_max_duration_exceeded(
    now: TimeTicks,
    event_time: TimeTicks,
    max_duration: TimeDelta,
) -> bool {
    if event_time.is_null() {
        return false;
    }
    let event_duration = now - event_time;
    event_duration > max_duration
}

/// `ZombieHostDetector`: detects that the host is a zombie, that is, that it
/// neither sends heartbeats nor has signaling activity for too long while it
/// has a network connection.
pub struct ZombieHostDetector {
    state: Rc<RefCell<DetectorState>>,
}

impl ZombieHostDetector {
    /// `ZombieHostDetector(base::OnceClosure)`. The check timer runs on
    /// `queue`, and `connection_type` gives the current connection type.
    pub fn new(
        queue: TaskQueue,
        connection_type: ConnectionTypeGetter,
        on_zombie_state_detected: Box<dyn FnOnce()>,
    ) -> Self {
        Self {
            state: Rc::new(RefCell::new(DetectorState {
                queue,
                connection_type,
                on_zombie_state_detected: Some(on_zombie_state_detected),
                check_timer: None,
                desired_run_time: TimeTicks::default(),
                last_heartbeat_time: TimeTicks::default(),
                last_signaling_active_time: TimeTicks::default(),
                previously_offline: false,
            })),
        }
    }

    /// `Start`: starts monitoring the zombie state.
    pub fn start(&self) {
        start_timer(&self.state);
    }

    /// `GetNextDetectionTime`: the time of the next check, or a null time when
    /// the detector is not started.
    pub fn get_next_detection_time(&self) -> TimeTicks {
        self.state.borrow().desired_run_time
    }

    /// `OnHeartbeatSent`: records the time of a heartbeat.
    pub fn on_heartbeat_sent(&self) {
        let now = self.now();
        self.state.borrow_mut().last_heartbeat_time = now;
    }

    /// `OnSignalingActive`: records the time of signaling activity.
    pub fn on_signaling_active(&self) {
        let now = self.now();
        self.state.borrow_mut().last_signaling_active_time = now;
    }

    fn now(&self) -> TimeTicks {
        let queue = self.state.borrow().queue.clone();
        queue.now_ticks()
    }
}

impl Drop for ZombieHostDetector {
    /// `~ZombieHostDetector`: the timer stops with the detector.
    fn drop(&mut self) {
        stop_timer(&self.state);
    }
}

impl HeartbeatObserver for ZombieHostDetector {
    fn on_heartbeat_sent(&mut self) {
        ZombieHostDetector::on_heartbeat_sent(self);
    }
}

impl SignalingTracker for ZombieHostDetector {
    fn on_signaling_active(&mut self) {
        ZombieHostDetector::on_signaling_active(self);
    }
}

/// Posts the next check `ZOMBIE_STATE_DETECTION_INTERVAL` from now. Starting
/// the timer replaces a pending check.
fn start_timer(state: &Rc<RefCell<DetectorState>>) {
    stop_timer(state);
    let (queue, now) = {
        let s = state.borrow();
        (s.queue.clone(), s.queue.now_ticks())
    };
    let weak: Weak<RefCell<DetectorState>> = Rc::downgrade(state);
    let id = queue.post_delayed(ZOMBIE_STATE_DETECTION_INTERVAL, move || {
        // The timer repeats until a zombie is detected, which stops it.
        if let Some(state) = weak.upgrade() {
            if check_zombie_state(&state) {
                start_timer(&state);
            }
        }
    });
    let mut s = state.borrow_mut();
    s.check_timer = Some(id);
    s.desired_run_time = now + ZOMBIE_STATE_DETECTION_INTERVAL;
}

/// Stops the check timer, if it is pending.
fn stop_timer(state: &Rc<RefCell<DetectorState>>) {
    let (queue, id) = {
        let mut s = state.borrow_mut();
        (s.queue.clone(), s.check_timer.take())
    };
    if let Some(id) = id {
        queue.cancel(id);
    }
}

/// `CheckZombieState`. Returns true if the check timer should run again.
fn check_zombie_state(state: &Rc<RefCell<DetectorState>>) -> bool {
    let connection_type = {
        let s = state.borrow();
        (s.connection_type)()
    };
    if connection_type == ConnectionType::None {
        // The host shouldn't be considered in zombie state if it has no
        // connection.
        state.borrow_mut().previously_offline = true;
        return true;
    }

    let now = state.borrow().queue.now_ticks();
    let previously_offline = std::mem::replace(&mut state.borrow_mut().previously_offline, false);
    if previously_offline {
        // If the host was previously offline, heartbeat/signaling might not have
        // happened at this point due to backoff. Reset them to |now| to allow
        // them to come through. Don't reset if they are null, which happens when
        // the first heartbeat/signaling attempt has not succeeded yet.
        let mut s = state.borrow_mut();
        if !s.last_heartbeat_time.is_null() {
            s.last_heartbeat_time = now;
        }
        if !s.last_signaling_active_time.is_null() {
            s.last_signaling_active_time = now;
        }
        return true;
    }

    let (heartbeat_exceeded, signaling_exceeded) = {
        let s = state.borrow();
        (
            is_max_duration_exceeded(now, s.last_heartbeat_time, MAX_HEARTBEAT_INTERVAL),
            is_max_duration_exceeded(
                now,
                s.last_signaling_active_time,
                MAX_SIGNALING_ACTIVE_INTERVAL,
            ),
        )
    };
    if heartbeat_exceeded || signaling_exceeded {
        stop_timer(state);
        let on_zombie = state.borrow_mut().on_zombie_state_detected.take();
        if let Some(on_zombie) = on_zombie {
            on_zombie();
        }
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use chromium_base::task::TaskQueue;
    use chromium_base::time::{Clock, TimeDelta};
    use net_base_s5::network_change_notifier::ConnectionType;

    use super::ZombieHostDetector;
    use super::{
        MAX_HEARTBEAT_INTERVAL, MAX_SIGNALING_ACTIVE_INTERVAL, ZOMBIE_STATE_DETECTION_INTERVAL,
    };

    const FAST_FORWARD_DELTA: TimeDelta = TimeDelta::from_secs(1);

    /// The test fixture: a detector with a connection type that the test sets,
    /// and a callback that counts the zombie detections.
    struct Fixture {
        queue: TaskQueue,
        connection: Rc<Cell<ConnectionType>>,
        zombie_calls: Rc<Cell<u32>>,
        detector: ZombieHostDetector,
    }

    impl Fixture {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let connection = Rc::new(Cell::new(ConnectionType::Ethernet));
            let zombie_calls = Rc::new(Cell::new(0));
            let connection_for_detector = Rc::clone(&connection);
            let zombies = Rc::clone(&zombie_calls);
            let detector = ZombieHostDetector::new(
                queue.clone(),
                Box::new(move || connection_for_detector.get()),
                Box::new(move || zombies.set(zombies.get() + 1)),
            );
            detector.start();
            Self {
                queue,
                connection,
                zombie_calls,
                detector,
            }
        }

        /// The time until the next check, from now.
        fn next_detection_duration_since_now(&self) -> TimeDelta {
            self.detector.get_next_detection_time() - self.queue.now_ticks()
        }

        /// Fast forwards in steps of `interval`, and runs `on_fast_forward` after
        /// each step, until the zombie callback has run.
        fn fast_forward_until_zombie_state_detected(
            &self,
            interval: TimeDelta,
            on_fast_forward: impl Fn(&ZombieHostDetector),
        ) {
            for _ in 0..100_000 {
                if self.zombie_calls.get() > 0 {
                    return;
                }
                self.queue.fast_forward_by(interval);
                on_fast_forward(&self.detector);
            }
            panic!("no zombie state detected");
        }
    }

    /// `NoEvent_Noop`: with no events the detector still checks, but reports
    /// nothing in the first hour, since there is no heartbeat to compare.
    #[test]
    fn no_event_noop() {
        let f = Fixture::new();
        f.queue.fast_forward_by(TimeDelta::from_hours(1));
        assert_eq!(f.zombie_calls.get(), 0);
    }

    /// `AllEventsAreCurrent_Noop`: events that are recent enough do not report
    /// a zombie.
    #[test]
    fn all_events_are_current_noop() {
        let f = Fixture::new();
        // Fast forward to 5s before detection.
        f.queue
            .fast_forward_by(f.next_detection_duration_since_now() - TimeDelta::from_secs(5));
        f.detector.on_heartbeat_sent();
        f.detector.on_signaling_active();
        f.queue.fast_forward_by(TimeDelta::from_secs(6));
        assert_eq!(f.zombie_calls.get(), 0);
    }

    /// `HeartbeatNotCurrent_CallbackCalled`: only signaling activity is
    /// reported, so the zombie callback runs.
    #[test]
    fn heartbeat_not_current_callback_called() {
        let f = Fixture::new();
        f.detector.on_heartbeat_sent();
        f.detector.on_signaling_active();
        f.fast_forward_until_zombie_state_detected(
            MAX_SIGNALING_ACTIVE_INTERVAL - FAST_FORWARD_DELTA,
            |d| d.on_signaling_active(),
        );
        assert_eq!(f.zombie_calls.get(), 1);
    }

    /// `SignalingNotCurrent_CallbackCalled`: only heartbeats are reported, so
    /// the zombie callback runs.
    #[test]
    fn signaling_not_current_callback_called() {
        let f = Fixture::new();
        f.detector.on_heartbeat_sent();
        f.detector.on_signaling_active();
        f.fast_forward_until_zombie_state_detected(
            MAX_HEARTBEAT_INTERVAL - FAST_FORWARD_DELTA,
            |d| d.on_heartbeat_sent(),
        );
        assert_eq!(f.zombie_calls.get(), 1);
    }

    /// `NeitherIsCurrent_CallbackCalled`: with no new events, the callback runs
    /// once, and the check stops.
    #[test]
    fn neither_is_current_callback_called() {
        let f = Fixture::new();
        f.detector.on_heartbeat_sent();
        f.detector.on_signaling_active();
        f.queue.fast_forward_by(TimeDelta::from_hours(1));
        assert_eq!(f.zombie_calls.get(), 1);
    }

    /// `NeitherIsCurrentWhileNoConnection_Noop`: without a connection the host
    /// is not a zombie.
    #[test]
    fn neither_is_current_while_no_connection_noop() {
        let f = Fixture::new();
        f.detector.on_heartbeat_sent();
        f.detector.on_signaling_active();
        f.connection.set(ConnectionType::None);
        f.queue.fast_forward_by(TimeDelta::from_hours(1));
        assert_eq!(f.zombie_calls.get(), 0);
    }

    /// `NoEventAfterComingBackOnline_Noop`: without events before the outage,
    /// coming back online does not report a zombie.
    #[test]
    fn no_event_after_coming_back_online_noop() {
        let f = Fixture::new();
        f.connection.set(ConnectionType::None);
        f.queue.fast_forward_by(TimeDelta::from_hours(1));
        f.connection.set(ConnectionType::Ethernet);
        f.queue
            .fast_forward_by(f.next_detection_duration_since_now() + FAST_FORWARD_DELTA);
        f.queue.fast_forward_by(TimeDelta::from_hours(1));
        assert_eq!(f.zombie_calls.get(), 0);
    }

    /// `NeitherIsCurrentWhenJustComeBackOnline_Noop`: the events are reset when
    /// the host comes back online, so no zombie is reported at the next check.
    #[test]
    fn neither_is_current_when_just_come_back_online_noop() {
        let f = Fixture::new();
        f.detector.on_heartbeat_sent();
        f.detector.on_signaling_active();
        f.connection.set(ConnectionType::None);
        f.queue.fast_forward_by(TimeDelta::from_hours(1));
        f.connection.set(ConnectionType::Ethernet);
        f.queue
            .fast_forward_by(f.next_detection_duration_since_now() + FAST_FORWARD_DELTA);
        assert_eq!(f.zombie_calls.get(), 0);
    }

    /// `NotCurrentAfterComingBackOnline_CallbackCalled`: the events recorded
    /// before the outage are reset at the first check after coming back online,
    /// and then they expire again.
    #[test]
    fn not_current_after_coming_back_online_callback_called() {
        let f = Fixture::new();
        f.detector.on_heartbeat_sent();
        f.detector.on_signaling_active();
        f.connection.set(ConnectionType::None);
        f.queue.fast_forward_by(TimeDelta::from_hours(1));
        f.connection.set(ConnectionType::Ethernet);
        f.queue
            .fast_forward_by(f.next_detection_duration_since_now() + FAST_FORWARD_DELTA);
        assert_eq!(f.zombie_calls.get(), 0);
        f.fast_forward_until_zombie_state_detected(
            MAX_HEARTBEAT_INTERVAL - FAST_FORWARD_DELTA,
            |_| {},
        );
        assert_eq!(f.zombie_calls.get(), 1);
    }

    /// The check interval is the detection interval from the start.
    #[test]
    fn next_detection_time_is_one_interval_after_start() {
        let f = Fixture::new();
        assert_eq!(
            f.next_detection_duration_since_now(),
            ZOMBIE_STATE_DETECTION_INTERVAL
        );
    }
}
