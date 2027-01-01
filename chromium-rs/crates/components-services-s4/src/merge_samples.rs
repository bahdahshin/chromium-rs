// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/heap_profiling/public/cpp/merge_samples.{h,cc}`.
//!
//! `base::SamplingHeapProfiler::Sample` is in no crate. Its fields that the
//! merge reads are here: `size`, `total`, `stack` and `resident_total`. The
//! fields `allocator`, `context`, `thread_name` and `tid` are not ported, since
//! their types are in no crate, and the merge does not read them. The stack
//! addresses are `usize`: the C++ compares them as pointers, by address.

use std::collections::BTreeMap;

/// `base::SamplingHeapProfiler::Sample`, without the fields listed above.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sample {
    /// Allocation size.
    pub size: usize,
    /// Total size attributed to the sample.
    pub total: usize,
    /// Call stack of the addresses responsible for the allocation.
    pub stack: Vec<usize>,
    /// Total resident bytes attributed to the sample. `None` if the residency
    /// checks are disabled or unavailable.
    pub resident_total: Option<usize>,
}

impl Sample {
    /// `Sample(size_t size = 0, size_t total = 0)`.
    pub fn new(size: usize, total: usize) -> Self {
        Self {
            size,
            total,
            stack: Vec::new(),
            resident_total: None,
        }
    }
}

/// `heap_profiling::SampleComparator`: two samples are equal if their stacks
/// are equal.
pub struct SampleComparator;

impl SampleComparator {
    /// `SampleComparator::operator()`: `lhs.stack < rhs.stack`.
    pub fn less(&self, lhs: &Sample, rhs: &Sample) -> bool {
        lhs.stack < rhs.stack
    }
}

/// A sample as a key of a `SampleMap`. Keys are ordered by `SampleComparator`.
#[derive(Clone, Debug)]
pub struct SampleKey(pub Sample);

impl SampleKey {
    /// A key for a copy of `sample`.
    pub fn new(sample: &Sample) -> Self {
        Self(sample.clone())
    }
}

impl PartialEq for SampleKey {
    fn eq(&self, other: &Self) -> bool {
        !SampleComparator.less(&self.0, &other.0) && !SampleComparator.less(&other.0, &self.0)
    }
}

impl Eq for SampleKey {}

impl PartialOrd for SampleKey {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SampleKey {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        if SampleComparator.less(&self.0, &other.0) {
            std::cmp::Ordering::Less
        } else if SampleComparator.less(&other.0, &self.0) {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    }
}

/// `heap_profiling::SampleValue`: the sums of the samples that were merged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SampleValue {
    /// Sum of all allocations attributed to this Sample's stack trace.
    pub total: usize,
    /// Count of all allocations attributed to this Sample's stack trace.
    pub count: usize,
    /// Sum of resident bytes across all allocations attributed to this stack.
    /// `None` if any merged sample lacked residency checks.
    pub resident_total: Option<usize>,
}

impl Default for SampleValue {
    /// The C++ `resident_total` starts at 0, not at `std::nullopt`.
    fn default() -> Self {
        Self {
            total: 0,
            count: 0,
            resident_total: Some(0),
        }
    }
}

/// `heap_profiling::SampleMap`.
pub type SampleMap = BTreeMap<SampleKey, SampleValue>;

/// `MergeSamples`: merges samples that have identical stack traces.
pub fn merge_samples(samples: &[Sample]) -> SampleMap {
    let mut results = SampleMap::new();
    for sample in samples {
        // `std::llround` of the quotient, at least 1. A size of 0 gives an
        // infinite or NaN quotient: the float-to-integer cast saturates, and
        // a NaN gives 0, so the count is then at least 1.
        let quotient = (sample.total as f64 / sample.size as f64).round();
        let count = (quotient as usize).max(1);

        // Either update the existing entry or construct a new entry [with
        // default initializer 0].
        let value = results.entry(SampleKey::new(sample)).or_default();
        value.total = value.total.wrapping_add(sample.total);
        value.count = value.count.wrapping_add(count);
        match (sample.resident_total, value.resident_total) {
            (Some(resident), Some(sum)) => {
                value.resident_total = Some(sum.wrapping_add(resident));
            }
            _ => value.resident_total = None,
        }
    }
    results
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sample with the stack `[0x1, addr]`.
    fn sample_with_stack(size: usize, total: usize, second: usize) -> Sample {
        let mut sample = Sample::new(size, total);
        sample.stack = vec![0x1, second];
        sample
    }

    #[test]
    fn merge_samples_test() {
        let sample1 = sample_with_stack(5, 100, 0x2);
        let sample2 = sample_with_stack(6, 102, 0x3);
        let sample3 = sample_with_stack(7, 105, 0x2);
        let samples = vec![sample1.clone(), sample2.clone(), sample3];
        let map = merge_samples(&samples);
        assert_eq!(map.len(), 2);
        let value = map.get(&SampleKey::new(&sample1));
        assert!(value.is_some());
        let value = value.copied().unwrap_or_default();
        assert_eq!(value.count, 35); // 100 / 5 + 105 / 7  = 35
        assert_eq!(value.total, 205);
        let value = map
            .get(&SampleKey::new(&sample2))
            .copied()
            .unwrap_or_default();
        assert_eq!(value.count, 17); // 102 / 6 = 17
        assert_eq!(value.total, 102);
    }

    #[test]
    fn merge_samples_with_residency() {
        let mut sample1 = sample_with_stack(10, 100, 0x2);
        sample1.resident_total = Some(100);
        let mut sample2 = sample_with_stack(10, 200, 0x2);
        sample2.resident_total = Some(0);
        let mut sample3 = sample_with_stack(10, 300, 0x2);
        sample3.resident_total = Some(150);
        let samples = vec![sample1.clone(), sample2, sample3];
        let map = merge_samples(&samples);
        assert_eq!(map.len(), 1);
        let value = map
            .get(&SampleKey::new(&sample1))
            .copied()
            .unwrap_or_default();
        assert_eq!(value.count, 60); // 100/10 + 200/10 + 300/10 = 60
        assert_eq!(value.total, 600);
        assert!(value.resident_total.is_some());
        // resident_total: 100 + 0 + 150 = 250
        assert_eq!(value.resident_total, Some(250));
    }

    #[test]
    fn merge_samples_with_nullopt_residency() {
        let mut sample1 = sample_with_stack(10, 100, 0x2);
        sample1.resident_total = Some(100);
        let sample2 = sample_with_stack(10, 200, 0x2);
        let samples = vec![sample1.clone(), sample2];
        let map = merge_samples(&samples);
        assert_eq!(map.len(), 1);
        let value = map
            .get(&SampleKey::new(&sample1))
            .copied()
            .unwrap_or_default();
        assert_eq!(value.count, 30);
        assert_eq!(value.total, 300);
        assert!(value.resident_total.is_none());
    }
}
