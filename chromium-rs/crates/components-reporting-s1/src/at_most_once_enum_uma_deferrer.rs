// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/page_load_metrics/browser/observers/use_counter/at_most_once_enum_uma_deferrer.h`
//! and `.cc`.
//!
//! The histograms are the [`Histograms`] of `chromium-base`, which stand in
//! for `base::HistogramBase`. The C++ `GetHistogramExactLinear` makes a linear
//! histogram; here the returned [`LinearHistogram`] records its samples into
//! the same `Histograms`.
//!
//! Differences from the C++:
//! - The enumeration type is a trait, [`UmaEnumeration`], which gives the
//!   value of a sample and its `kMaxValue`.
//! - The bitset of `kMaxValue + 1` bits is a `Vec<bool>` of that length.
//! - `AtMostOnceEnumUmaDeferrer::new` takes the `Histograms` to record into,
//!   where the C++ finds the histogram by name.

use std::marker::PhantomData;

use chromium_base::metrics::Histograms;

/// A C++ enumeration with a `kMaxValue`, which the histogram functions take.
pub trait UmaEnumeration: Copy {
    /// `T::kMaxValue`: the largest value of the enumeration.
    const MAX_VALUE: usize;

    /// The numeric value of the sample.
    fn sample_value(self) -> usize;

    /// The sample with the numeric value `value`, if there is one.
    fn from_sample_value(value: usize) -> Option<Self>;
}

/// `base::HistogramBase` of a linear histogram, as `GetHistogramExactLinear`
/// makes it: the samples go to the histogram named `name`.
#[derive(Clone, Debug)]
pub struct LinearHistogram {
    histograms: Histograms,
    name: String,
    exclusive_max: i32,
}

impl LinearHistogram {
    /// `internal::GetHistogramExactLinear`: the histogram `name` with the
    /// samples below `exclusive_max`.
    pub fn get_histogram_exact_linear(
        histograms: &Histograms,
        name: &str,
        exclusive_max: i32,
    ) -> Self {
        Self {
            histograms: histograms.clone(),
            name: name.to_string(),
            exclusive_max,
        }
    }

    /// Returns the upper bound of the samples, exclusive.
    pub fn exclusive_max(&self) -> i32 {
        self.exclusive_max
    }

    /// `HistogramBase::Add`: records `sample`.
    pub fn add(&self, sample: i32) {
        self.histograms.record(&self.name, i64::from(sample));
    }
}

/// `internal::GetHistogramEnumeration<T>`: the histogram of the enumeration
/// `T`, whose samples are below `kMaxValue + 1`.
pub fn get_histogram_enumeration<T: UmaEnumeration>(
    histograms: &Histograms,
    name: &str,
) -> LinearHistogram {
    // `kMaxValue` must fit in an `int`, with room for the exclusive bound.
    assert!(T::MAX_VALUE <= (i32::MAX - 1) as usize);
    LinearHistogram::get_histogram_exact_linear(histograms, name, (T::MAX_VALUE + 1) as i32)
}

/// `internal::UmaHistogramEnumeration<T>`: records `sample` into `histogram`.
pub fn uma_histogram_enumeration<T: UmaEnumeration>(histogram: &LinearHistogram, sample: T) {
    debug_assert!(sample.sample_value() <= T::MAX_VALUE);
    histogram.add(sample.sample_value() as i32);
}

/// `AtMostOnceEnumUmaDeferrer<T>`: records each sample of the enumeration at
/// most once. Samples that come before [`AtMostOnceEnumUmaDeferrer::disable_defer_and_flush`]
/// are deferred, and recorded then.
pub struct AtMostOnceEnumUmaDeferrer<T: UmaEnumeration> {
    histogram: LinearHistogram,
    should_defer: bool,
    // One bit for each value of the enumeration, from zero to `kMaxValue`.
    recorded_or_deferred: Vec<bool>,
    _sample: PhantomData<T>,
}

impl<T: UmaEnumeration> AtMostOnceEnumUmaDeferrer<T> {
    /// Creates a deferrer for the histogram `histogram_name`.
    pub fn new(histograms: &Histograms, histogram_name: &str) -> Self {
        Self {
            histogram: get_histogram_enumeration::<T>(histograms, histogram_name),
            should_defer: true,
            recorded_or_deferred: vec![false; T::MAX_VALUE + 1],
            _sample: PhantomData,
        }
    }

    /// Changes the state from deferred to not deferred, and records the deferred
    /// samples, in the order of their values.
    ///
    /// The order of the samples before this call is not kept: they are recorded
    /// by value.
    pub fn disable_defer_and_flush(&mut self) {
        if !self.should_defer {
            return;
        }
        self.should_defer = false;
        for (sample_value, recorded) in self.recorded_or_deferred.iter().enumerate() {
            if *recorded {
                self.histogram.add(sample_value as i32);
            }
        }
    }

    /// Records `sample`, or defers it until the flush. A sample that is already
    /// recorded or deferred is ignored.
    pub fn record_or_defer(&mut self, sample: T) {
        debug_assert!(sample.sample_value() <= T::MAX_VALUE);
        let sample_value = sample.sample_value();
        let Some(bit) = self.recorded_or_deferred.get_mut(sample_value) else {
            return;
        };
        if *bit {
            return;
        }
        *bit = true;
        if !self.should_defer {
            uma_histogram_enumeration(&self.histogram, sample);
        }
    }

