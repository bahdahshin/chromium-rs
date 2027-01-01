// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `base/task/common/lazy_now.h`.
//!
//! `base::LazyNow` reads a clock only when its time is needed, and keeps the
//! first time it read. No crate has it, and the performance helper needs it.
//! The clock is a borrowed `chromium_base::time::Clock`.

use chromium_base::time::{Clock, TimeTicks};

/// `base::LazyNow`: the time, read from a clock when it is first asked for.
pub struct LazyNow<'a> {
    now: Option<TimeTicks>,
    clock: Option<&'a dyn Clock>,
}

impl<'a> LazyNow<'a> {
    /// `LazyNow(TimeTicks now)`: a time that is already known.
    pub fn from_ticks(now: TimeTicks) -> Self {
        Self {
            now: Some(now),
            clock: None,
        }
    }

    /// `LazyNow(const TickClock*)`: the time is read from `clock` when needed.
    pub fn from_clock(clock: &'a dyn Clock) -> Self {
        Self {
            now: None,
            clock: Some(clock),
        }
    }

    /// `LazyNow(std::optional<TimeTicks> now, const TickClock*)`.
    pub fn new(now: Option<TimeTicks>, clock: &'a dyn Clock) -> Self {
        Self {
            now,
            clock: Some(clock),
        }
    }

    /// `Now()`: the time. It is read once; later calls return the same value.
    pub fn now(&mut self) -> TimeTicks {
        match self.now {
            Some(now) => now,
            None => {
                // Every constructor gives a time or a clock, so `clock` is set here.
                let now = self
                    .clock
                    .map_or_else(TimeTicks::default, |clock| clock.now_ticks());
                self.now = Some(now);
                now
            }
        }
    }

    /// `has_value()`: whether the time has been read or was given.
    pub fn has_value(&self) -> bool {
        self.now.is_some()
    }
}
