// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/metrics/address_data_cleaner_metrics.h`
//! and `.cc`.

use chromium_base::metrics::Histograms;

/// `UmaHistogramCounts100`: the C++ takes an `int`, so a larger count is
/// truncated to `int` before it is recorded.
fn record_counts_100(histograms: &Histograms, name: &str, count: usize) {
    histograms.record(name, i64::from(count as i32));
}

/// `LogNumberOfProfilesConsideredForDedupe`.
pub fn log_number_of_profiles_considered_for_dedupe(
    histograms: &Histograms,
    num_considered: usize,
) {
    record_counts_100(
        histograms,
        "Autofill.NumberOfProfilesConsideredForDedupe",
        num_considered,
    );
}

/// `LogNumberOfProfilesRemovedDuringDedupe`.
pub fn log_number_of_profiles_removed_during_dedupe(histograms: &Histograms, num_removed: usize) {
    record_counts_100(
        histograms,
        "Autofill.NumberOfProfilesRemovedDuringDedupe",
        num_removed,
    );
}

/// `LogNumberOfAddressesDeletedForDisuse`.
pub fn log_number_of_addresses_deleted_for_disuse(histograms: &Histograms, num_profiles: usize) {
    record_counts_100(
        histograms,
        "Autofill.AddressesDeletedForDisuse",
        num_profiles,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_each_count_under_its_histogram() {
        let histograms = Histograms::default();
        log_number_of_profiles_considered_for_dedupe(&histograms, 7);
        log_number_of_profiles_removed_during_dedupe(&histograms, 2);
        log_number_of_addresses_deleted_for_disuse(&histograms, 3);
        assert_eq!(
            histograms.samples("Autofill.NumberOfProfilesConsideredForDedupe"),
            vec![7]
        );
        assert_eq!(
            histograms.samples("Autofill.NumberOfProfilesRemovedDuringDedupe"),
            vec![2]
        );
        assert_eq!(
            histograms.samples("Autofill.AddressesDeletedForDisuse"),
            vec![3]
        );
    }
}
