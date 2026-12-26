// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/metrics/public/cpp/ukm_recorder_impl_utils.h` and `.cc`.
//!
//! The `DVLOG` line of `RecordDroppedEntry` is not ported: it only logs.

use crate::uma::record;

/// `ukm::DroppedDataReason`. The discriminants are the values that the
/// histograms record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum DroppedDataReason {
    NotDropped = 0,
    RecordingDisabled = 1,
    MaxHit = 2,
    DeprecatedNotWhitelisted = 3,
    UnsupportedUrlScheme = 4,
    SampledOut = 5,
    ExtensionUrlsDisabled = 6,
    ExtensionNotSynced = 7,
    NotMatched = 8,
    EmptyUrl = 9,
    // REJECTED_BY_FILTER = 10 is not used anymore.
    SamplingUnconfigured = 11,
    MsbbConsentDisabled = 12,
    AppsConsentDisabled = 13,
    ExtensionUrlInvalid = 14,
    // RECORDING_DISABLED_REDUCE_ADDENTRYIPC = 15 is not used anymore.
    /// Captures dropped entries due to the per-source entry limit.
    MaxPerSourceHit = 16,
    /// Must stay one greater than the highest value above, retired ones
    /// included.
    NumDroppedDataReasons = 17,
}

/// `ukm::RecordDroppedEntry`.
///
/// The hash is truncated to 31 bits, so that it is a valid histogram sample.
pub fn record_dropped_entry(event_hash: u64, reason: DroppedDataReason) {
    let value = i64::from((event_hash & 0x7fff_ffff) as u32);

    record("UKM.Entries.Dropped.ByEntryHash", value);

    // The unsplit histogram would be dominated by RECORDING_DISABLED, so the
    // reasons that are interesting for data quality are also recorded apart.
    match reason {
        DroppedDataReason::MaxHit => record("UKM.Entries.Dropped.MaxHit.ByEntryHash", value),
        DroppedDataReason::SampledOut => {
            record("UKM.Entries.Dropped.SampledOut.ByEntryHash", value)
        }
        DroppedDataReason::MaxPerSourceHit => {
            record("UKM.Entries.Dropped.MaxPerSourceHit.ByEntryHash", value)
        }
        _ => {}
    }

    record("UKM.Entries.Dropped", reason as i32 as i64);
}

/// `ukm::RecordDroppedWebDXFeaturesSet`.
pub fn record_dropped_web_dx_features_set(reason: DroppedDataReason) {
    record("UKM.WebDXFeatureSets.Dropped", reason as i32 as i64);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::uma::histograms;

    #[test]
    fn dropped_entry_is_recorded_in_all_histograms() {
        record_dropped_entry(0xffff_ffff_0000_0042, DroppedDataReason::MaxHit);
        let h = histograms();
        assert_eq!(vec![0x42], h.samples("UKM.Entries.Dropped.ByEntryHash"));
        assert_eq!(
            vec![0x42],
            h.samples("UKM.Entries.Dropped.MaxHit.ByEntryHash")
        );
        assert_eq!(vec![2], h.samples("UKM.Entries.Dropped"));
        assert_eq!(0, h.total("UKM.Entries.Dropped.SampledOut.ByEntryHash"));
    }

    #[test]
    fn hash_is_truncated_to_31_bits() {
        record_dropped_entry(u64::MAX, DroppedDataReason::SampledOut);
        assert_eq!(
            vec![0x7fff_ffff],
            histograms().samples("UKM.Entries.Dropped.ByEntryHash")
        );
        assert_eq!(
            vec![0x7fff_ffff],
            histograms().samples("UKM.Entries.Dropped.SampledOut.ByEntryHash")
        );
    }

    #[test]
    fn web_dx_features_set_is_recorded() {
        record_dropped_web_dx_features_set(DroppedDataReason::EmptyUrl);
        assert_eq!(
            vec![9],
            histograms().samples("UKM.WebDXFeatureSets.Dropped")
        );
        assert_eq!(17, DroppedDataReason::NumDroppedDataReasons as i32);
    }
}
