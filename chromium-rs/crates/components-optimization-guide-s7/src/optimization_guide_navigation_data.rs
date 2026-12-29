// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/hints/optimization_guide_navigation_data.h`
//! and `optimization_guide_navigation_data.cc`.
//!
//! The C++ class records its UKM when it is destroyed. The UKM builder
//! `ukm::builders::OptimizationGuide` is generated code that no crate has. Its
//! three setters and its `Record()` are taken as the trait
//! [`OptimizationGuideUkmRecorder`], which receives the metrics that were set.
//! The UKM source id of a navigation is `ukm::ConvertToSourceId(navigation_id,
//! NAVIGATION_ID)`, from `services-metrics-s1`.
//!
//! The C++ hands out `base::WeakPtr`s to the object. Here the object is held in
//! an `Rc<RefCell<_>>` made by [`OptimizationGuideNavigationData::new`], and
//! [`OptimizationGuideNavigationData::get_weak_ptr`] gives the `Weak`. The
//! metrics are recorded when the last `Rc` is dropped.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::time::{TimeDelta, TimeTicks};
use components_optimization_guide_s6::optimization_guide_features::OptimizationTypeSet;
use services_metrics_s1::ukm_source_id::{convert_to_source_id, SourceId, SourceIdType};
use url_parse_s1::Url;
use url_s2::gurl::GURL;

/// `optimization_guide::RaceNavigationFetchAttemptStatus`. The values are
/// persisted to UKM and to `enums.xml`, so they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum RaceNavigationFetchAttemptStatus {
    Unknown = 0,
    /// The race was not attempted because hint information for the host and URL
    /// of the current navigation was already available.
    RaceNavigationFetchNotAttempted = 1,
    /// The race was attempted for the host of the current navigation but not the
    /// URL.
    RaceNavigationFetchHost = 2,
    /// The race was attempted for the URL of the current navigation but not the
    /// host.
    RaceNavigationFetchUrl = 3,
    /// The race was attempted for the host and URL of the current navigation.
    RaceNavigationFetchHostAndUrl = 4,
    /// A race for the current navigation's URL is already in progress.
    RaceNavigationFetchAlreadyInProgress = 5,
    /// DEPRECATED: A race for the current navigation's URL was not attempted
    /// because there were too many concurrent page navigation fetches in flight.
    DeprecatedRaceNavigationFetchNotAttemptedTooManyConcurrentFetches = 6,
}

/// The metrics of one navigation that are set when the UKM is recorded. A
/// metric that is `None` was not set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OptimizationGuideUkmMetrics {
    /// `NavigationHintsFetchRequestLatency`, in milliseconds.
    pub navigation_hints_fetch_request_latency: Option<i64>,
    /// `NavigationHintsFetchAttemptStatus`.
    pub navigation_hints_fetch_attempt_status: Option<i64>,
    /// `RegisteredOptimizationTypes`, a bit mask.
    pub registered_optimization_types: Option<i64>,
}

/// Records the `OptimizationGuide` UKM event of a navigation: the generated
/// builder with the metrics that were set, then `Record()`.
pub trait OptimizationGuideUkmRecorder {
    /// Records one event for `source_id` with `metrics`.
    fn record_optimization_guide(&self, source_id: SourceId, metrics: OptimizationGuideUkmMetrics);
}

/// `OptimizationGuideNavigationData`.
pub struct OptimizationGuideNavigationData {
    /// `navigation_id_`: the navigation ID of the navigation handle.
    navigation_id: i64,
    /// `navigation_start_`: the time of the navigation start.
    navigation_start: TimeTicks,
    /// `navigation_url_`: updated on navigation start and on each redirect.
    navigation_url: GURL,
    /// `registered_optimization_types_`: the types at the start of the navigation.
    registered_optimization_types: OptimizationTypeSet,
    /// `hints_fetch_start_`: only set when a fetch was started for the navigation.
    hints_fetch_start: Option<TimeTicks>,
    /// `hints_fetch_end_`: only set when the fetch was started and completed.
    hints_fetch_end: Option<TimeTicks>,
    /// `hints_fetch_attempt_status_`.
    hints_fetch_attempt_status: Option<RaceNavigationFetchAttemptStatus>,
    /// The recorder of the UKM, which the C++ gets from `ukm::UkmRecorder::Get()`.
    recorder: Rc<dyn OptimizationGuideUkmRecorder>,
}

impl OptimizationGuideNavigationData {
    /// `OptimizationGuideNavigationData(navigation_id, navigation_start)`. The
    /// `recorder` is the one that gets the UKM when the data is dropped.
    pub fn new(
        navigation_id: i64,
        navigation_start: TimeTicks,
        recorder: Rc<dyn OptimizationGuideUkmRecorder>,
    ) -> Rc<RefCell<Self>> {
        Rc::new(RefCell::new(Self {
            navigation_id,
            navigation_start,
            navigation_url: GURL::from_bytes(&Url::default(), b""),
            registered_optimization_types: OptimizationTypeSet::new(),
            hints_fetch_start: None,
            hints_fetch_end: None,
            hints_fetch_attempt_status: None,
            recorder,
        }))
    }

