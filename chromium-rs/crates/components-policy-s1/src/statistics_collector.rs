// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Statistics about the buttons of the policy WebUI.
//!
//! Ports `components/policy/core/browser/webui/statistics_collector.h` and
//! `.cc`.

use chromium_base::metrics::Histograms;

/// Records how often each button of the policy WebUI was used.
///
/// The C++ records the counts with `base::UmaHistogramCustomCounts`, with the
/// buckets 0 to 51 and 52 buckets in all. `Histograms` keeps the raw samples, so
/// the buckets are not applied here.
pub fn record_policy_ui_button_usage(
    histograms: &Histograms,
    reload_policies_count: u32,
    export_to_json_count: u32,
    copy_to_json_count: u32,
    upload_report_count: u32,
) {
    histograms.record(
        "Enterprise.PolicyUI.ButtonUsage.ReloadPolicies",
        i64::from(reload_policies_count),
    );
    histograms.record(
        "Enterprise.PolicyUI.ButtonUsage.CopyToJson",
        i64::from(copy_to_json_count),
    );
    // Not built for iOS, so the export button is recorded here.
    histograms.record(
        "Enterprise.PolicyUI.ButtonUsage.ExportToJson",
        i64::from(export_to_json_count),
    );
    histograms.record(
        "Enterprise.PolicyUI.ButtonUsage.UploadReport",
        i64::from(upload_report_count),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const RELOAD_POLICIES_HISTOGRAM: &str = "Enterprise.PolicyUI.ButtonUsage.ReloadPolicies";
    const COPY_TO_JSON_HISTOGRAM: &str = "Enterprise.PolicyUI.ButtonUsage.CopyToJson";
    const EXPORT_TO_JSON_HISTOGRAM: &str = "Enterprise.PolicyUI.ButtonUsage.ExportToJson";
    const UPLOAD_REPORT_HISTOGRAM: &str = "Enterprise.PolicyUI.ButtonUsage.UploadReport";

    const RELOAD_POLICIES_COUNT: u32 = 5;
    const EXPORT_TO_JSON_COUNT: u32 = 3;
    const COPY_TO_JSON_COUNT: u32 = 7;
    const UPLOAD_REPORT_COUNT: u32 = 2;
    const ZERO_COUNT: u32 = 0;

    #[test]
    fn record_button_usage() {
        let histograms = Histograms::default();
        record_policy_ui_button_usage(
            &histograms,
            RELOAD_POLICIES_COUNT,
            EXPORT_TO_JSON_COUNT,
            COPY_TO_JSON_COUNT,
            UPLOAD_REPORT_COUNT,
        );
        assert_eq!(
            vec![i64::from(RELOAD_POLICIES_COUNT)],
            histograms.samples(RELOAD_POLICIES_HISTOGRAM)
        );
        assert_eq!(
            vec![i64::from(COPY_TO_JSON_COUNT)],
            histograms.samples(COPY_TO_JSON_HISTOGRAM)
        );
        assert_eq!(
            vec![i64::from(EXPORT_TO_JSON_COUNT)],
            histograms.samples(EXPORT_TO_JSON_HISTOGRAM)
        );
        assert_eq!(
            vec![i64::from(UPLOAD_REPORT_COUNT)],
            histograms.samples(UPLOAD_REPORT_HISTOGRAM)
        );
    }

    #[test]
    fn record_zero_counts() {
        let histograms = Histograms::default();
        record_policy_ui_button_usage(&histograms, ZERO_COUNT, ZERO_COUNT, ZERO_COUNT, ZERO_COUNT);
        assert_eq!(vec![0], histograms.samples(RELOAD_POLICIES_HISTOGRAM));
        assert_eq!(vec![0], histograms.samples(COPY_TO_JSON_HISTOGRAM));
        assert_eq!(vec![0], histograms.samples(EXPORT_TO_JSON_HISTOGRAM));
        assert_eq!(vec![0], histograms.samples(UPLOAD_REPORT_HISTOGRAM));
    }

    #[test]
    fn multiple_records() {
        let histograms = Histograms::default();
        record_policy_ui_button_usage(
            &histograms,
            RELOAD_POLICIES_COUNT,
            EXPORT_TO_JSON_COUNT,
            COPY_TO_JSON_COUNT,
            UPLOAD_REPORT_COUNT,
        );
        record_policy_ui_button_usage(&histograms, ZERO_COUNT, ZERO_COUNT, ZERO_COUNT, ZERO_COUNT);
        assert_eq!(2, histograms.total(RELOAD_POLICIES_HISTOGRAM));
        assert_eq!(
            1,
            histograms.count(RELOAD_POLICIES_HISTOGRAM, i64::from(RELOAD_POLICIES_COUNT))
        );
        assert_eq!(1, histograms.count(RELOAD_POLICIES_HISTOGRAM, 0));
        assert_eq!(2, histograms.total(COPY_TO_JSON_HISTOGRAM));
        assert_eq!(
            1,
            histograms.count(COPY_TO_JSON_HISTOGRAM, i64::from(COPY_TO_JSON_COUNT))
        );
        assert_eq!(1, histograms.count(COPY_TO_JSON_HISTOGRAM, 0));
        assert_eq!(2, histograms.total(EXPORT_TO_JSON_HISTOGRAM));
        assert_eq!(
            1,
            histograms.count(EXPORT_TO_JSON_HISTOGRAM, i64::from(EXPORT_TO_JSON_COUNT))
        );
        assert_eq!(1, histograms.count(EXPORT_TO_JSON_HISTOGRAM, 0));
        assert_eq!(2, histograms.total(UPLOAD_REPORT_HISTOGRAM));
        assert_eq!(
            1,
            histograms.count(UPLOAD_REPORT_HISTOGRAM, i64::from(UPLOAD_REPORT_COUNT))
        );
        assert_eq!(1, histograms.count(UPLOAD_REPORT_HISTOGRAM, 0));
    }
}
