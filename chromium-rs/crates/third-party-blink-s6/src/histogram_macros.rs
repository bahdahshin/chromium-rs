// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/core/accessibility/histogram_macros.h`.
//!
//! The C++ macros cache a pointer to a histogram in a static, and check the
//! sample types at compile time. Here the histogram is looked up by name on
//! each call in `chromium_base::metrics::Histograms`, so there is no cache. The
//! bounds and the bucket count are evaluated, as in C++, but the recorder keeps
//! the sample by name and does not use them. The samples are converted to
//! `i64`; the enum checks of the C++ macros are not needed for that.

/// `UMA_HISTOGRAM_CUSTOM_EXACT_LINEAR(name, sample, min, max, buckets)`,
/// recorded in `$histograms`.
#[macro_export]
macro_rules! uma_histogram_custom_exact_linear {
    ($histograms:expr, $name:expr, $sample:expr, $min:expr, $max:expr, $buckets:expr $(,)?) => {{
        let _ = (&$min, &$max, &$buckets);
        $histograms.record($name, $sample as i64);
    }};
}

#[cfg(test)]
mod tests {
    use chromium_base::metrics::Histograms;

    #[test]
    fn records_the_sample_under_the_name() {
        let histograms = Histograms::default();
        let sample: u32 = 7;
        crate::uma_histogram_custom_exact_linear!(
            histograms,
            "Blink.Test.Exact",
            sample,
            1,
            10,
            11
        );
        crate::uma_histogram_custom_exact_linear!(histograms, "Blink.Test.Exact", 7_i32, 1, 10, 11,);
        assert_eq!(histograms.samples("Blink.Test.Exact"), vec![7, 7]);
        assert_eq!(histograms.count("Blink.Test.Exact", 7), 2);
    }
}