    /// `GetWeakPtr()`: a weak handle to data made by [`Self::new`].
    pub fn get_weak_ptr(this: &Rc<RefCell<Self>>) -> Weak<RefCell<Self>> {
        Rc::downgrade(this)
    }

    /// `navigation_id()`.
    pub fn navigation_id(&self) -> i64 {
        self.navigation_id
    }

    /// `navigation_start()`.
    pub fn navigation_start(&self) -> TimeTicks {
        self.navigation_start
    }

    /// `navigation_url()`.
    pub fn navigation_url(&self) -> &GURL {
        &self.navigation_url
    }

    /// `set_navigation_url(navigation_url)`.
    pub fn set_navigation_url(&mut self, navigation_url: GURL) {
        self.navigation_url = navigation_url;
    }

    /// `registered_optimization_types()`.
    pub fn registered_optimization_types(&self) -> &OptimizationTypeSet {
        &self.registered_optimization_types
    }

    /// `set_registered_optimization_types(types)`.
    pub fn set_registered_optimization_types(&mut self, types: OptimizationTypeSet) {
        self.registered_optimization_types = types;
    }

    /// `hints_fetch_latency()`: the time from the start of the fetch to its end.
    /// `None` when either is missing, or when the end is before the start, which
    /// happens if a fetch started for a redirect did not complete.
    pub fn hints_fetch_latency(&self) -> Option<TimeDelta> {
        let (Some(start), Some(end)) = (self.hints_fetch_start, self.hints_fetch_end) else {
            return None;
        };
        if end < start {
            return None;
        }
        Some(end - start)
    }

    /// `set_hints_fetch_start(hints_fetch_start)`.
    pub fn set_hints_fetch_start(&mut self, hints_fetch_start: TimeTicks) {
        self.hints_fetch_start = Some(hints_fetch_start);
    }

    /// `set_hints_fetch_end(hints_fetch_end)`.
    pub fn set_hints_fetch_end(&mut self, hints_fetch_end: TimeTicks) {
        self.hints_fetch_end = Some(hints_fetch_end);
    }

    /// `hints_fetch_attempt_status()`.
    pub fn hints_fetch_attempt_status(&self) -> Option<RaceNavigationFetchAttemptStatus> {
        self.hints_fetch_attempt_status
    }

    /// `set_hints_fetch_attempt_status(status)`.
    pub fn set_hints_fetch_attempt_status(&mut self, status: RaceNavigationFetchAttemptStatus) {
        self.hints_fetch_attempt_status = Some(status);
    }

    /// `RecordMetrics()`: records the UKM. Called when the data is dropped.
    pub fn record_metrics(&self) {
        self.record_optimization_guide_ukm();
    }

    /// `RecordOptimizationGuideUKM()`: sends the event only when a metric was
    /// set, as the C++ builder is recorded only then.
    fn record_optimization_guide_ukm(&self) {
        let mut metrics = OptimizationGuideUkmMetrics::default();

        // Record hints fetch metrics.
        if self.hints_fetch_start.is_some() {
            metrics.navigation_hints_fetch_request_latency =
                Some(match self.hints_fetch_latency() {
                    Some(latency) => latency.in_millis(),
                    None => i64::MAX,
                });
        }
        if let Some(status) = self.hints_fetch_attempt_status {
            metrics.navigation_hints_fetch_attempt_status = Some(i64::from(status as i32));
        }

        // Record registered types/targets metrics.
        if !self.registered_optimization_types.is_empty() {
            let mut types_bitmask: i64 = 0;
            for optimization_type in &self.registered_optimization_types {
                // Optimization types that are out of range cannot be represented
                // in this bitmask.
                if (0..64).contains(&optimization_type.0) {
                    types_bitmask |= 1_i64 << optimization_type.0;
                }
            }
            metrics.registered_optimization_types = Some(types_bitmask);
        }

        let any_recorded = metrics.navigation_hints_fetch_request_latency.is_some()
            || metrics.navigation_hints_fetch_attempt_status.is_some()
            || metrics.registered_optimization_types.is_some();
        if any_recorded {
            let source_id = convert_to_source_id(self.navigation_id, SourceIdType::NavigationId);
            self.recorder.record_optimization_guide(source_id, metrics);
        }
    }
}

