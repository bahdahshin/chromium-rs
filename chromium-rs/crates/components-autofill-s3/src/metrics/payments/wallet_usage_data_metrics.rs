// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/metrics/payments/wallet_usage_data_metrics.h`
//! and `.cc`.

use chromium_base::metrics::Histograms;

/// `LogStoredVirtualCardUsageCount(usage_data_size)`: records how many virtual
/// card usage data entries are stored, in
/// `Autofill.VirtualCardUsageData.StoredUsageDataCount`.
///
/// The C++ takes the size of the container. The container type is not in this
/// crate, so the caller passes the size.
pub fn log_stored_virtual_card_usage_count(histograms: &Histograms, usage_data_size: usize) {
    histograms.record(
        "Autofill.VirtualCardUsageData.StoredUsageDataCount",
        i64::try_from(usage_data_size).unwrap_or(i64::MAX),
    );
}

/// `LogSyncedVirtualCardUsageDataBeingValid(valid)`: records whether the synced
/// virtual card usage data is valid, in
/// `Autofill.VirtualCardUsageData.SyncedUsageDataBeingValid`.
pub fn log_synced_virtual_card_usage_data_being_valid(histograms: &Histograms, valid: bool) {
    histograms.record(
        "Autofill.VirtualCardUsageData.SyncedUsageDataBeingValid",
        i64::from(valid),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_count_is_recorded() {
        let histograms = Histograms::default();
        log_stored_virtual_card_usage_count(&histograms, 2);
        assert_eq!(
            histograms.count("Autofill.VirtualCardUsageData.StoredUsageDataCount", 2),
            1
        );
    }

    #[test]
    fn validity_is_recorded_as_a_boolean() {
        let histograms = Histograms::default();
        log_synced_virtual_card_usage_data_being_valid(&histograms, false);
        assert_eq!(
            histograms.samples("Autofill.VirtualCardUsageData.SyncedUsageDataBeingValid"),
            vec![0]
        );
    }
}
