// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/structured/structured_metrics_client.{h,cc}`.
//!
//! The C++ class is a singleton with a delegate that records the events. Here
//! the singleton is one instance per thread, and the delegate is held with a
//! `Weak` reference: the C++ rule that the caller calls `UnsetDelegate` before
//! the delegate is destroyed is enforced by the reference itself.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::time::TimeDelta;

use super::event::Event;

/// `StructuredMetricsClient::RecordingDelegate`: the recording logic of an
/// embedder. The methods take `&self`, since the client shares the delegate.
pub trait RecordingDelegate {
    /// Whether the delegate is ready to write events.
    fn is_ready_to_record(&self) -> bool;

    /// Records the event.
    fn record_event(&self, event: Event);
}

/// Gives the system uptime, which the C++ code gets from `base::SysInfo::Uptime()`.
/// That function returns `TimeTicks::Now()`, which on Linux is the monotonic
/// clock, so it does not count time in a suspend.
pub trait SystemUptime {
    /// The time since the system booted.
    fn uptime(&self) -> TimeDelta;
}

/// The uptime from `/proc/uptime`. That file counts time in a suspend, and the
/// monotonic clock that `base::SysInfo::Uptime()` reads does not, so the two
/// differ after a suspend. It gives zero if the file cannot be read or parsed.
#[derive(Clone, Copy, Debug, Default)]
pub struct ProcUptime;

impl SystemUptime for ProcUptime {
    fn uptime(&self) -> TimeDelta {
        let text = std::fs::read_to_string("/proc/uptime").unwrap_or_default();
        let seconds = text
            .split_ascii_whitespace()
            .next()
            .and_then(|first| first.parse::<f64>().ok())
            .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
            .unwrap_or(0.0);
        TimeDelta::from_secs_f64(seconds)
    }
}

thread_local! {
    /// `StructuredMetricsClient::Get()`'s instance, one per thread.
    static INSTANCE: Rc<StructuredMetricsClient> =
        Rc::new(StructuredMetricsClient::new(Rc::new(ProcUptime)));
}

/// `metrics::structured::StructuredMetricsClient`: forwards events to the
/// delegate that is set.
pub struct StructuredMetricsClient {
    /// Not owned: the caller keeps the delegate alive, and calls
    /// [`StructuredMetricsClient::unset_delegate`] when it goes.
    delegate: RefCell<Option<Weak<dyn RecordingDelegate>>>,
    uptime: Rc<dyn SystemUptime>,
}

impl StructuredMetricsClient {
    /// Creates a client with no delegate. The C++ constructor is private: the
    /// instance comes from [`StructuredMetricsClient::get`].
    pub fn new(uptime: Rc<dyn SystemUptime>) -> Self {
        Self {
            delegate: RefCell::new(None),
            uptime,
        }
    }

    /// `StructuredMetricsClient::Get()`: the instance of this thread.
    pub fn get() -> Rc<StructuredMetricsClient> {
        INSTANCE.with(Rc::clone)
    }

    /// `StructuredMetricsClient::Record()`: records `event` with the instance
    /// of this thread.
    pub fn record(event: Event) {
        Self::get().record_event(event);
    }

    /// `StructuredMetricsClient::SetDelegate`. Should be called before anything
    /// else. The client does not keep `delegate` alive.
    pub fn set_delegate(&self, delegate: &Rc<dyn RecordingDelegate>) {
        *self.delegate.borrow_mut() = Some(Rc::downgrade(delegate));
    }

    /// `StructuredMetricsClient::UnsetDelegate`.
    pub fn unset_delegate(&self) {
        *self.delegate.borrow_mut() = None;
    }

    /// `StructuredMetricsClient::RecordEvent`: sets the uptime of a sequence
    /// event that has none, then forwards the event to the delegate if it is
    /// ready. Does nothing without a delegate.
    fn record_event(&self, mut event: Event) {
        // Records uptime if event sequence type and it has not been explicitly set.
        if event.is_event_sequence_type() && !event.has_system_uptime() {
            event.set_recorded_time_since_boot(self.uptime.uptime());
        }
        // The borrow ends before the delegate runs, since it may set or unset
        // the delegate.
        let delegate = self.delegate.borrow().as_ref().and_then(Weak::upgrade);
        if let Some(delegate) = delegate {
            if delegate.is_ready_to_record() {
                delegate.record_event(event);
            }
        }
    }
}
