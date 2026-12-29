// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! When and how a frame was presented on a display.

use chromium_base::time::{Clock, TimeDelta, TimeTicks};

/// The flags of `PresentationFeedback::flags`.
pub mod flags {
    /// The presentation was synchronized to VSYNC.
    pub const VSYNC: u32 = 1 << 0;
    /// The timestamp is converted from the hardware clock by the driver.
    pub const HW_CLOCK: u32 = 1 << 1;
    /// The display hardware signalled that it started using the new content.
    pub const HW_COMPLETION: u32 = 1 << 2;
    /// The presentation was zero-copy.
    pub const ZERO_COPY: u32 = 1 << 3;
    /// The presentation failed. The timestamp is the time of the failure.
    pub const FAILURE: u32 = 1 << 4;
}

/// Feedback about one presentation of a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PresentationFeedback {
    /// The time when a buffer begins scan-out. If it is never presented, this
    /// is the time of the failure.
    pub timestamp: TimeTicks,
    /// An estimated interval from the timestamp to the next refresh.
    pub interval: TimeDelta,
    /// A combination of the values in `flags`. It gives the kind of timestamp.
    pub flags: u32,
    /// When the buffer sent for presentation came back for reuse. Zero if
    /// unavailable.
    pub available_timestamp: TimeTicks,
    /// When the GPU finished all drawing on the primary plane.
    pub ready_timestamp: TimeTicks,
    /// When the primary plane was latched by the system compositor.
    pub latch_timestamp: TimeTicks,
    /// When the write operations completed.
    pub writes_done_timestamp: TimeTicks,
    /// Identifies the frame swap in tracing. Only set for feedback that comes
    /// from the display.
    pub display_trace_id: Option<i64>,
}

impl PresentationFeedback {
    pub fn new(timestamp: TimeTicks, interval: TimeDelta, flags: u32) -> Self {
        Self {
            timestamp,
            interval,
            flags,
            available_timestamp: TimeTicks::from_origin(TimeDelta::from_micros(0)),
            ready_timestamp: TimeTicks::from_origin(TimeDelta::from_micros(0)),
            latch_timestamp: TimeTicks::from_origin(TimeDelta::from_micros(0)),
            writes_done_timestamp: TimeTicks::from_origin(TimeDelta::from_micros(0)),
            display_trace_id: None,
        }
    }

    /// A failed presentation at the time `clock` reports. The C++ reads the
    /// process clock, which is passed in here.
    pub fn failure(clock: &dyn Clock) -> Self {
        Self::new(clock.now_ticks(), TimeDelta::default(), flags::FAILURE)
    }

    /// True if the failure flag is set.
    pub fn failed(&self) -> bool {
        self.flags & flags::FAILURE != 0
    }
}
