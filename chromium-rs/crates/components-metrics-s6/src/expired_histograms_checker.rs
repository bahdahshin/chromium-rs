// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/expired_histograms_checker.{h,cc}`.

use chromium_base::strings::trim_ascii_whitespace;
use std::collections::BTreeSet;

use chromium_base::metrics_hashes::hash_metric_name_as_32_bits;

/// `base::RecordHistogramChecker`: decides whether a histogram with a given
/// 32-bit name hash is recorded. The base class is not in any crate, so it is
/// a trait here.
pub trait RecordHistogramChecker {
    /// `ShouldRecord(histogram_hash)`.
    fn should_record(&self, histogram_hash: u32) -> bool;
}

/// `metrics::ExpiredHistogramsChecker`.
///
/// Drops the histograms whose hash is in a sorted list of expired hashes,
/// except the names given in an allowlist.
#[derive(Debug, Clone)]
pub struct ExpiredHistogramsChecker<'a> {
    /// The sorted expired hashes. C++ keeps a `raw_span`, which is a borrow
    /// of the caller's array, as this is.
    expired_histogram_hashes: &'a [u32],
    /// Hashes of the expired histograms that should be recorded anyway.
    allowlist: BTreeSet<u32>,
}

impl<'a> ExpiredHistogramsChecker<'a> {
    /// Takes a sorted array of histogram hashes in ascending order and a list
    /// of explicitly allowed histogram names as a comma-separated string.
    pub fn new(expired_histogram_hashes: &'a [u32], allowlist_str: &str) -> Self {
        let mut checker = Self {
            expired_histogram_hashes,
            allowlist: BTreeSet::new(),
        };
        checker.init_allowlist(allowlist_str);
        checker
    }

    /// Fills `allowlist` with the hashes of the names in `allowlist_str`.
    /// `base::SplitStringPiece` with `TRIM_WHITESPACE` and `SPLIT_WANT_NONEMPTY`:
    /// names are split at commas, trimmed, and empty names are skipped.
    fn init_allowlist(&mut self, allowlist_str: &str) {
        for name in allowlist_str
            .split(',')
            .map(trim_ascii_whitespace)
            .filter(|name| !name.is_empty())
        {
            self.allowlist.insert(hash_metric_name_as_32_bits(name));
        }
    }
}

impl RecordHistogramChecker for ExpiredHistogramsChecker<'_> {
    fn should_record(&self, histogram_hash: u32) -> bool {
        // If histogram is explicitly allowed then it should always be recorded.
        if self.allowlist.contains(&histogram_hash) {
            return true;
        }
        self.expired_histogram_hashes
            .binary_search(&histogram_hash)
            .is_err()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_test() {
        let expired_hashes = [1_u32, 2, 3];
        let allowlist_str = "";
        let checker = ExpiredHistogramsChecker::new(&expired_hashes, allowlist_str);
        assert!(checker.should_record(0));
        assert!(!checker.should_record(3));
    }

    #[test]
    fn allowlist_test() {
        let hist1 = "hist1";
        let hist2 = "hist2";
        let hist3 = "hist3";
        let hist4 = "hist4";
        let expired_hashes = [
            hash_metric_name_as_32_bits(hist1),
            hash_metric_name_as_32_bits(hist2),
        ];
        let allowlist_str = format!("{hist2},{hist4}");
        let checker = ExpiredHistogramsChecker::new(&expired_hashes, &allowlist_str);
        assert!(!checker.should_record(hash_metric_name_as_32_bits(hist1)));
        assert!(checker.should_record(hash_metric_name_as_32_bits(hist2)));
        assert!(checker.should_record(hash_metric_name_as_32_bits(hist3)));
        assert!(checker.should_record(hash_metric_name_as_32_bits(hist4)));
    }
}