impl Drop for OptimizationGuideNavigationData {
    /// `~OptimizationGuideNavigationData()`: records the metrics.
    fn drop(&mut self) {
        self.record_metrics();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::components::optimization_guide::proto::hints::OptimizationType;
    use std::cell::RefCell;

    /// Keeps the events that are recorded, as `ukm::TestAutoSetUkmRecorder` does.
    #[derive(Default)]
    struct TestRecorder {
        entries: RefCell<Vec<(SourceId, OptimizationGuideUkmMetrics)>>,
    }

    impl OptimizationGuideUkmRecorder for TestRecorder {
        fn record_optimization_guide(
            &self,
            source_id: SourceId,
            metrics: OptimizationGuideUkmMetrics,
        ) {
            self.entries.borrow_mut().push((source_id, metrics));
        }
    }

    fn make(
        recorder: &Rc<TestRecorder>,
        start: TimeTicks,
    ) -> Rc<RefCell<OptimizationGuideNavigationData>> {
        let recorder: Rc<dyn OptimizationGuideUkmRecorder> = recorder.clone();
        OptimizationGuideNavigationData::new(3, start, recorder)
    }

    fn set_of(types: &[i32]) -> OptimizationTypeSet {
        types.iter().map(|&t| OptimizationType(t)).collect()
    }

    #[test]
    fn record_metrics_no_data() {
        let recorder = Rc::new(TestRecorder::default());
        let data = make(&recorder, TimeTicks::from_origin(TimeDelta::from_secs(10)));
        drop(data);
        assert!(recorder.entries.borrow().is_empty());
    }

    #[test]
    fn record_metrics_registered_optimization_types() {
        let recorder = Rc::new(TestRecorder::default());
        let data = make(&recorder, TimeTicks::from_origin(TimeDelta::from_secs(10)));
        // NOSCRIPT is 1 and RESOURCE_LOADING is 2, so the bit mask is 0b110.
        data.borrow_mut()
            .set_registered_optimization_types(set_of(&[1, 2]));
        drop(data);
        let entries = recorder.entries.borrow();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].1.registered_optimization_types, Some(6));
        assert_eq!(entries[0].1.navigation_hints_fetch_attempt_status, None);
    }

    #[test]
    fn record_metrics_fetch_attempt_status_for_navigation() {
        let recorder = Rc::new(TestRecorder::default());
        let data = make(&recorder, TimeTicks::from_origin(TimeDelta::from_secs(10)));
        data.borrow_mut().set_hints_fetch_attempt_status(
            RaceNavigationFetchAttemptStatus::RaceNavigationFetchHost,
        );
        drop(data);
        let entries = recorder.entries.borrow();
        assert_eq!(entries.len(), 1);
        assert_eq!(
            entries[0].1.navigation_hints_fetch_attempt_status,
            Some(i64::from(
                RaceNavigationFetchAttemptStatus::RaceNavigationFetchHost as i32
            ))
        );
    }

    #[test]
    fn record_metrics_fetch_initiated_for_navigation() {
        let recorder = Rc::new(TestRecorder::default());
        let now = TimeTicks::from_origin(TimeDelta::from_secs(10));
        let data = make(&recorder, now);
        data.borrow_mut().set_hints_fetch_start(now);
        data.borrow_mut()
            .set_hints_fetch_end(now + TimeDelta::from_millis(123));
        drop(data);
        let entries = recorder.entries.borrow();
        assert_eq!(entries.len(), 1);
        assert_eq!(
            entries[0].1.navigation_hints_fetch_request_latency,
            Some(123)
        );
    }

    #[test]
    fn record_metrics_fetch_initiated_for_navigation_no_start() {
        let recorder = Rc::new(TestRecorder::default());
        let now = TimeTicks::from_origin(TimeDelta::from_secs(10));
        let data = make(&recorder, now);
        data.borrow_mut().set_hints_fetch_end(now);
        drop(data);
        assert!(recorder.entries.borrow().is_empty());
    }

    #[test]
    fn record_metrics_fetch_initiated_for_navigation_no_end() {
        let recorder = Rc::new(TestRecorder::default());
        let now = TimeTicks::from_origin(TimeDelta::from_secs(10));
        let data = make(&recorder, now);
        data.borrow_mut().set_hints_fetch_start(now);
        drop(data);
        let entries = recorder.entries.borrow();
        assert_eq!(entries.len(), 1);
        assert_eq!(
            entries[0].1.navigation_hints_fetch_request_latency,
            Some(i64::MAX)
        );
    }

    #[test]
    fn record_metrics_fetch_initiated_for_navigation_end_less_than_start() {
        let recorder = Rc::new(TestRecorder::default());
        let now = TimeTicks::from_origin(TimeDelta::from_secs(10));
        let data = make(&recorder, now);
        data.borrow_mut().set_hints_fetch_start(now);
        data.borrow_mut()
            .set_hints_fetch_end(now - TimeDelta::from_millis(123));
        drop(data);
        let entries = recorder.entries.borrow();
        assert_eq!(entries.len(), 1);
        assert_eq!(
            entries[0].1.navigation_hints_fetch_request_latency,
            Some(i64::MAX)
        );
    }

    #[test]
    fn source_id_is_the_navigation_source() {
        let recorder = Rc::new(TestRecorder::default());
        let data = make(&recorder, TimeTicks::from_origin(TimeDelta::from_secs(10)));
        data.borrow_mut()
            .set_hints_fetch_attempt_status(RaceNavigationFetchAttemptStatus::Unknown);
        drop(data);
        assert_eq!(
            recorder.entries.borrow()[0].0,
            convert_to_source_id(3, SourceIdType::NavigationId)
        );
    }
}
