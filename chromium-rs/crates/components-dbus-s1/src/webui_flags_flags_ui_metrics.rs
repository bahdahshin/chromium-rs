// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/webui/flags/flags_ui_metrics.h` and `.cc`.
//!
//! The C++ `base::UmaHistogramSparse` is a call to [`Histograms::record`].

use std::collections::BTreeSet;

use chromium_base::metrics::Histograms;
use chromium_base::metrics_hashes::hash_metric_name;

/// `base::HistogramBase::Sample32`, which is an `int32_t`.
pub type Sample32 = i32;

/// Returns the histogram id of a switch or feature name: the low 32 bits of its
/// metric hash.
pub fn get_switch_uma_id(switch_name: &str) -> Sample32 {
    // `static_cast<Sample32>` keeps the low 32 bits of the hash.
    hash_metric_name(switch_name) as Sample32
}

/// The ids of the flags UI metrics that the C++ `testing` namespace exposes.
pub mod testing {
    use super::Sample32;

    /// The id recorded for a switch that has the wrong format.
    pub const BAD_SWITCH_FORMAT_HISTOGRAM_ID: Sample32 = 0;
}

fn report_about_flags_histogram_switches(
    histograms: &Histograms,
    uma_histogram_name: &str,
    switches: &BTreeSet<String>,
) {
    for flag in switches {
        let uma_id = match flag.strip_prefix("--") {
            Some(rest) => {
                // The switch name ends at the first `=`.
                let switch_name = rest.split_once('=').map_or(rest, |(name, _)| name);
                get_switch_uma_id(switch_name)
            }
            // The C++ code calls NOTREACHED() here, which ends the process.
            None => panic!("ReportAboutFlagsHistogram(): flag '{flag}' has incorrect format."),
        };
        histograms.record(uma_histogram_name, i64::from(uma_id));
    }
}

fn report_about_flags_histogram_features(
    histograms: &Histograms,
    uma_histogram_name: &str,
    features: &BTreeSet<String>,
) {
    for feature in features {
        let uma_id = get_switch_uma_id(feature);
        histograms.record(uma_histogram_name, i64::from(uma_id));
    }
}

/// Records the ids of the switches and features, in the histogram
/// `uma_histogram_name`. A switch must start with `--`.
///
/// # Panics
///
/// Panics if a switch does not start with `--`.
pub fn report_about_flags_histogram(
    histograms: &Histograms,
    uma_histogram_name: &str,
    switches: &BTreeSet<String>,
    features: &BTreeSet<String>,
) {
    report_about_flags_histogram_switches(histograms, uma_histogram_name, switches);
    report_about_flags_histogram_features(histograms, uma_histogram_name, features);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(items: &[&str]) -> BTreeSet<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    #[test]
    fn switch_ids_ignore_the_value() {
        let histograms = Histograms::default();
        report_about_flags_histogram(
            &histograms,
            "Flags.Test",
            &set(&["--enable-foo=bar", "--enable-foo"]),
            &set(&[]),
        );
        let id = i64::from(get_switch_uma_id("enable-foo"));
        assert_eq!(histograms.samples("Flags.Test"), vec![id, id]);
    }

    #[test]
    fn features_are_recorded_by_their_name() {
        let histograms = Histograms::default();
        report_about_flags_histogram(&histograms, "Flags.Test", &set(&[]), &set(&["FooFeature"]));
        let id = i64::from(get_switch_uma_id("FooFeature"));
        assert_eq!(histograms.samples("Flags.Test"), vec![id]);
    }

    #[test]
    #[should_panic(expected = "has incorrect format")]
    fn switch_without_dashes_is_rejected() {
        let histograms = Histograms::default();
        report_about_flags_histogram(&histograms, "Flags.Test", &set(&["enable-foo"]), &set(&[]));
    }

    #[test]
    fn bad_switch_format_id_is_zero() {
        assert_eq!(testing::BAD_SWITCH_FORMAT_HISTOGRAM_ID, 0);
    }
}
