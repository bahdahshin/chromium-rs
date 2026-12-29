// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Where the VSync timing of a display comes from.

use chromium_base::time::{TimeDelta, TimeTicks};

/// Called with the timebase and the interval, when they are available.
pub type UpdateVSyncCallback = Box<dyn FnOnce(TimeTicks, TimeDelta)>;

/// A source of VSync timing. Pure virtual in C++, so it is a trait here.
pub trait VSyncProvider {
    /// Gets the time of the most recent refresh and the interval between
    /// refreshes. The callback runs as soon as the data is available. It may
    /// run now, later, or never.
    fn get_vsync_parameters(&self, callback: UpdateVSyncCallback);

    /// Like `get_vsync_parameters`, but returns false if no data is available
    /// now. The out parameters are only set when it returns true.
    fn get_vsync_parameters_if_available(
        &self,
        timebase: &mut TimeTicks,
        interval: &mut TimeDelta,
    ) -> bool;

    /// True if `get_vsync_parameters_if_available` is supported.
    fn support_get_vsync_parameters_if_available(&self) -> bool;

    /// True if the timebase comes from the hardware clock.
    fn is_hw_clock(&self) -> bool;
}

/// A VSync provider with a fixed timebase and interval.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FixedVSyncProvider {
    timebase_: TimeTicks,
    interval_: TimeDelta,
}

impl FixedVSyncProvider {
    pub fn new(timebase: TimeTicks, interval: TimeDelta) -> Self {
        Self {
            timebase_: timebase,
            interval_: interval,
        }
    }
}

impl VSyncProvider for FixedVSyncProvider {
    fn get_vsync_parameters(&self, callback: UpdateVSyncCallback) {
        callback(self.timebase_, self.interval_);
    }

    fn get_vsync_parameters_if_available(
        &self,
        timebase: &mut TimeTicks,
        interval: &mut TimeDelta,
    ) -> bool {
        *timebase = self.timebase_;
        *interval = self.interval_;
        true
    }

    fn support_get_vsync_parameters_if_available(&self) -> bool {
        true
    }

    fn is_hw_clock(&self) -> bool {
        false
    }
}
