// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `skia/ext/skia_histogram.h` and `.cc`.
//!
//! The C++ caches a histogram pointer in an atomic for each call site. That
//! cache is not observable, so it is left out: each function records the
//! sample with [`Histograms`]. The bucket parameters of the C++ factories
//! define the histogram, which [`Histograms`] does not model; they are taken
//! as arguments and not used.
//!
//! The `SK_HISTOGRAM_*` macros of the C++ header prefix the name with
//! `"Skia."` and call one of the functions; the `sk_histogram_*` functions
//! below do the same.

use chromium_base::metrics::Histograms;

/// `skia::HistogramBoolean`.
pub fn histogram_boolean(histograms: &Histograms, name: &str, sample: bool) {
    histograms.record(name, i64::from(sample));
}

/// `skia::HistogramEnumeration`. `enum_size` defines the buckets only.
pub fn histogram_enumeration(histograms: &Histograms, name: &str, sample: i32, _enum_size: i32) {
    histograms.record(name, i64::from(sample));
}

/// `skia::HistogramExactLinear`. `value_max` defines the buckets only.
pub fn histogram_exact_linear(histograms: &Histograms, name: &str, sample: i32, _value_max: i32) {
    histograms.record(name, i64::from(sample));
}

/// `skia::HistogramCustomExactLinear`. The bucket parameters define the
/// buckets only.
pub fn histogram_custom_exact_linear(
    histograms: &Histograms,
    name: &str,
    sample: i32,
    _value_min: i32,
    _value_max: i32,
    _bucket_count: usize,
) {
    histograms.record(name, i64::from(sample));
}

/// `skia::HistogramMemoryKB`.
pub fn histogram_memory_kb(histograms: &Histograms, name: &str, sample: i32) {
    histograms.record(name, i64::from(sample));
}

/// `skia::HistogramCustomCounts`. The bucket parameters define the buckets
/// only.
pub fn histogram_custom_counts(
    histograms: &Histograms,
    name: &str,
    sample: i32,
    _min_count: i32,
    _max_count: i32,
    _bucket_count: usize,
) {
    histograms.record(name, i64::from(sample));
}

/// `skia::HistogramCustomMicrosecondsTimes`. The bucket parameters define the
/// buckets only.
pub fn histogram_custom_microseconds_times(
    histograms: &Histograms,
    name: &str,
    sample_usec: i64,
    _min_usec: u32,
    _max_usec: u32,
    _bucket_count: usize,
) {
    histograms.record(name, sample_usec);
}

/// `SK_HISTOGRAM_BOOLEAN(name, sample)`: records `"Skia." + name`.
pub fn sk_histogram_boolean(histograms: &Histograms, name: &str, sample: bool) {
    histogram_boolean(histograms, &skia_name(name), sample);
}

/// `SK_HISTOGRAM_ENUMERATION(name, sample, enum_size)`.
pub fn sk_histogram_enumeration(histograms: &Histograms, name: &str, sample: i32, enum_size: i32) {
    histogram_enumeration(histograms, &skia_name(name), sample, enum_size);
}

/// `SK_HISTOGRAM_EXACT_LINEAR(name, sample, value_max)`.
pub fn sk_histogram_exact_linear(histograms: &Histograms, name: &str, sample: i32, value_max: i32) {
    histogram_exact_linear(histograms, &skia_name(name), sample, value_max);
}

/// `SK_HISTOGRAM_CUSTOM_EXACT_LINEAR(name, sample, value_min, value_max,
/// bucket_count)`.
pub fn sk_histogram_custom_exact_linear(
    histograms: &Histograms,
    name: &str,
    sample: i32,
    value_min: i32,
    value_max: i32,
    bucket_count: usize,
) {
    histogram_custom_exact_linear(
        histograms,
        &skia_name(name),
        sample,
        value_min,
        value_max,
        bucket_count,
    );
}

/// `SK_HISTOGRAM_MEMORY_KB(name, sample)`.
pub fn sk_histogram_memory_kb(histograms: &Histograms, name: &str, sample: i32) {
    histogram_memory_kb(histograms, &skia_name(name), sample);
}

/// `SK_HISTOGRAM_CUSTOM_COUNTS(name, sample, min_count, max_count,
/// bucket_count)`.
pub fn sk_histogram_custom_counts(
    histograms: &Histograms,
    name: &str,
    sample: i32,
    min_count: i32,
    max_count: i32,
    bucket_count: usize,
) {
    histogram_custom_counts(
        histograms,
        &skia_name(name),
        sample,
        min_count,
        max_count,
        bucket_count,
    );
}

/// `SK_HISTOGRAM_CUSTOM_MICROSECONDS_TIMES(name, sample_usec, min_usec,
/// max_usec, bucket_count)`.
pub fn sk_histogram_custom_microseconds_times(
    histograms: &Histograms,
    name: &str,
    sample_usec: i64,
    min_usec: u32,
    max_usec: u32,
    bucket_count: usize,
) {
    histogram_custom_microseconds_times(
        histograms,
        &skia_name(name),
        sample_usec,
        min_usec,
        max_usec,
        bucket_count,
    );
}

/// The name the macros give a histogram: `"Skia." name`.
fn skia_name(name: &str) -> String {
    format!("Skia.{name}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boolean_records_zero_or_one() {
        let histograms = Histograms::default();
        histogram_boolean(&histograms, "Skia.Flag", true);
        histogram_boolean(&histograms, "Skia.Flag", false);
        assert_eq!(histograms.samples("Skia.Flag"), vec![1, 0]);
    }

    #[test]
    fn macros_prefix_the_name_with_skia() {
        let histograms = Histograms::default();
        sk_histogram_boolean(&histograms, "Flag", true);
        sk_histogram_enumeration(&histograms, "Kind", 3, 5);
        sk_histogram_exact_linear(&histograms, "Linear", 7, 10);
        sk_histogram_custom_exact_linear(&histograms, "CustomLinear", 2, 1, 4, 4);
        sk_histogram_memory_kb(&histograms, "Memory", 1200);
        sk_histogram_custom_counts(&histograms, "Counts", 9, 1, 100, 10);
        sk_histogram_custom_microseconds_times(&histograms, "Time", 1500, 1, 10_000, 50);
        assert_eq!(histograms.samples("Skia.Flag"), vec![1]);
        assert_eq!(histograms.samples("Skia.Kind"), vec![3]);
        assert_eq!(histograms.samples("Skia.Linear"), vec![7]);
        assert_eq!(histograms.samples("Skia.CustomLinear"), vec![2]);
        assert_eq!(histograms.samples("Skia.Memory"), vec![1200]);
        assert_eq!(histograms.samples("Skia.Counts"), vec![9]);
        assert_eq!(histograms.samples("Skia.Time"), vec![1500]);
        assert!(histograms.samples("Flag").is_empty());
    }

    #[test]
    fn microseconds_keep_the_full_64_bit_sample() {
        let histograms = Histograms::default();
        histogram_custom_microseconds_times(&histograms, "T", -5, 1, 2, 3);
        assert_eq!(histograms.samples("T"), vec![-5]);
    }
}
