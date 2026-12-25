// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the declarations in components/domain_reliability/util.h that do
//! not depend on their implementation in util.cc: the mockable time and timer
//! interfaces. The functions declared there are in `Support`.

use chromium_base::time::{Time, TimeDelta, TimeTicks};

/// Mockable wrapper around (a subset of) `base::Timer`.
///
/// Dropping a timer stops it, as dropping a `base::OneShotTimer` does.
pub trait Timer {
    /// Runs `user_task` once, `delay` from now. Starting a running timer
    /// replaces its task.
    fn start(&mut self, delay: TimeDelta, user_task: Box<dyn FnOnce()>);

    /// Cancels the pending task, if any.
    fn stop(&mut self);

    /// Whether a task is pending.
    fn is_running(&self) -> bool;
}

/// Mockable wrapper around the time functions. `AsTickClock` is not ported:
/// `base::TickClock` has no counterpart in `chromium-base`.
pub trait MockableTime {
    /// `base::Time::Now()`, or a mocked version.
    fn now(&self) -> Time;

    /// `base::TimeTicks::Now()`, or a mocked version.
    fn now_ticks(&self) -> TimeTicks;

    /// Returns a new timer, or a mocked version thereof.
    fn create_timer(&self) -> Box<dyn Timer>;
}
