// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/feature_discovery_duration_reporter.h` and `.cc`: the
//! reporter of how long a feature takes to be discovered.
//!
//! The enum `feature_discovery::TrackableFeature` is declared in
//! `ash/public/cpp/feature_discovery_metric_util.h`, which is not in this
//! slice. Its values are ported here, since the reporter takes them.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use crate::singleton::{self, Registration};

/// `ash::feature_discovery::TrackableFeature`, from
/// `ash/public/cpp/feature_discovery_metric_util.h`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackableFeature {
    /// A mock feature used for testing.
    MockFeature = 0,
    /// A mock feature whose discovery duration is reported with different
    /// histograms under tablet and clamshell. Used for testing only.
    ModeSeparateMockFeature,
    /// App list reorder after the reorder education nudge shows.
    AppListReorderAfterEducationNudge,
    /// Similar to `AppListReorderAfterEducationNudge`, separated by the tablet
    /// mode state under which the nudge shows.
    AppListReorderAfterEducationNudgePerTabletMode,
    /// App list reorder after the user session activation.
    AppListReorderAfterSessionActivation,
    /// Marks the end. It is always the last one.
    Max,
}

/// `ash::FeatureDiscoveryDurationReporter::ReporterObserver`.
pub trait ReporterObserver {
    /// Called when the reporter is ready to use.
    fn on_reporter_activated(&self);
}

/// `ash::FeatureDiscoveryDurationReporter`.
pub trait FeatureDiscoveryDurationReporter {
    /// Activates the observation if the restrictions are met.
    fn maybe_activate_observation(&self, feature: TrackableFeature);

    /// Finishes the observation on `feature`, only if one is in progress.
    fn maybe_finish_observation(&self, feature: TrackableFeature);

    /// Adds an observer. Implementations hold it weakly, as the C++ observer
    /// list does, so the caller keeps it alive.
    fn add_observer(&self, observer: Rc<dyn ReporterObserver>);

    /// Removes an observer.
    fn remove_observer(&self, observer: &Rc<dyn ReporterObserver>);
}

thread_local! {
    static INSTANCE: RefCell<Option<Weak<dyn FeatureDiscoveryDurationReporter>>> =
        const { RefCell::new(None) };
}

impl dyn FeatureDiscoveryDurationReporter {
    /// `FeatureDiscoveryDurationReporter::GetInstance`: the reporter of this
    /// thread, if one is registered and alive.
    pub fn get_instance() -> Option<Rc<dyn FeatureDiscoveryDurationReporter>> {
        singleton::current(&INSTANCE)
    }
}

/// Registers `reporter` as the reporter of this thread, as the C++
/// constructor does. Dropping the returned guard is the C++ destructor.
///
/// Panics if another reporter of this thread is alive.
pub fn register_reporter(
    reporter: &Rc<dyn FeatureDiscoveryDurationReporter>,
) -> Registration<dyn FeatureDiscoveryDurationReporter> {
    singleton::register(&INSTANCE, reporter)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Reporter;

    impl FeatureDiscoveryDurationReporter for Reporter {
        fn maybe_activate_observation(&self, _feature: TrackableFeature) {}
        fn maybe_finish_observation(&self, _feature: TrackableFeature) {}
        fn add_observer(&self, _observer: Rc<dyn ReporterObserver>) {}
        fn remove_observer(&self, _observer: &Rc<dyn ReporterObserver>) {}
    }

    #[test]
    fn feature_values_follow_the_enum_order() {
        assert_eq!(TrackableFeature::MockFeature as i32, 0);
        assert_eq!(TrackableFeature::ModeSeparateMockFeature as i32, 1);
        assert_eq!(
            TrackableFeature::AppListReorderAfterEducationNudge as i32,
            2
        );
        assert_eq!(
            TrackableFeature::AppListReorderAfterEducationNudgePerTabletMode as i32,
            3
        );
        assert_eq!(
            TrackableFeature::AppListReorderAfterSessionActivation as i32,
            4
        );
        assert_eq!(TrackableFeature::Max as i32, 5);
    }

    #[test]
    fn instance_exists_only_while_registered() {
        assert!(<dyn FeatureDiscoveryDurationReporter>::get_instance().is_none());
        let reporter: Rc<dyn FeatureDiscoveryDurationReporter> = Rc::new(Reporter);
        {
            let _guard = register_reporter(&reporter);
            let found = <dyn FeatureDiscoveryDurationReporter>::get_instance().expect("registered");
            found.maybe_activate_observation(TrackableFeature::MockFeature);
            assert!(Rc::ptr_eq(&found, &reporter));
        }
        assert!(<dyn FeatureDiscoveryDurationReporter>::get_instance().is_none());
    }
}
