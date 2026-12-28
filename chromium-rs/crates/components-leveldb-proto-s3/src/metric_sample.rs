// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/serialization/metric_sample.{h,cc}`: one metric
//! sample (a crash, a histogram, a sparse or linear histogram, or a user
//! action) and its text serialization.
//!
//! The names and serialized strings are byte strings, as the C++ `std::string`
//! values are, so they are `&[u8]` and `Vec<u8>`.
//!
//! The C++ `ToString()` is [`MetricSample::to_serialized`]. The C++ `CHECK`
//! failures of the getters are panics.

use chromium_base::strings::string_to_int;

/// `MetricSample::SampleType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SampleType {
    Crash,
    Histogram,
    LinearHistogram,
    SparseHistogram,
    UserAction,
}

/// `metrics::MetricSample`. Use one of the constructors of this type, such as
/// [`MetricSample::histogram_sample`], instead of [`MetricSample::new`] where
/// possible.
#[derive(Debug, PartialEq, Eq)]
pub struct MetricSample {
    sample_type: SampleType,
    name: Vec<u8>,
    sample: i32,
    min: i32,
    max: i32,
    bucket_count: i32,
    num_samples: i32,
}

impl MetricSample {
    /// The constructor of `MetricSample`, exposed for the builders below.
    pub fn new(
        sample_type: SampleType,
        metric_name: &[u8],
        sample: i32,
        min: i32,
        max: i32,
        bucket_count: i32,
        num_samples: i32,
    ) -> Self {
        Self {
            sample_type,
            name: metric_name.to_vec(),
            sample,
            min,
            max,
            bucket_count,
            num_samples,
        }
    }

    /// `IsValid`: true if the sample can be serialized without ambiguity. The
    /// name must not be empty, contain a space or contain a NUL byte.
    ///
    /// Filter bad samples with this before serializing them.
    pub fn is_valid(&self) -> bool {
        !self.name.contains(&b' ') && !self.name.contains(&0) && !self.name.is_empty()
    }

    /// `type()`.
    pub fn sample_type(&self) -> SampleType {
        self.sample_type
    }

    /// `name()`.
    pub fn name(&self) -> &[u8] {
        &self.name
    }

    /// `num_samples()`.
    pub fn num_samples(&self) -> i32 {
        self.num_samples
    }

    /// `sample()`.
    ///
    /// # Panics
    ///
    /// Panics for a user action or a crash sample, where the C++ `CHECK` fails.
    pub fn sample(&self) -> i32 {
        assert_ne!(self.sample_type, SampleType::UserAction);
        assert_ne!(self.sample_type, SampleType::Crash);
        self.sample
    }

    /// `min()`.
    ///
    /// # Panics
    ///
    /// Panics for any sample that is not a histogram.
    pub fn min(&self) -> i32 {
        assert_eq!(self.sample_type, SampleType::Histogram);
        self.min
    }

    /// `max()`.
    ///
    /// # Panics
    ///
    /// Panics for a crash, a user action or a sparse histogram sample.
    pub fn max(&self) -> i32 {
        assert_ne!(self.sample_type, SampleType::Crash);
        assert_ne!(self.sample_type, SampleType::UserAction);
        assert_ne!(self.sample_type, SampleType::SparseHistogram);
        self.max
    }

    /// `bucket_count()`.
    ///
    /// # Panics
    ///
    /// Panics for any sample that is not a histogram.
    pub fn bucket_count(&self) -> i32 {
        assert_eq!(self.sample_type, SampleType::Histogram);
        self.bucket_count
    }

