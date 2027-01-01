// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/capture/content/smooth_event_sampler.{h,cc}`.

use crate::time_ext::TimeDeltaExt;
use chromium_base::time::{TimeDelta, TimeTicks};

/// Filters a sequence of events to achieve a target frequency.
#[derive(Debug)]
pub struct SmoothEventSampler {
    min_capture_period: TimeDelta,
    token_bucket_capacity: TimeDelta,
    current_event: TimeTicks,
    last_sample: TimeTicks,
    token_bucket: TimeDelta,
}

impl SmoothEventSampler {
    /// Creates a sampler. `min_capture_period` must be positive.
    pub fn new(min_capture_period: TimeDelta) -> Self {
        let mut sampler = Self {
            min_capture_period: TimeDelta::ZERO,
            token_bucket_capacity: TimeDelta::ZERO,
            current_event: TimeTicks::default(),
            last_sample: TimeTicks::default(),
            token_bucket: TimeDelta::MAX,
        };
        sampler.set_min_capture_period(min_capture_period);
        sampler
    }

    /// The minimum capture period.
    pub fn min_capture_period(&self) -> TimeDelta {
        self.min_capture_period
    }

    /// Sets the minimum capture period. The state of the sampler is kept, so
    /// that sampling continues smoothly. `period` must be positive.
    pub fn set_min_capture_period(&mut self, period: TimeDelta) {
        debug_assert!(period > TimeDelta::ZERO);
        if period == self.min_capture_period {
            return;
        }
        self.min_capture_period = period;
        self.token_bucket_capacity = period + period.div_int(2);
        self.token_bucket = self.token_bucket_capacity.min(self.token_bucket);
    }

    /// Adds a new event to the event history, and decides whether it ought to
    /// be sampled. The event is not recorded as a sample until
    /// [`Self::record_sample`] is called. `event_time` must not be null.
    pub fn consider_presentation_event(&mut self, event_time: TimeTicks) {
        debug_assert!(!event_time.is_null());
        // Add tokens to the bucket based on the time that has passed, then
        // limit the number of tokens in the bucket.
        if !self.current_event.is_null() && self.current_event < event_time {
            self.token_bucket += event_time - self.current_event;
            if self.token_bucket > self.token_bucket_capacity {
                self.token_bucket = self.token_bucket_capacity;
            }
        }
        self.current_event = event_time;
    }

    /// Returns true if the last event considered should be sampled.
    pub fn should_sample(&self) -> bool {
        self.token_bucket >= self.min_capture_period
    }

    /// Marks the last event added by [`Self::consider_presentation_event`] as
    /// sampled.
    pub fn record_sample(&mut self) {
        self.token_bucket -= self.min_capture_period;
        if self.token_bucket.is_negative() {
            self.token_bucket = TimeDelta::ZERO;
        }
        if self.has_unrecorded_event() {
            self.last_sample = self.current_event;
        }
    }

    /// Returns true if an event was considered since the last call to
    /// [`Self::record_sample`].
    pub fn has_unrecorded_event(&self) -> bool {
        !self.current_event.is_null() && self.current_event != self.last_sample
    }
}