    /// Returns true if `record_or_defer` was called for `sample`.
    pub fn is_recorded_or_deferred(&self, sample: T) -> bool {
        debug_assert!(sample.sample_value() <= T::MAX_VALUE);
        self.recorded_or_deferred
            .get(sample.sample_value())
            .copied()
            .unwrap_or(false)
    }

    /// Returns the samples that are recorded or deferred, in the order of their
    /// values.
    pub fn get_recorded_values(&self) -> Vec<T> {
        self.recorded_or_deferred
            .iter()
            .enumerate()
            .filter(|(_, recorded)| **recorded)
            .filter_map(|(sample_value, _)| T::from_sample_value(sample_value))
            .collect()
    }

    /// Returns the bits of the samples that are recorded or deferred. For
    /// checks only.
    pub fn recorded_or_deferred(&self) -> Vec<bool> {
        self.recorded_or_deferred.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `UmaHistogramTestingEnum`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum UmaHistogramTestingEnum {
        First = 0,
        Second = 1,
        Third = 2,
    }

    impl UmaEnumeration for UmaHistogramTestingEnum {
        const MAX_VALUE: usize = 2;

        fn sample_value(self) -> usize {
            self as usize
        }

        fn from_sample_value(value: usize) -> Option<Self> {
            match value {
                0 => Some(Self::First),
                1 => Some(Self::Second),
                2 => Some(Self::Third),
                _ => None,
            }
        }
    }

    /// `base::Bucket` of `HistogramTester::GetAllSamples`: a value and its
    /// count, in the order of the values.
    fn all_samples(histograms: &Histograms, name: &str) -> Vec<(i64, usize)> {
        let mut buckets: Vec<(i64, usize)> = Vec::new();
        let mut samples = histograms.samples(name);
        samples.sort_unstable();
        for sample in samples {
            match buckets.last_mut() {
                Some((value, count)) if *value == sample => *count += 1,
                _ => buckets.push((sample, 1)),
            }
        }
        buckets
    }

    #[test]
    fn single_sample() {
        let histogram = "Testing.UMA.HistogramEnumeration";
        let histograms = Histograms::default();
        let mut deferrer =
            AtMostOnceEnumUmaDeferrer::<UmaHistogramTestingEnum>::new(&histograms, histogram);

        // Not recorded before disable_defer_and_flush.
        deferrer.record_or_defer(UmaHistogramTestingEnum::Third);
        let expected_0: Vec<(i64, usize)> = Vec::new();
        assert_eq!(expected_0, all_samples(&histograms, histogram));

        deferrer.record_or_defer(UmaHistogramTestingEnum::First);
        assert_eq!(expected_0, all_samples(&histograms, histogram));

        // Not recorded again, when already recorded or deferred.
        deferrer.record_or_defer(UmaHistogramTestingEnum::First);
        assert_eq!(expected_0, all_samples(&histograms, histogram));

        deferrer.disable_defer_and_flush();

        // Effect of the flush.
        let expected_1 = vec![(0, 1), (2, 1)];
        assert_eq!(expected_1, all_samples(&histograms, histogram));

        // Recorded at once after disable_defer_and_flush.
        deferrer.record_or_defer(UmaHistogramTestingEnum::Second);
        let expected_2 = vec![(0, 1), (1, 1), (2, 1)];
        assert_eq!(expected_2, all_samples(&histograms, histogram));

        // Not recorded again, when already recorded.
        deferrer.record_or_defer(UmaHistogramTestingEnum::Second);
        assert_eq!(expected_2, all_samples(&histograms, histogram));
    }

    #[test]
    fn flush_twice_records_once() {
        let histogram = "Testing.UMA.Twice";
        let histograms = Histograms::default();
        let mut deferrer =
            AtMostOnceEnumUmaDeferrer::<UmaHistogramTestingEnum>::new(&histograms, histogram);
        deferrer.record_or_defer(UmaHistogramTestingEnum::Second);
        deferrer.disable_defer_and_flush();
        deferrer.disable_defer_and_flush();
        assert_eq!(vec![(1, 1)], all_samples(&histograms, histogram));
    }

    #[test]
    fn recorded_values_and_bits() {
        let histograms = Histograms::default();
        let mut deferrer =
            AtMostOnceEnumUmaDeferrer::<UmaHistogramTestingEnum>::new(&histograms, "Bits");
        assert!(deferrer.get_recorded_values().is_empty());
        deferrer.record_or_defer(UmaHistogramTestingEnum::Third);
        deferrer.record_or_defer(UmaHistogramTestingEnum::First);
        assert!(deferrer.is_recorded_or_deferred(UmaHistogramTestingEnum::Third));
        assert!(!deferrer.is_recorded_or_deferred(UmaHistogramTestingEnum::Second));
        assert_eq!(
            deferrer.get_recorded_values(),
            vec![
                UmaHistogramTestingEnum::First,
                UmaHistogramTestingEnum::Third
            ]
        );
        assert_eq!(deferrer.recorded_or_deferred(), vec![true, false, true]);
    }
}
