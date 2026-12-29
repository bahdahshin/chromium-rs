// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/websocket_throttler.{h,cc}`.
//!
//! The C++ `base::RepeatingTimer` is not in this crate. The caller runs
//! [`WebSocketThrottler::on_timer`] every [`THROTTLING_PERIOD`] while
//! [`WebSocketThrottler::throttling_period_timer_is_running`] is true. The
//! C++ code starts the timer in `IssuePendingConnectionTracker`, and stops it
//! in `OnTimer` once no process is tracked.
//!
//! The random numbers of `CalculateDelay` are passed in, as a
//! `chromium_base::token::Random`, instead of the global `base::RandIntInclusive`.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::time::TimeDelta;
use chromium_base::token::Random;
use services_network_s3::originating_process_id::OriginatingProcessId;
use services_network_s3::renderer_process_id::RendererProcessId;

/// The period of the timer that rolls the counters: `base::Minutes(2)`.
pub const THROTTLING_PERIOD: TimeDelta = TimeDelta::from_minutes(2);

/// `kMaxPendingWebSocketConnections`.
const MAX_PENDING_WEB_SOCKET_CONNECTIONS: i64 = 255;

/// The counters of one renderer process. They are shared with the pending
/// connections through a weak pointer, as the C++ `WeakPtr` is.
#[derive(Debug, Default)]
struct ThrottlerState {
    /// The current number of pending connections.
    num_pending_connections: i64,
    /// The number of handshakes that succeeded in the current and previous
    /// time period.
    num_current_succeeded_connections: i64,
    num_previous_succeeded_connections: i64,
    /// The number of handshakes that failed in the current and previous time
    /// period.
    num_current_failed_connections: i64,
    num_previous_failed_connections: i64,
}

/// `network::WebSocketPerProcessThrottler::PendingConnection`.
///
/// Dropping a connection whose `on_complete_handshake` has not been called
/// counts as a handshake failure, including going away during the handshake.
#[derive(Debug)]
pub struct PendingConnection {
    throttler: Option<Weak<RefCell<ThrottlerState>>>,
}

impl PendingConnection {
    /// `PendingConnection(base::WeakPtr<...> throttler)`. The throttler must
    /// be alive; if it is not, the connection is not counted.
    fn new(throttler: Weak<RefCell<ThrottlerState>>) -> Self {
        let Some(state) = throttler.upgrade() else {
            debug_assert!(false, "PendingConnection needs a live throttler");
            return Self { throttler: None };
        };
        state.borrow_mut().num_pending_connections += 1;
        Self {
            throttler: Some(throttler),
        }
    }

    /// `OnCompleteHandshake()`: the handshake finished successfully.
    pub fn on_complete_handshake(&mut self) {
        let Some(throttler) = self.throttler.take() else {
            debug_assert!(false, "OnCompleteHandshake called twice");
            return;
        };
        if let Some(state) = throttler.upgrade() {
            let mut state = state.borrow_mut();
            state.num_pending_connections -= 1;
            state.num_current_succeeded_connections += 1;
        }
    }
}

impl Drop for PendingConnection {
    /// `~PendingConnection()`: a connection that did not complete its handshake
    /// is a failure.
    fn drop(&mut self) {
        let Some(throttler) = self.throttler.take() else {
            return;
        };
        if let Some(state) = throttler.upgrade() {
            let mut state = state.borrow_mut();
            state.num_pending_connections -= 1;
            state.num_current_failed_connections += 1;
        }
    }
}

/// `network::WebSocketPerProcessThrottler`.
#[derive(Debug, Default)]
pub struct WebSocketPerProcessThrottler {
    state: Rc<RefCell<ThrottlerState>>,
}

impl WebSocketPerProcessThrottler {
    /// `WebSocketPerProcessThrottler()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `HasTooManyPendingConnections()`: whether there are too many pending
    /// connections.
    pub fn has_too_many_pending_connections(&self) -> bool {
        self.state.borrow().num_pending_connections >= MAX_PENDING_WEB_SOCKET_CONNECTIONS
    }

