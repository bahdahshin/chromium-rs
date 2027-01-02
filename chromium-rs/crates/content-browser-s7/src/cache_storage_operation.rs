// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/cache_storage/cache_storage_operation.{h,cc}`.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeTicks};
use content_browser_s1::cache_storage_histogram_utils::{
    record_cache_storage_scheduler_uma_time, CacheStorageSchedulerUma,
};
use content_browser_s1::cache_storage_scheduler_types::{
    CacheStorageSchedulerClient, CacheStorageSchedulerId, CacheStorageSchedulerMode,
    CacheStorageSchedulerOp, CacheStorageSchedulerPriority,
};

/// The clock and the metrics recorder that the scheduler and its operations
/// share. The C++ code reads `TimeTicks::Now()` and the UMA globals.
pub struct CacheStorageSchedulerMetrics {
    /// The recorder of the UMA histograms.
    pub histograms: Histograms,
    /// The monotonic clock for the ticks of the operations.
    pub clock: Rc<dyn Clock>,
}

/// An operation to run in the `CacheStorageScheduler`. It is a closure to run,
/// plus metrics data.
pub struct CacheStorageOperation {
    /// The operation's closure. It is taken out when the operation runs.
    closure: RefCell<Option<Box<dyn FnOnce()>>>,
    /// Ticks at the time of object creation.
    creation_ticks: TimeTicks,
    /// Ticks at the time the operation's closure is run.
    start_ticks: Cell<TimeTicks>,
    id: CacheStorageSchedulerId,
    client_type: CacheStorageSchedulerClient,
    mode: CacheStorageSchedulerMode,
    op_type: CacheStorageSchedulerOp,
    priority: CacheStorageSchedulerPriority,
    metrics: Rc<CacheStorageSchedulerMetrics>,
}

impl CacheStorageOperation {
    /// `CacheStorageOperation(closure, id, client_type, mode, op_type,
    /// priority)`.
    pub fn new(
        closure: Box<dyn FnOnce()>,
        id: CacheStorageSchedulerId,
        client_type: CacheStorageSchedulerClient,
        mode: CacheStorageSchedulerMode,
        op_type: CacheStorageSchedulerOp,
        priority: CacheStorageSchedulerPriority,
        metrics: Rc<CacheStorageSchedulerMetrics>,
    ) -> Self {
        let creation_ticks = metrics.clock.now_ticks();
        Self {
            closure: RefCell::new(Some(closure)),
            creation_ticks,
            start_ticks: Cell::new(TimeTicks::default()),
            id,
            client_type,
            mode,
            op_type,
            priority,
            metrics,
        }
    }

    /// `Run`: runs the closure passed to the constructor. Only the first call
    /// runs it, since `std::move(closure_).Run()` empties the closure.
    pub fn run(&self) {
        self.start_ticks.set(self.metrics.clock.now_ticks());
        // The closure is taken out first, so that the borrow ends before the
        // closure runs.
        let closure = self.closure.borrow_mut().take();
        if let Some(closure) = closure {
            closure();
        }
    }

    /// `creation_ticks`.
    pub fn creation_ticks(&self) -> TimeTicks {
        self.creation_ticks
    }

    /// `id`.
    pub fn id(&self) -> CacheStorageSchedulerId {
        self.id
    }

    /// `mode`.
    pub fn mode(&self) -> CacheStorageSchedulerMode {
        self.mode
    }

    /// `op_type`.
    pub fn op_type(&self) -> CacheStorageSchedulerOp {
        self.op_type
    }

    /// `priority`.
    pub fn priority(&self) -> CacheStorageSchedulerPriority {
        self.priority
    }

    /// `AsWeakPtr`. The operation is owned by an `Rc`, which is what the weak
    /// pointer points into.
    pub fn as_weak_ptr(self: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(self)
    }
}

impl Drop for CacheStorageOperation {
    /// The duration is recorded when the operation is destroyed, as in the C++
    /// destructor.
    fn drop(&mut self) {
        let duration = self.metrics.clock.now_ticks() - self.start_ticks.get();
        record_cache_storage_scheduler_uma_time(
            &self.metrics.histograms,
            CacheStorageSchedulerUma::OperationDuration,
            self.client_type,
            self.op_type,
            duration,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;
    use chromium_base::time::TimeDelta;

    fn metrics(clock: &TestClock) -> Rc<CacheStorageSchedulerMetrics> {
        Rc::new(CacheStorageSchedulerMetrics {
            histograms: Histograms::default(),
            clock: Rc::new(clock.clone()),
        })
    }

    #[test]
    fn exposes_the_constructor_arguments() {
        let clock = TestClock::default();
        let op = CacheStorageOperation::new(
            Box::new(|| {}),
            7,
            CacheStorageSchedulerClient::Storage,
            CacheStorageSchedulerMode::Shared,
            CacheStorageSchedulerOp::Keys,
            CacheStorageSchedulerPriority::High,
            metrics(&clock),
        );
        assert_eq!(op.id(), 7);
        assert_eq!(op.mode(), CacheStorageSchedulerMode::Shared);
        assert_eq!(op.op_type(), CacheStorageSchedulerOp::Keys);
        assert_eq!(op.priority(), CacheStorageSchedulerPriority::High);
        assert_eq!(op.creation_ticks(), clock.now_ticks());
    }

    #[test]
    fn run_runs_the_closure_once() {
        let clock = TestClock::default();
        let histograms = Histograms::default();
        let metrics = Rc::new(CacheStorageSchedulerMetrics {
            histograms: histograms.clone(),
            clock: Rc::new(clock.clone()),
        });
        let runs = Rc::new(Cell::new(0));
        let shared = Rc::clone(&runs);
        let op = CacheStorageOperation::new(
            Box::new(move || shared.set(shared.get() + 1)),
            1,
            CacheStorageSchedulerClient::Cache,
            CacheStorageSchedulerMode::Exclusive,
            CacheStorageSchedulerOp::Put,
            CacheStorageSchedulerPriority::Normal,
            metrics,
        );
        op.run();
        op.run();
        assert_eq!(runs.get(), 1);
    }

    #[test]
    fn the_duration_is_recorded_when_the_operation_is_destroyed() {
        let clock = TestClock::default();
        let histograms = Histograms::default();
        let metrics = Rc::new(CacheStorageSchedulerMetrics {
            histograms: histograms.clone(),
            clock: Rc::new(clock.clone()),
        });
        let op = CacheStorageOperation::new(
            Box::new(|| {}),
            2,
            CacheStorageSchedulerClient::Cache,
            CacheStorageSchedulerMode::Exclusive,
            CacheStorageSchedulerOp::Keys,
            CacheStorageSchedulerPriority::Normal,
            metrics,
        );
        op.run();
        clock.advance(TimeDelta::from_millis(250));
        assert_eq!(
            histograms.total("ServiceWorkerCache.Cache.Scheduler.OperationDuration2.Keys"),
            0
        );
        drop(op);
        // The name of the histogram is built by content-browser-s1.
        assert_eq!(
            histograms.total("ServiceWorkerCache.Cache.Scheduler.OperationDuration2.Keys"),
            1
        );
        assert_eq!(
            histograms.samples("ServiceWorkerCache.Cache.Scheduler.OperationDuration2.Keys"),
            vec![250]
        );
    }
}
