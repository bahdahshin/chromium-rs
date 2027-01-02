// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The process-wide services that the ARC app metrics use: the UMA recorder
//! and the clocks. The C++ has one recorder per process. Here each thread has
//! its own, and clones of [`Histograms`] share the samples.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};

thread_local! {
    static UMA_HISTOGRAMS: RefCell<Histograms> = RefCell::new(Histograms::default());
}

/// The histograms of this thread. The returned value shares its samples with
/// the thread's histograms.
pub fn uma_histograms() -> Histograms {
    UMA_HISTOGRAMS.with(|histograms| histograms.borrow().clone())
}

/// `base::Clock` and `base::TickClock` of the operating system.
#[derive(Debug, Default)]
pub struct SystemClock;

/// The monotonic origin of [`SystemClock::now_ticks`].
fn ticks_origin() -> Instant {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    *ORIGIN.get_or_init(Instant::now)
}

impl Clock for SystemClock {
    fn now(&self) -> Time {
        let since_unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| i64::try_from(d.as_micros()).unwrap_or(i64::MAX))
            .unwrap_or(0);
        Time::UNIX_EPOCH + TimeDelta::from_micros(since_unix)
    }

    fn now_ticks(&self) -> TimeTicks {
        let elapsed = ticks_origin().elapsed();
        let micros = i64::try_from(elapsed.as_micros()).unwrap_or(i64::MAX);
        TimeTicks::from_origin(TimeDelta::from_micros(micros))
    }
}

/// The clock of the operating system, shared.
pub fn system_clock() -> Rc<dyn Clock> {
    Rc::new(SystemClock)
}