    /// `CalculateDelay()`: the delay that throttles opening connections.
    pub fn calculate_delay(&self, random: &dyn Random) -> TimeDelta {
        let state = self.state.borrow();
        let f = state
            .num_previous_failed_connections
            .saturating_add(state.num_current_failed_connections);
        let s = state
            .num_previous_succeeded_connections
            .saturating_add(state.num_current_succeeded_connections);
        let p = state.num_pending_connections;
        // The C++ shift is an `int` shift, and the product fits in an `int`,
        // so the arithmetic here in `i64` gives the same value.
        let exponent = p.saturating_add(f / (s + 1)).min(16);
        let base = i64::from(random.int_in(1000, 5000));
        TimeDelta::from_millis(base * (1_i64 << exponent) / 65536)
    }

    /// `IssuePendingConnectionTracker()`.
    pub fn issue_pending_connection_tracker(&self) -> PendingConnection {
        PendingConnection::new(Rc::downgrade(&self.state))
    }

    /// `IsClean()`: whether the state can be dropped without changing
    /// anything. Like the C++, it checks `num_previous_succeeded_connections_`
    /// twice and never `num_previous_failed_connections_`.
    pub fn is_clean(&self) -> bool {
        let state = self.state.borrow();
        state.num_pending_connections == 0
            && state.num_current_succeeded_connections == 0
            && state.num_previous_succeeded_connections == 0
            && state.num_current_failed_connections == 0
            && state.num_previous_succeeded_connections == 0
    }

    /// `Roll()`: copies the current counters to the previous period, and
    /// zeroes the current ones.
    pub fn roll(&self) {
        let mut state = self.state.borrow_mut();
        state.num_previous_succeeded_connections = state.num_current_succeeded_connections;
        state.num_previous_failed_connections = state.num_current_failed_connections;
        state.num_current_succeeded_connections = 0;
        state.num_current_failed_connections = 0;
    }

    /// `num_pending_connections()`.
    pub fn num_pending_connections(&self) -> i64 {
        self.state.borrow().num_pending_connections
    }

    /// `num_current_succeeded_connections()`.
    pub fn num_current_succeeded_connections(&self) -> i64 {
        self.state.borrow().num_current_succeeded_connections
    }

    /// `num_previous_succeeded_connections()`.
    pub fn num_previous_succeeded_connections(&self) -> i64 {
        self.state.borrow().num_previous_succeeded_connections
    }

    /// `num_current_failed_connections()`.
    pub fn num_current_failed_connections(&self) -> i64 {
        self.state.borrow().num_current_failed_connections
    }

    /// `num_previous_failed_connections()`.
    pub fn num_previous_failed_connections(&self) -> i64 {
        self.state.borrow().num_previous_failed_connections
    }
}

/// `network::WebSocketThrottler`.
#[derive(Debug, Default)]
pub struct WebSocketThrottler {
    per_process_throttlers: BTreeMap<RendererProcessId, WebSocketPerProcessThrottler>,
    throttling_period_timer_running: bool,
}

impl WebSocketThrottler {
    /// `WebSocketThrottler()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `HasTooManyPendingConnections(process_id)`. The browser process is
    /// never throttled.
    pub fn has_too_many_pending_connections(&self, process_id: &OriginatingProcessId) -> bool {
        if process_id.is_browser() {
            return false;
        }
        match self
            .per_process_throttlers
            .get(process_id.renderer_process_id())
        {
            Some(throttler) => throttler.has_too_many_pending_connections(),
            None => false,
        }
    }

    /// `CalculateDelay(process_id)`.
    pub fn calculate_delay(
        &self,
        process_id: &OriginatingProcessId,
        random: &dyn Random,
    ) -> TimeDelta {
        if process_id.is_browser() {
            return TimeDelta::default();
        }
        match self
            .per_process_throttlers
            .get(process_id.renderer_process_id())
        {
            Some(throttler) => throttler.calculate_delay(random),
            None => TimeDelta::default(),
        }
    }

