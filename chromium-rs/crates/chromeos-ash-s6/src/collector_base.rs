// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/metrics_reporting/collector_base.h` and
//! `.cc`.
//!
//! The C++ class is a base class with virtual methods. Here the derived
//! collector implements [`Collector`], and [`collect`] is the non-virtual
//! `CollectorBase::Collect`.
//!
//! C++ `base::BindPostTaskToCurrentDefault` posts to the current default
//! sequence. Here the caller passes that sequence as a [`TaskQueue`].
//! The callback holds a weak pointer to the collector, as in C++.

use crate::sampler::Sampler;
use chromium_base::task::TaskQueue;
use chromium_proto::components::reporting::proto::synced::metric_data::MetricData;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// The virtual methods of `reporting::CollectorBase`.
pub trait Collector: 'static {
    /// `sampler_`: the sampler that gives the data.
    fn sampler(&self) -> Rc<RefCell<dyn Sampler>>;

    /// `OnMetricDataCollected`: runs when the sampler gives the data.
    fn on_metric_data_collected(&mut self, is_event_driven: bool, metric_data: Option<MetricData>);

    /// `CanCollect`: whether this collector may collect now.
    fn can_collect(&self) -> bool;
}

/// `reporting::CollectorBase::Collect`: collects metric data from the sampler,
/// asynchronously. The result is posted to `queue`, and it is dropped if the
/// collector was dropped before it arrives.
pub fn collect<C: Collector>(collector: &Rc<RefCell<C>>, queue: &TaskQueue, is_event_driven: bool) {
    if !collector.borrow().can_collect() {
        return;
    }
    let weak: Weak<RefCell<C>> = Rc::downgrade(collector);
    let sampler = collector.borrow().sampler();
    let post_queue = queue.clone();
    sampler
        .borrow_mut()
        .maybe_collect(Box::new(move |metric_data| {
            post_queue.post(move || {
                if let Some(collector) = weak.upgrade() {
                    collector
                        .borrow_mut()
                        .on_metric_data_collected(is_event_driven, metric_data);
                }
            });
        }));
}
