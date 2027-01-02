// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync_device_info/device_count_metrics_provider.h` and `.cc`: the
//! metrics provider that emits the number of active syncing devices.

use chromium_base::metrics::Histograms;
use chromium_proto::third_party::metrics_proto::chrome_user_metrics_extension::ChromeUserMetricsExtension;
use components_metrics_s1::metrics_provider::MetricsProvider;
use components_sync_device_info_s1::device_info::FormFactor;

#[cfg(test)]
mod tests;

/// The part of `DeviceInfoTracker` that this file calls:
/// `CountActiveDevicesByType()`. The counts are a list of pairs, and not a map:
/// the map of `components_autofill_s13::device_info_tracker` needs
/// `FormFactor` to be hashable, and it is not.
pub trait DeviceInfoTrackerCounts {
    /// `CountActiveDevicesByType()`: the number of active devices of each form
    /// factor. Each form factor is in the list once.
    fn count_active_devices_by_type(&self) -> Vec<(FormFactor, i32)>;
}

/// `DeviceCountMetricsProvider::ProvideTrackersCallback`. The C++ callback
/// fills a vector of trackers. Here it calls the visitor for each tracker,
/// since the trackers are owned by the caller.
pub type ProvideTrackersCallback = Box<dyn Fn(&mut dyn FnMut(&dyn DeviceInfoTrackerCounts))>;

/// `MaxDeviceCounts`: the largest count of each kind over the trackers.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct MaxDeviceCounts {
    total: i32,
    desktop: i32,
    phone: i32,
    tablet: i32,
}

/// `GetCount()`: the count for `form_factor`, or 0 if it is not there.
fn get_count(counts: &[(FormFactor, i32)], form_factor: FormFactor) -> i32 {
    counts
        .iter()
        .find(|(form, _)| *form == form_factor)
        .map_or(0, |(_, count)| *count)
}

/// `RecordDeviceCountMetric()`: a sparse histogram sample, capped at 100.
fn record_device_count_metric(histograms: &Histograms, histogram_name: &str, count: i32) {
    histograms.record(histogram_name, i64::from(count.min(100)));
}

/// `syncer::DeviceCountMetricsProvider`. The histograms are given to the
/// constructor, where the C++ records them with the global `UmaHistogram*`
/// functions.
pub struct DeviceCountMetricsProvider {
    provide_trackers: ProvideTrackersCallback,
    histograms: Histograms,
    /// The `emitted_` member of `MetricsProvider`.
    emitted: bool,
}

impl DeviceCountMetricsProvider {
    /// `DeviceCountMetricsProvider(provide_trackers)`.
    pub fn new(provide_trackers: ProvideTrackersCallback, histograms: Histograms) -> Self {
        Self {
            provide_trackers,
            histograms,
            emitted: false,
        }
    }
}

impl MetricsProvider for DeviceCountMetricsProvider {
    fn emitted(&self) -> bool {
        self.emitted
    }

    fn set_emitted(&mut self, emitted: bool) {
        self.emitted = emitted;
    }

    /// `ProvideCurrentSessionData()`: records the largest number of active
    /// devices of each kind, over all the trackers.
    fn provide_current_session_data(&mut self, _uma_proto: &mut ChromeUserMetricsExtension) {
        let mut max_counts = MaxDeviceCounts::default();

        (self.provide_trackers)(&mut |tracker: &dyn DeviceInfoTrackerCounts| {
            let count_by_type = tracker.count_active_devices_by_type();

            let total_devices = count_by_type
                .iter()
                .fold(0i32, |sum, (_, count)| sum.saturating_add(*count));

            max_counts.total = max_counts.total.max(total_devices);
            max_counts.desktop = max_counts
                .desktop
                .max(get_count(&count_by_type, FormFactor::Desktop));
            max_counts.phone = max_counts
                .phone
                .max(get_count(&count_by_type, FormFactor::Phone));
            max_counts.tablet = max_counts
                .tablet
                .max(get_count(&count_by_type, FormFactor::Tablet));
        });

        record_device_count_metric(&self.histograms, "Sync.DeviceCount2", max_counts.total);
        record_device_count_metric(
            &self.histograms,
            "Sync.DeviceCount2.Desktop",
            max_counts.desktop,
        );
        record_device_count_metric(
            &self.histograms,
            "Sync.DeviceCount2.Phone",
            max_counts.phone,
        );
        record_device_count_metric(
            &self.histograms,
            "Sync.DeviceCount2.Tablet",
            max_counts.tablet,
        );
    }
}
