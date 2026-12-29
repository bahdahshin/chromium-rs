// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/nqe/socket_watcher_factory.h` and `.cc`.
//!
//! `SocketWatcherFactory::CreateSocketPerformanceWatcher` makes a
//! `SocketWatcher` (`net/nqe/socket_watcher.h`), which no crate has. The
//! factory's other members are ported.

use std::rc::Rc;

use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use net_socket_s1::socket_performance_watcher_factory::Protocol;

use crate::network_quality_estimator_util::IPHash;

/// `OnUpdatedRTTAvailableCallback`: called with the protocol, the RTT and the
/// host of each new RTT observation.
pub type OnUpdatedRttAvailableCallback = Rc<dyn Fn(Protocol, TimeDelta, Option<IPHash>)>;

/// `ShouldNotifyRTTCallback`: returns true if an RTT observation should be
/// notified at the given time.
pub type ShouldNotifyRttCallback = Rc<dyn Fn(TimeTicks) -> bool>;

/// `SocketWatcherFactory`: makes socket watchers that notify RTT observations.
///
/// `R` is the task runner on which the callbacks run. The C++ type is
/// `scoped_refptr<base::SingleThreadTaskRunner>`, and no crate has that trait.
pub struct SocketWatcherFactory<'a, R> {
    /// The task runner on which the callbacks run.
    pub task_runner: R,
    /// Minimum interval between consecutive notifications.
    pub min_notification_interval: TimeDelta,
    /// True if socket watchers can use the RTT of sockets connected to private
    /// addresses.
    pub allow_rtt_private_address: bool,
    /// Called every time a new RTT observation is available.
    pub updated_rtt_observation_callback: OnUpdatedRttAvailableCallback,
    /// Called by socket watchers to decide whether to notify an RTT observation.
    pub should_notify_rtt_callback: ShouldNotifyRttCallback,
    /// The clock that the factory uses.
    pub tick_clock: &'a dyn Clock,
}

impl<'a, R> SocketWatcherFactory<'a, R> {
    /// Creates a factory. `tick_clock` is always set.
    pub fn new(
        task_runner: R,
        min_notification_interval: TimeDelta,
        updated_rtt_observation_callback: OnUpdatedRttAvailableCallback,
        should_notify_rtt_callback: ShouldNotifyRttCallback,
        tick_clock: &'a dyn Clock,
    ) -> Self {
        Self {
            task_runner,
            min_notification_interval,
            allow_rtt_private_address: false,
            updated_rtt_observation_callback,
            should_notify_rtt_callback,
            tick_clock,
        }
    }

    /// `SetUseLocalHostRequestsForTesting`: sets whether watchers may use the RTT
    /// of sockets connected to private addresses.
    pub fn set_use_local_host_requests_for_testing(&mut self, use_localhost_requests: bool) {
        self.allow_rtt_private_address = use_localhost_requests;
    }

    /// `SetTickClockForTesting`: overrides the clock that the factory uses.
    pub fn set_tick_clock_for_testing(&mut self, tick_clock: &'a dyn Clock) {
        self.tick_clock = tick_clock;
    }
}
