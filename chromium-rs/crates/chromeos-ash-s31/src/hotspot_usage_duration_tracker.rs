// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/tether/hotspot_usage_duration_tracker.{h,cc}`.
//!
//! [`HotspotUsageDurationTracker`] records how long users stay connected to Tether
//! hotspots. It is an observer of the active host, which the caller creates.
//!
//! The C++ `UMA_HISTOGRAM_CUSTOM_TIMES` writes to a global histogram. Here the
//! histograms are passed in. The sample is the duration in milliseconds, and the
//! bucket limits of the metric are not applied to the sample, since the histograms
//! of this port store the sample as it is.

use std::cell::Cell;
use std::rc::Rc;

use chromeos_ash_s9::tether::active_host::{
    ActiveHost, ActiveHostChangeInfo, ActiveHostStatus, Observer,
};
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time, TimeDelta};

/// The name of the histogram of the time that users spend connected to a hotspot.
pub const HOTSPOT_USAGE_DURATION_HISTOGRAM: &str = "InstantTethering.HotspotUsageDuration";

/// Minimum value for the usage duration metric. `base::Seconds(kMinDurationSeconds)`.
pub const MIN_DURATION_SECONDS: i64 = 1;

/// Maximum value for the usage duration metric. `base::Hours(kMaxDurationHours)`.
pub const MAX_DURATION_HOURS: i64 = 5;

/// Number of buckets in the metric.
pub const NUM_METRICS_BUCKETS: i32 = 100;

/// `HotspotUsageDurationTracker`: records a metric which tracks the amount of time
/// that users spend connected to Tether hotspots.
pub struct HotspotUsageDurationTracker {
    clock: Rc<dyn Clock>,
    histograms: Histograms,
    // `last_connection_start_`: the start of the connection that is tracked. It is
    // null when no connection is tracked.
    last_connection_start: Cell<Time>,
}

impl HotspotUsageDurationTracker {
    /// The constructor. The tracker observes `active_host` for as long as the
    /// returned `Rc` is alive: the observer list of the active host holds a weak
    /// reference to it, as the C++ `ScopedObservation` unobserves on destruction.
    pub fn new(
        active_host: &ActiveHost<'_>,
        clock: Rc<dyn Clock>,
        histograms: Histograms,
    ) -> Rc<Self> {
        let tracker = Rc::new(Self {
            clock,
            histograms,
            last_connection_start: Cell::new(Time::default()),
        });
        let observer: Rc<dyn Observer> = tracker.clone();
        active_host.add_observer(&observer);
        tracker
    }

    /// `HandleUnexpectedCurrentSession`. A session that is tracked is dropped when
    /// the status changes to something other than disconnected, since that is not
    /// expected.
    fn handle_unexpected_current_session(&self, active_host_status: ActiveHostStatus) {
        // If there is no start timestamp, no session is being tracked.
        if self.last_connection_start.get().is_null() {
            return;
        }

        // It is expected that when a current session ends, the active host's status
        // will change to DISCONNECTED.
        if active_host_status == ActiveHostStatus::Disconnected {
            return;
        }

        // PA_LOG(ERROR): the status changed while a session was being tracked. The
        // session is not recorded.

        // Delete the erroneously started session.
        self.last_connection_start.set(Time::default());
    }
}

impl Observer for HotspotUsageDurationTracker {
    /// `OnActiveHostChanged`.
    fn on_active_host_changed(&self, change_info: &ActiveHostChangeInfo) {
        // Handle the case that a session is being tracked but the active host's
        // status changes unexpectedly.
        self.handle_unexpected_current_session(change_info.new_status);

        match change_info.new_status {
            ActiveHostStatus::Connected => {
                self.last_connection_start.set(self.clock.now());
            }
            ActiveHostStatus::Disconnected => {
                // If `last_connection_start` has not been set, there was no active
                // connection before this status change; thus, there is nothing to do.
                if self.last_connection_start.get().is_null() {
                    return;
                }

                let duration: TimeDelta = self.clock.now() - self.last_connection_start.get();

                // Reset `last_connection_start`; it will be set again the next time
                // that a connection is established.
                self.last_connection_start.set(Time::default());

                // PA_LOG(VERBOSE): the connection to the hotspot has ended.
                self.histograms
                    .record(HOTSPOT_USAGE_DURATION_HISTOGRAM, duration.in_millis());
            }
            ActiveHostStatus::Connecting => {}
        }
    }
}

#[cfg(test)]
mod tests;