    /// `ToString()`: the serialized sample. The serialized message of each type:
    ///
    /// - crash: `crash\0name\0`
    /// - user action: `useraction\0name\0`
    /// - histogram: `histogram\0name sample min max bucket_count\0`
    /// - sparse histogram: `sparsehistogram\0name sample\0`
    /// - linear histogram: `linearhistogram\0name sample max\0`
    ///
    /// If `num_samples` is not 1, each type has ` num_samples` immediately
    /// before the final NUL byte.
    ///
    /// As in the C++ `%s` format, the name is written up to its first NUL byte.
    pub fn to_serialized(&self) -> Vec<u8> {
        let samples = if self.num_samples == 1 {
            String::new()
        } else {
            format!(" {}", self.num_samples)
        };
        let name = c_string_part(&self.name);
        let mut out: Vec<u8> = Vec::new();
        match self.sample_type {
            SampleType::Crash => {
                out.extend_from_slice(b"crash\0");
                out.extend_from_slice(name);
                out.extend_from_slice(samples.as_bytes());
            }
            SampleType::SparseHistogram => {
                out.extend_from_slice(b"sparsehistogram\0");
                out.extend_from_slice(name);
                out.extend_from_slice(format!(" {}{}", self.sample, samples).as_bytes());
            }
            SampleType::LinearHistogram => {
                out.extend_from_slice(b"linearhistogram\0");
                out.extend_from_slice(name);
                out.extend_from_slice(
                    format!(" {} {}{}", self.sample, self.max, samples).as_bytes(),
                );
            }
            SampleType::Histogram => {
                out.extend_from_slice(b"histogram\0");
                out.extend_from_slice(name);
                out.extend_from_slice(
                    format!(
                        " {} {} {} {}{}",
                        self.sample, self.min, self.max, self.bucket_count, samples
                    )
                    .as_bytes(),
                );
            }
            SampleType::UserAction => {
                out.extend_from_slice(b"useraction\0");
                out.extend_from_slice(name);
                out.extend_from_slice(samples.as_bytes());
            }
        }
        out.push(0);
        out
    }

    /// `CrashSample`: builds a crash sample.
    pub fn crash_sample(crash_name: &[u8], num_samples: i32) -> Box<Self> {
        Box::new(Self::new(
            SampleType::Crash,
            crash_name,
            0,
            0,
            0,
            0,
            num_samples,
        ))
    }

    /// `ParseCrash`: deserializes a crash sample from its name and an optional
    /// count, separated by a space.
    pub fn parse_crash(serialized: &[u8]) -> Option<Box<Self>> {
        let (name, num_samples) = parse_name_and_count(serialized)?;
        Some(Self::crash_sample(name, num_samples))
    }

    /// `HistogramSample`: builds a histogram sample.
    pub fn histogram_sample(
        histogram_name: &[u8],
        sample: i32,
        min: i32,
        max: i32,
        bucket_count: i32,
        num_samples: i32,
    ) -> Box<Self> {
        Box::new(Self::new(
            SampleType::Histogram,
            histogram_name,
            sample,
            min,
            max,
            bucket_count,
            num_samples,
        ))
    }

    /// `ParseHistogram`: deserializes a histogram sample.
    pub fn parse_histogram(serialized: &[u8]) -> Option<Box<Self>> {
        let parts = split_on_space(serialized);
        if parts.len() != 5 && parts.len() != 6 {
            return None;
        }
        if parts[0].is_empty() {
            return None;
        }
        let sample = parse_int(parts[1])?;
        let min = parse_int(parts[2])?;
        let max = parse_int(parts[3])?;
        let bucket_count = parse_int(parts[4])?;
        let num_samples = parse_optional_count(&parts, 5)?;
        Some(Self::histogram_sample(
            parts[0],
            sample,
            min,
            max,
            bucket_count,
            num_samples,
        ))
    }

    /// `SparseHistogramSample`: builds a sparse histogram sample.
    pub fn sparse_histogram_sample(
        histogram_name: &[u8],
        sample: i32,
        num_samples: i32,
    ) -> Box<Self> {
        Box::new(Self::new(
            SampleType::SparseHistogram,
            histogram_name,
            sample,
            0,
            0,
            0,
            num_samples,
        ))
    }

    /// `ParseSparseHistogram`: deserializes a sparse histogram sample.
    pub fn parse_sparse_histogram(serialized: &[u8]) -> Option<Box<Self>> {
        let parts = split_on_space(serialized);
        if parts.len() != 2 && parts.len() != 3 {
            return None;
        }
        if parts[0].is_empty() {
            return None;
        }
        let sample = parse_int(parts[1])?;
        let num_samples = parse_optional_count(&parts, 2)?;
        Some(Self::sparse_histogram_sample(parts[0], sample, num_samples))
    }

