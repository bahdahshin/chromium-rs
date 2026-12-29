// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `storage/browser/quota/quota_macros.h`.
//!
//! `UMA_HISTOGRAM_MBYTES` is a macro that records `sample / kMBytes` in a custom
//! counts histogram from 1 to 10 TB with 100 buckets. The histogram definition
//! is kept by the C++ macro. The test stand-in records only the sample.

use chromium_base::metrics::Histograms;

/// `UMA_HISTOGRAM_MBYTES(name, sample)`: records `sample / k_mbytes` in the
/// histogram `name`. `k_mbytes` is the `kMBytes` of the caller, which the macro
/// uses from the calling scope.
///
/// The C++ `static_cast<int>` keeps the low 32 bits, which `as i32` does here.
///
/// # Panics
///
/// If `k_mbytes` is zero. In C++ this divides by zero.
pub fn uma_histogram_mbytes(histograms: &Histograms, name: &str, sample: i64, k_mbytes: i64) {
    let megabytes = (sample / k_mbytes) as i32;
    histograms.record(name, i64::from(megabytes));
}

#[cfg(test)]
mod tests {
    use super::*;

    const K_MBYTES: i64 = 1024 * 1024;

    #[test]
    fn records_megabytes() {
        let histograms = Histograms::default();
        uma_histogram_mbytes(&histograms, "Quota.Test", 5 * K_MBYTES + 7, K_MBYTES);
        assert_eq!(histograms.samples("Quota.Test"), [5]);
    }

    #[test]
    fn small_samples_record_zero() {
        let histograms = Histograms::default();
        uma_histogram_mbytes(&histograms, "Quota.Test", 100, K_MBYTES);
        assert_eq!(histograms.samples("Quota.Test"), [0]);
    }

    #[test]
    fn large_quotas_wrap_like_static_cast() {
        let histograms = Histograms::default();
        let sample = (1i64 << 32) + 3;
        uma_histogram_mbytes(&histograms, "Quota.Test", sample, 1);
        assert_eq!(histograms.samples("Quota.Test"), [3]);
    }

    #[test]
    #[should_panic]
    fn zero_megabyte_constant_panics() {
        let histograms = Histograms::default();
        uma_histogram_mbytes(&histograms, "Quota.Test", 1, 0);
    }
}
