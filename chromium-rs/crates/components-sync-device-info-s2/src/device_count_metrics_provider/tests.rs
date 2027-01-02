// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `device_count_metrics_provider`, the port of
//! `device_count_metrics_provider_unittest.cc`.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_proto::third_party::metrics_proto::chrome_user_metrics_extension::ChromeUserMetricsExtension;
use components_metrics_s1::metrics_provider::MetricsProvider;
use components_sync_device_info_s1::device_info::FormFactor;

use super::{DeviceCountMetricsProvider, DeviceInfoTrackerCounts, ProvideTrackersCallback};

/// `FakeDeviceInfoTracker`: the active device counts that the test gives.
struct FakeDeviceInfoTracker {
    active_device_count: Vec<(FormFactor, i32)>,
}

impl DeviceInfoTrackerCounts for FakeDeviceInfoTracker {
    /// `OverrideActiveDeviceCount()`: the counts that the tests give.
    fn count_active_devices_by_type(&self) -> Vec<(FormFactor, i32)> {
        self.active_device_count.clone()
    }
}

/// `DeviceCountMetricsProviderTest`: the trackers, and the provider that
/// reads them.
struct Fixture {
    trackers: Rc<RefCell<Vec<FakeDeviceInfoTracker>>>,
    histograms: Histograms,
    metrics_provider: DeviceCountMetricsProvider,
}

impl Fixture {
    fn new() -> Self {
        let trackers: Rc<RefCell<Vec<FakeDeviceInfoTracker>>> = Rc::default();
        let histograms = Histograms::default();
        let provide_trackers_trackers = Rc::clone(&trackers);
        // `GetTrackers()`: gives each tracker to the visitor.
        let provide_trackers: ProvideTrackersCallback = Box::new(move |visit| {
            for tracker in provide_trackers_trackers.borrow().iter() {
                visit(tracker);
            }
        });
        let metrics_provider =
            DeviceCountMetricsProvider::new(provide_trackers, histograms.clone());
        Self {
            trackers,
            histograms,
            metrics_provider,
        }
    }

    fn add_tracker(&self, count: &[(FormFactor, i32)]) {
        self.trackers.borrow_mut().push(FakeDeviceInfoTracker {
            active_device_count: count.to_vec(),
        });
    }

    /// `TestProvider()`: checks the four samples, each recorded once.
    fn test_provider(&mut self, expected: ExpectedCount) {
        let mut uma_proto = ChromeUserMetricsExtension::default();
        self.metrics_provider
            .provide_current_session_data(&mut uma_proto);
        assert_eq!(
            self.histograms.samples("Sync.DeviceCount2"),
            vec![i64::from(expected.total)]
        );
        assert_eq!(
            self.histograms.samples("Sync.DeviceCount2.Desktop"),
            vec![i64::from(expected.desktop_count)]
        );
        assert_eq!(
            self.histograms.samples("Sync.DeviceCount2.Phone"),
            vec![i64::from(expected.phone_count)]
        );
        assert_eq!(
            self.histograms.samples("Sync.DeviceCount2.Tablet"),
            vec![i64::from(expected.tablet_count)]
        );
    }
}

struct ExpectedCount {
    total: i32,
    desktop_count: i32,
    phone_count: i32,
    tablet_count: i32,
}

#[test]
fn no_trackers() {
    let mut fixture = Fixture::new();
    fixture.test_provider(ExpectedCount {
        total: 0,
        desktop_count: 0,
        phone_count: 0,
        tablet_count: 0,
    });
}

#[test]
fn single_tracker() {
    let mut fixture = Fixture::new();
    fixture.add_tracker(&[(FormFactor::Desktop, 1), (FormFactor::Phone, 1)]);
    fixture.test_provider(ExpectedCount {
        total: 2,
        desktop_count: 1,
        phone_count: 1,
        tablet_count: 0,
    });
}

#[test]
fn multiple_trackers() {
    let mut fixture = Fixture::new();
    fixture.add_tracker(&[(FormFactor::Phone, 1)]);
    fixture.add_tracker(&[(FormFactor::Tablet, 3), (FormFactor::Desktop, 2)]);
    fixture.add_tracker(&[(FormFactor::Desktop, -120)]);
    fixture.add_tracker(&[(FormFactor::Desktop, 3)]);
    fixture.test_provider(ExpectedCount {
        total: 5,
        desktop_count: 3,
        phone_count: 1,
        tablet_count: 3,
    });
}

#[test]
fn only_negative() {
    let mut fixture = Fixture::new();
    fixture.add_tracker(&[(FormFactor::Phone, -121)]);
    fixture.test_provider(ExpectedCount {
        total: 0,
        desktop_count: 0,
        phone_count: 0,
        tablet_count: 0,
    });
}

#[test]
fn very_large() {
    let mut fixture = Fixture::new();
    fixture.add_tracker(&[(FormFactor::Desktop, 123_456_789), (FormFactor::Phone, 1)]);
    fixture.test_provider(ExpectedCount {
        total: 100,
        desktop_count: 100,
        phone_count: 1,
        tablet_count: 0,
    });
}