    /// `LinearHistogramSample`: builds a linear histogram sample.
    pub fn linear_histogram_sample(
        histogram_name: &[u8],
        sample: i32,
        max: i32,
        num_samples: i32,
    ) -> Box<Self> {
        Box::new(Self::new(
            SampleType::LinearHistogram,
            histogram_name,
            sample,
            0,
            max,
            0,
            num_samples,
        ))
    }

    /// `ParseLinearHistogram`: deserializes a linear histogram sample.
    pub fn parse_linear_histogram(serialized: &[u8]) -> Option<Box<Self>> {
        let parts = split_on_space(serialized);
        if parts.len() != 3 && parts.len() != 4 {
            return None;
        }
        if parts[0].is_empty() {
            return None;
        }
        let sample = parse_int(parts[1])?;
        let max = parse_int(parts[2])?;
        let num_samples = parse_optional_count(&parts, 3)?;
        Some(Self::linear_histogram_sample(
            parts[0],
            sample,
            max,
            num_samples,
        ))
    }

    /// `UserActionSample`: builds a user action sample.
    pub fn user_action_sample(action_name: &[u8], num_samples: i32) -> Box<Self> {
        Box::new(Self::new(
            SampleType::UserAction,
            action_name,
            0,
            0,
            0,
            0,
            num_samples,
        ))
    }

    /// `ParseUserAction`: deserializes a user action sample from its name and an
    /// optional count, separated by a space.
    pub fn parse_user_action(serialized: &[u8]) -> Option<Box<Self>> {
        let (name, num_samples) = parse_name_and_count(serialized)?;
        Some(Self::user_action_sample(name, num_samples))
    }

    /// `IsEqual`: true if `other` has the same type, name, sample, min, max,
    /// bucket count and number of samples.
    pub fn is_equal(&self, other: &MetricSample) -> bool {
        self == other
    }
}

/// The bytes of `name` up to its first NUL byte, as a C `%s` prints them.
fn c_string_part(name: &[u8]) -> &[u8] {
    match name.iter().position(|&b| b == 0) {
        Some(end) => name.get(..end).unwrap_or(name),
        None => name,
    }
}

/// `base::SplitStringPiece(serialized, " ", base::TRIM_WHITESPACE,
/// base::SPLIT_WANT_ALL)`: the parts between the spaces, each without the ASCII
/// whitespace at its ends. Empty parts are kept.
fn split_on_space(serialized: &[u8]) -> Vec<&[u8]> {
    serialized
        .split(|&b| b == b' ')
        .map(trim_ascii_bytes)
        .collect()
}

/// `base::TrimWhitespaceASCII(..., TRIM_ALL)` for bytes.
fn trim_ascii_bytes(part: &[u8]) -> &[u8] {
    let is_space = |b: &u8| matches!(*b, b' ' | b'\t' | b'\n' | b'\x0B' | b'\x0C' | b'\r');
    let start = part.iter().position(|b| !is_space(b)).unwrap_or(part.len());
    let end = part
        .iter()
        .rposition(|b| !is_space(b))
        .map_or(start, |last| last + 1);
    part.get(start..end).unwrap_or(&[])
}

/// Parses one of the optional counts after the name, which must be positive.
/// Without the count, the number of samples is 1.
fn parse_optional_count(parts: &[&[u8]], index: usize) -> Option<i32> {
    match parts.get(index) {
        None => Some(1),
        Some(part) => {
            let count = parse_int(part)?;
            if count <= 0 {
                None
            } else {
                Some(count)
            }
        }
    }
}

/// The name of a crash or user action sample, with its optional count.
fn parse_name_and_count(serialized: &[u8]) -> Option<(&[u8], i32)> {
    let parts = split_on_space(serialized);
    if parts.len() != 1 && parts.len() != 2 {
        return None;
    }
    if parts[0].is_empty() {
        return None;
    }
    let num_samples = parse_optional_count(&parts, 1)?;
    Some((parts[0], num_samples))
}

/// `base::StringToInt` of a part: the part must be an integer that fits in
/// `i32`. Parts that are not valid UTF-8 are not numbers.
fn parse_int(part: &[u8]) -> Option<i32> {
    let text = std::str::from_utf8(part).ok()?;
    string_to_int(text)
}

#[cfg(test)]
mod tests;
