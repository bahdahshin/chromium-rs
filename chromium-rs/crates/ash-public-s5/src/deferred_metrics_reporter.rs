// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/metrics/deferred_metrics_reporter.h` and `.cc`: metrics that are
//! reported once the prefix is known.

/// `DeferredMetricsReporter::Metric`: one metric, reported with a prefix.
pub trait Metric {
    /// Reports the metric with the given `prefix`.
    fn report(&self, prefix: &str);
}

/// `ash::DeferredMetricsReporter`.
#[derive(Default)]
pub struct DeferredMetricsReporter {
    prefix: String,
    scheduled_metrics: Vec<Box<dyn Metric>>,
    ready: bool,
}

impl DeferredMetricsReporter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Reports the metric immediately if this reporter is ready. Otherwise the
    /// metric is kept until [`Self::mark_ready_to_report`].
    pub fn report_or_schedule(&mut self, metric: Box<dyn Metric>) {
        if self.ready {
            metric.report(&self.prefix);
        } else {
            self.scheduled_metrics.push(metric);
        }
    }

    /// Updates the prefix, which is used to report metrics.
    ///
    /// # Panics
    ///
    /// Panics if `new_prefix` is empty, as the C++ `CHECK` does.
    pub fn set_prefix(&mut self, new_prefix: String) {
        assert!(!new_prefix.is_empty(), "the prefix must not be empty");
        self.prefix = new_prefix;
    }

    /// Marks this reporter as ready, and reports the scheduled metrics in the
    /// order they were scheduled.
    ///
    /// # Panics
    ///
    /// Panics if the prefix is empty, as the C++ `CHECK` does.
    pub fn mark_ready_to_report(&mut self) {
        assert!(!self.prefix.is_empty(), "the prefix must be set first");
        self.ready = true;
        let metrics = std::mem::take(&mut self.scheduled_metrics);
        for metric in &metrics {
            metric.report(&self.prefix);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    struct Recorder {
        name: &'static str,
        log: Rc<RefCell<Vec<String>>>,
    }

    impl Metric for Recorder {
        fn report(&self, prefix: &str) {
            self.log.borrow_mut().push(format!("{prefix}{}", self.name));
        }
    }

    #[test]
    fn scheduled_metrics_are_reported_when_ready_in_order() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let mut reporter = DeferredMetricsReporter::new();
        reporter.report_or_schedule(Box::new(Recorder {
            name: "a",
            log: Rc::clone(&log),
        }));
        reporter.report_or_schedule(Box::new(Recorder {
            name: "b",
            log: Rc::clone(&log),
        }));
        assert!(log.borrow().is_empty());
        reporter.set_prefix("Ash.".to_string());
        reporter.mark_ready_to_report();
        assert_eq!(
            *log.borrow(),
            vec!["Ash.a".to_string(), "Ash.b".to_string()]
        );
        reporter.report_or_schedule(Box::new(Recorder {
            name: "c",
            log: Rc::clone(&log),
        }));
        assert_eq!(log.borrow().len(), 3);
        assert_eq!(log.borrow()[2], "Ash.c");
    }

    #[test]
    #[should_panic]
    fn marking_ready_without_prefix_panics() {
        DeferredMetricsReporter::new().mark_ready_to_report();
    }
}
