// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/input_event_timestamps.{h,cc}`.
//!
//! The C++ source is reference counted and may be used on several threads.
//! Here it is a shared `Rc`, and the implementation uses a `Cell`.

use std::cell::Cell;

use chromium_base::time::TimeTicks;

/// The timestamps of an input event.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InputEventTimestamps {
    /// Client-side timestamp. It comes from the client clock, so it must not be
    /// used for any calculations on the host side (except in tests).
    pub client_timestamp: TimeTicks,
    /// Time when the event was processed by the host.
    pub host_timestamp: TimeTicks,
}

impl InputEventTimestamps {
    /// Whether this value holds no timestamps.
    pub fn is_null(&self) -> bool {
        self.client_timestamp.is_null()
    }
}

/// Gives the timestamps of the latest input event.
pub trait InputEventTimestampsSource {
    /// Returns event timestamps for the input event that was received since the
    /// previous call. A null value is returned if no input event was received.
    /// If several input events were received, the timestamps of the last one
    /// are returned.
    fn take_last_event_timestamps(&self) -> InputEventTimestamps;
}

/// The implementation that the input path records into.
#[derive(Debug, Default)]
pub struct InputEventTimestampsSourceImpl {
    last_timestamps: Cell<InputEventTimestamps>,
}

impl InputEventTimestampsSourceImpl {
    /// Creates a source with no event received.
    pub fn new() -> Self {
        Self::default()
    }

    /// Records the timestamps of an event that was received.
    pub fn on_event_received(&self, timestamps: InputEventTimestamps) {
        self.last_timestamps.set(timestamps);
    }
}

impl InputEventTimestampsSource for InputEventTimestampsSourceImpl {
    fn take_last_event_timestamps(&self) -> InputEventTimestamps {
        self.last_timestamps
            .replace(InputEventTimestamps::default())
    }
}