    /// `IssuePendingConnectionTracker(process_id)`. Returns `None` for the
    /// browser process, which is not throttled.
    ///
    /// Starts the period timer if it is not running. The caller runs
    /// [`WebSocketThrottler::on_timer`] every [`THROTTLING_PERIOD`].
    pub fn issue_pending_connection_tracker(
        &mut self,
        process_id: &OriginatingProcessId,
    ) -> Option<PendingConnection> {
        if process_id.is_browser() {
            // The browser process is not throttled.
            return None;
        }
        let throttler = self
            .per_process_throttlers
            .entry(*process_id.renderer_process_id())
            .or_default();
        self.throttling_period_timer_running = true;
        Some(throttler.issue_pending_connection_tracker())
    }

    /// `GetSizeForTesting()`: the number of processes that are tracked.
    pub fn get_size_for_testing(&self) -> usize {
        self.per_process_throttlers.len()
    }

    /// Whether the period timer is running. See the module documentation.
    pub fn throttling_period_timer_is_running(&self) -> bool {
        self.throttling_period_timer_running
    }

    /// `OnTimer()`: rolls every process, drops the ones that are clean, and
    /// stops the timer when none is left.
    pub fn on_timer(&mut self) {
        self.per_process_throttlers.retain(|_, throttler| {
            throttler.roll();
            !throttler.is_clean()
        });
        if self.per_process_throttlers.is_empty() {
            self.throttling_period_timer_running = false;
        }
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use chromium_base::token::SystemRandom;

    /// The counters of a per-process throttler, in the order of the C++ getters:
    /// pending, current succeeded, previous succeeded, current failed, previous
    /// failed.
    fn counters(throttler: &WebSocketPerProcessThrottler) -> [i64; 5] {
        [
            throttler.num_pending_connections(),
            throttler.num_current_succeeded_connections(),
            throttler.num_previous_succeeded_connections(),
            throttler.num_current_failed_connections(),
            throttler.num_previous_failed_connections(),
        ]
    }

    fn renderer(id: i32) -> OriginatingProcessId {
        OriginatingProcessId::renderer(RendererProcessId::from_unsafe_value(id))
    }

    #[test]
    fn initial_state() {
        let throttler = WebSocketPerProcessThrottler::new();
        assert!(!throttler.has_too_many_pending_connections());
        assert_eq!([0, 0, 0, 0, 0], counters(&throttler));
        assert_eq!(
            TimeDelta::default(),
            throttler.calculate_delay(&SystemRandom)
        );
    }

    #[test]
    fn pending() {
        let throttler = WebSocketPerProcessThrottler::new();
        let _tracker = throttler.issue_pending_connection_tracker();
        assert!(!throttler.has_too_many_pending_connections());
        assert_eq!([1, 0, 0, 0, 0], counters(&throttler));
        assert_eq!(
            TimeDelta::default(),
            throttler.calculate_delay(&SystemRandom)
        );
    }

    #[test]
    fn complete() {
        let throttler = WebSocketPerProcessThrottler::new();
        {
            let mut tracker = throttler.issue_pending_connection_tracker();
            assert!(!throttler.has_too_many_pending_connections());
            assert_eq!([1, 0, 0, 0, 0], counters(&throttler));
            assert_eq!(
                TimeDelta::default(),
                throttler.calculate_delay(&SystemRandom)
            );
            tracker.on_complete_handshake();
            assert!(!throttler.has_too_many_pending_connections());
            assert_eq!([0, 1, 0, 0, 0], counters(&throttler));
            assert_eq!(
                TimeDelta::default(),
                throttler.calculate_delay(&SystemRandom)
            );
            // Dropping |tracker| here.
        }
        assert!(!throttler.has_too_many_pending_connections());
        assert_eq!([0, 1, 0, 0, 0], counters(&throttler));
        assert_eq!(
            TimeDelta::default(),
            throttler.calculate_delay(&SystemRandom)
        );
    }

    #[test]
    fn failed() {
        let throttler = WebSocketPerProcessThrottler::new();
        {
            let _tracker = throttler.issue_pending_connection_tracker();
            assert!(!throttler.has_too_many_pending_connections());
            assert_eq!([1, 0, 0, 0, 0], counters(&throttler));
            assert_eq!(
                TimeDelta::default(),
                throttler.calculate_delay(&SystemRandom)
            );
            // Dropping |_tracker| here.
        }
        assert!(!throttler.has_too_many_pending_connections());
        assert_eq!([0, 0, 0, 1, 0], counters(&throttler));
        assert_eq!(
            TimeDelta::default(),
            throttler.calculate_delay(&SystemRandom)
        );
    }

    #[test]
    fn too_many_pending_connections() {
        let limit = 255;
        let throttler = WebSocketPerProcessThrottler::new();
        let mut trackers = Vec::new();
        for _ in 0..limit - 1 {
            assert!(!throttler.has_too_many_pending_connections());
            trackers.push(throttler.issue_pending_connection_tracker());
        }
        assert!(!throttler.has_too_many_pending_connections());
        trackers.push(throttler.issue_pending_connection_tracker());
        assert!(throttler.has_too_many_pending_connections());
    }

    #[test]
    fn completed_connections_dont_count() {
        let limit = 255;
        let throttler = WebSocketPerProcessThrottler::new();
        for _ in 0..limit * 3 {
            assert!(!throttler.has_too_many_pending_connections());
            let mut tracker = throttler.issue_pending_connection_tracker();
            tracker.on_complete_handshake();
        }
        assert!(!throttler.has_too_many_pending_connections());
    }

    #[test]
    fn failed_connections_dont_count() {
        let limit = 255;
        let throttler = WebSocketPerProcessThrottler::new();
        for _ in 0..limit * 3 {
            assert!(!throttler.has_too_many_pending_connections());
            let _tracker = throttler.issue_pending_connection_tracker();
        }
        assert!(!throttler.has_too_many_pending_connections());
    }

    #[test]
    fn roll() {
        let throttler = WebSocketPerProcessThrottler::new();
        for _ in 0..2 {
            throttler
                .issue_pending_connection_tracker()
                .on_complete_handshake();
        }
        for _ in 0..3 {
            let _tracker = throttler.issue_pending_connection_tracker();
        }
        assert_eq!([0, 2, 0, 3, 0], counters(&throttler));
        throttler.roll();
        assert_eq!([0, 0, 2, 0, 3], counters(&throttler));
        throttler.roll();
        assert_eq!([0, 0, 0, 0, 0], counters(&throttler));
    }

    #[test]
    fn calculate_delay_3_pending() {
        let throttler = WebSocketPerProcessThrottler::new();
        let mut trackers = Vec::new();
        for _ in 0..3 {
            trackers.push(throttler.issue_pending_connection_tracker());
        }
        assert_eq!([3, 0, 0, 0, 0], counters(&throttler));
        assert_eq!(
            TimeDelta::default(),
            throttler.calculate_delay(&SystemRandom)
        );
    }

    #[test]
    fn calculate_delay_7_pending() {
        let throttler = WebSocketPerProcessThrottler::new();
        let mut trackers = Vec::new();
        for _ in 0..7 {
            trackers.push(throttler.issue_pending_connection_tracker());
        }
        assert_eq!([7, 0, 0, 0, 0], counters(&throttler));
        assert!(TimeDelta::default() < throttler.calculate_delay(&SystemRandom));
    }

    #[test]
    fn calculate_delay_16_pending() {
        let throttler = WebSocketPerProcessThrottler::new();
        let mut trackers = Vec::new();
        for _ in 0..16 {
            trackers.push(throttler.issue_pending_connection_tracker());
        }
        assert_eq!([16, 0, 0, 0, 0], counters(&throttler));
        assert!(TimeDelta::from_millis(1000) <= throttler.calculate_delay(&SystemRandom));
        assert!(throttler.calculate_delay(&SystemRandom) <= TimeDelta::from_millis(5000));
    }

    #[test]
    fn calculate_delay_3_failure() {
        let throttler = WebSocketPerProcessThrottler::new();
        for _ in 0..3 {
            let _tracker = throttler.issue_pending_connection_tracker();
        }
        assert_eq!([0, 0, 0, 3, 0], counters(&throttler));
        assert_eq!(
            TimeDelta::default(),
            throttler.calculate_delay(&SystemRandom)
        );
    }

    #[test]
    fn calculate_delay_7_failure() {
        let throttler = WebSocketPerProcessThrottler::new();
        for _ in 0..7 {
            let _tracker = throttler.issue_pending_connection_tracker();
        }
        assert_eq!([0, 0, 0, 7, 0], counters(&throttler));
        assert!(TimeDelta::default() < throttler.calculate_delay(&SystemRandom));
    }

    #[test]
    fn calculate_delay_16_failure() {
        let throttler = WebSocketPerProcessThrottler::new();
        for _ in 0..16 {
            let _tracker = throttler.issue_pending_connection_tracker();
        }
        assert_eq!([0, 0, 0, 16, 0], counters(&throttler));
        assert!(TimeDelta::from_millis(1000) <= throttler.calculate_delay(&SystemRandom));
        assert!(throttler.calculate_delay(&SystemRandom) <= TimeDelta::from_millis(5000));
    }

    #[test]
    fn move_tracker() {
        let throttler = WebSocketPerProcessThrottler::new();
        let holder = {
            let tracker = throttler.issue_pending_connection_tracker();
            assert_eq!([1, 0, 0, 0, 0], counters(&throttler));
            let tracker2 = tracker;
            let tracker3 = tracker2;
            assert_eq!([1, 0, 0, 0, 0], counters(&throttler));
            Some(tracker3)
        };
        assert_eq!([1, 0, 0, 0, 0], counters(&throttler));
        let mut tracker_holder = holder;
        assert!(tracker_holder.is_some());
        assert_eq!([1, 0, 0, 0, 0], counters(&throttler));
        // Destroying the holder's connection counts as a failure.
        tracker_holder = None;
        assert_eq!([0, 0, 0, 1, 0], counters(&throttler));
        assert!(tracker_holder.is_none());
    }

    #[test]
    fn throttler_initial_state() {
        let throttler = WebSocketThrottler::new();
        assert_eq!(0, throttler.get_size_for_testing());
    }

    #[test]
    fn throttler_too_many_pending_connections() {
        let process1 = renderer(1);
        let process2 = renderer(2);
        let limit = 255;
        let mut throttler = WebSocketThrottler::new();
        let mut trackers = Vec::new();
        for _ in 0..limit - 1 {
            assert!(!throttler.has_too_many_pending_connections(&process1));
            assert!(!throttler.has_too_many_pending_connections(&process2));
            trackers.extend(throttler.issue_pending_connection_tracker(&process1));
            trackers.extend(throttler.issue_pending_connection_tracker(&process2));
        }
        assert_eq!(2, throttler.get_size_for_testing());
        assert!(!throttler.has_too_many_pending_connections(&process1));
        assert!(!throttler.has_too_many_pending_connections(&process2));
        trackers.extend(throttler.issue_pending_connection_tracker(&process1));
        assert!(throttler.has_too_many_pending_connections(&process1));
        assert!(!throttler.has_too_many_pending_connections(&process2));
        trackers.extend(throttler.issue_pending_connection_tracker(&process2));
        assert!(throttler.has_too_many_pending_connections(&process1));
        assert!(throttler.has_too_many_pending_connections(&process2));
    }

    #[test]
    fn browser_process_not_throttled() {
        let mut throttler = WebSocketThrottler::new();
        let browser = OriginatingProcessId::browser();
        assert!(!throttler.has_too_many_pending_connections(&browser));
        assert!(throttler
            .issue_pending_connection_tracker(&browser)
            .is_none());
        assert_eq!(
            TimeDelta::default(),
            throttler.calculate_delay(&browser, &SystemRandom)
        );
    }

    #[test]
    fn timer_runs_while_tracked_and_stops_when_clean() {
        let process = renderer(7);
        let mut throttler = WebSocketThrottler::new();
        assert!(!throttler.throttling_period_timer_is_running());
        let tracker = throttler.issue_pending_connection_tracker(&process);
        assert!(throttler.throttling_period_timer_is_running());
        drop(tracker);
        // The failure is rolled into the previous period. C++ IsClean() does not
        // look at the previous failures, so the process is dropped at once.
        throttler.on_timer();
        assert_eq!(0, throttler.get_size_for_testing());
        assert!(!throttler.throttling_period_timer_is_running());
    }
}
