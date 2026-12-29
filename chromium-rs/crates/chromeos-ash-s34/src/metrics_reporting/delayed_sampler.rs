// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/metrics_reporting/delayed_sampler.{h,cc}`.

use chromeos_ash_s6::sampler::Sampler;
use chromium_base::task::TaskQueue;
use chromium_proto::components::reporting::proto::synced::metric_data::MetricData;
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::time::Duration;

/// The callback that `Sampler::MaybeCollect` takes (`OptionalMetricCallback`).
pub type OptionalMetricCallback = Box<dyn FnOnce(Option<MetricData>)>;

/// The state that the delayed task reaches through a `Weak` pointer. It is the
/// C++ `DelayedSampler` without its `WeakPtrFactory`.
struct Inner {
    /// `sampler_`: the sampler that the data is collected from.
    sampler: RefCell<Box<dyn Sampler>>,
}

/// `reporting::DelayedSampler`: waits for `delay` before it collects from the
/// wrapped sampler.
///
/// The C++ posts to `SequencedTaskRunner::GetCurrentDefault()`. Here the caller
/// gives the queue of the sequence as `queue`. Dropping the `DelayedSampler`
/// before the delay ends drops the pending callback without running it, as the
/// C++ `WeakPtr` does.
pub struct DelayedSampler {
    /// `sampler_` and the state that the delayed task uses.
    inner: Rc<Inner>,
    /// `delay_`: the time to wait before collecting.
    delay: Duration,
    /// The queue of the current sequence.
    queue: Rc<TaskQueue>,
}

impl DelayedSampler {
    /// `DelayedSampler(sampler, delay)`.
    pub fn new(sampler: Box<dyn Sampler>, delay: Duration, queue: Rc<TaskQueue>) -> Self {
        DelayedSampler {
            inner: Rc::new(Inner {
                sampler: RefCell::new(sampler),
            }),
            delay,
            queue,
        }
    }

    /// `MaybeCollect`: waits until `delay_` has passed, then collects.
    pub fn maybe_collect(&self, callback: OptionalMetricCallback) {
        let weak: Weak<Inner> = Rc::downgrade(&self.inner);
        let delay = chromium_base::time::TimeDelta::from_micros(
            i64::try_from(self.delay.as_micros()).unwrap_or(i64::MAX),
        );
        self.queue.post_delayed(delay, move || {
            if let Some(inner) = weak.upgrade() {
                Self::collect_internal(&inner, callback);
            }
        });
    }

    /// `CollectInternal`: collects data from `sampler_`.
    fn collect_internal(inner: &Inner, callback: OptionalMetricCallback) {
        // The sampler is borrowed for the call. Nothing in this module calls
        // back into the sampler synchronously, so the borrow cannot clash.
        let mut sampler = inner.sampler.borrow_mut();
        sampler.maybe_collect(callback);
    }
}

impl Sampler for DelayedSampler {
    fn maybe_collect(&mut self, callback: Box<dyn FnOnce(Option<MetricData>)>) {
        DelayedSampler::maybe_collect(self, callback);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;
    use std::time::Duration;

    use chromeos_ash_s6::sampler::Sampler;
    use chromium_base::task::TaskQueue;
    use chromium_base::time::TimeDelta;
    use chromium_proto::components::reporting::proto::synced::metric_data::MetricData;

    use super::DelayedSampler;

    /// `test::FakeSampler` (`fakes/fake_sampler.h`). The call count is shared, so
    /// the test can read it after the sampler is moved into the delayed sampler.
    struct FakeSampler {
        num_calls: Rc<Cell<i32>>,
        metric_data: Option<MetricData>,
    }

    impl Sampler for FakeSampler {
        /// `FakeSampler::MaybeCollect`: counts the call, then calls back with the
        /// data that was set.
        fn maybe_collect(&mut self, callback: Box<dyn FnOnce(Option<MetricData>)>) {
            self.num_calls.set(self.num_calls.get() + 1);
            callback(self.metric_data.clone());
        }
    }

    #[test]
    fn collect_internal_called_after_delay() {
        let queue = Rc::new(TaskQueue::default());
        let num_calls = Rc::new(Cell::new(0));
        let sampler = FakeSampler {
            num_calls: Rc::clone(&num_calls),
            metric_data: None,
        };
        let delay = Duration::from_secs(1);
        let delayed_sampler = DelayedSampler::new(Box::new(sampler), delay, Rc::clone(&queue));

        // MaybeCollect has not been called, so the sampler has not collected.
        assert_eq!(num_calls.get(), 0);

        delayed_sampler.maybe_collect(Box::new(|_| {}));

        // No time has passed, so the sampler does not collect yet.
        assert_eq!(num_calls.get(), 0);

        // The delay has passed since MaybeCollect was called, so it has collected.
        queue.fast_forward_by(TimeDelta::from_secs(1));
        assert_eq!(num_calls.get(), 1);
    }
}
