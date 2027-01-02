// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chromeos/ash/experiences/arc/metrics/psi_memory_parser.h` and `.cc`.

use chromium_base::time::TimeDelta;

use crate::uma::uma_histogram_exact_linear;

// Periods supported by standard Linux PSI metrics.
const MIN_COLLECTION_INTERVAL: TimeDelta = TimeDelta::from_secs(10);
const MID_COLLECTION_INTERVAL: TimeDelta = TimeDelta::from_secs(60);
const MAX_COLLECTION_INTERVAL: TimeDelta = TimeDelta::from_secs(300);

const DEFAULT_COLLECTION_INTERVAL: TimeDelta = MIN_COLLECTION_INTERVAL;

/// Name of the histogram that represents the success and various failure modes
/// for parsing PSI memory data.
const PARSE_PSI_MEMORY_HISTOGRAM_NAME: &str = "ChromeOS.CWP.ParsePSIMemory";

const CONTENT_PREFIX_SOME: &[u8] = b"some";
const CONTENT_PREFIX_FULL: &[u8] = b"full";
const CONTENT_TERMINATOR: &[u8] = b" total=";
const METRIC_TERMINATOR: &[u8] = b" ";

/// Values as logged in the histogram for memory pressure.
/// As 0 is for underflow.
pub const MEM_PRESSURE_MIN: i32 = 1;
pub const MEM_PRESSURE_EXCLUSIVE_MAX: i32 = 10000;
pub const MEM_PRESSURE_HISTOGRAM_BUCKETS: i32 = 100;

/// Enumeration representing success and various failure modes for parsing PSI
/// memory data. These values are persisted to logs. Entries should not be
/// renumbered and numeric values should never be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ParsePsiMemStatus {
    Success,
    ReadFileFailed,
    UnexpectedDataFormat,
    InvalidMetricFormat,
    ParsePsiValueFailed,
}

impl ParsePsiMemStatus {
    /// `kMaxValue`. Magic constant used by the histogram macros.
    pub const MAX_VALUE: Self = Self::ParsePsiValueFailed;
}

/// Returns the first index at or after `from` where `needle` starts in
/// `haystack`, like `std::string_view::find`. `None` if `from` is past the end
/// or the needle is not found.
fn find_bytes(haystack: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    if from > haystack.len() {
        return None;
    }
    if needle.is_empty() {
        return Some(from);
    }
    let rest = haystack.get(from..)?;
    rest.windows(needle.len())
        .position(|window| window == needle)
        .map(|position| position + from)
}

/// `base::StringToDouble` for text that is not empty and contains no
/// whitespace. Returns `None` for text that is not a whole decimal number or
/// that is infinite.
fn string_to_double(text: &[u8]) -> Option<f64> {
    let first = *text.first()?;
    if first.is_ascii_whitespace() {
        return None;
    }
    if !text
        .iter()
        .all(|&byte| byte.is_ascii_digit() || matches!(byte, b'+' | b'-' | b'.' | b'e' | b'E'))
    {
        return None;
    }
    let value: f64 = std::str::from_utf8(text).ok()?.parse().ok()?;
    value.is_finite().then_some(value)
}

pub mod internal {
    use super::find_bytes;

    /// Finds the bounds for a substring of `content` which is sandwiched
    /// between the given `prefix` and `suffix`. Search only considers the
    /// portion of the content starting from `search_start`. Returns the
    /// `(start, end)` indices of the middle string, or `None` if the prefix
    /// and/or suffix are not found.
    pub fn find_middle_string(
        content: &[u8],
        search_start: usize,
        prefix: &[u8],
        suffix: &[u8],
    ) -> Option<(usize, usize)> {
        let compute_start = find_bytes(content, search_start, prefix)? + prefix.len();
        let compute_end = find_bytes(content, compute_start, suffix)?;
        Some((compute_start, compute_end))
    }
}

/// Parses the PSI memory pressure file and records the result of each parse.
pub struct PsiMemoryParser {
    metric_prefix: String,
    period: TimeDelta,
}

impl PsiMemoryParser {
    /// Creates a parser for the given period. Only 10, 60 and 300 seconds are
    /// valid. Any other period is ignored, and the default of 10 seconds is used.
    pub fn new(period: TimeDelta) -> Self {
        let period = if period == MIN_COLLECTION_INTERVAL
            || period == MID_COLLECTION_INTERVAL
            || period == MAX_COLLECTION_INTERVAL
        {
            period
        } else {
            DEFAULT_COLLECTION_INTERVAL
        };
        let metric_prefix = format!("avg{}=", period.in_secs());
        Self {
            metric_prefix,
            period,
        }
    }

    pub fn get_period(&self) -> TimeDelta {
        self.period
    }

    /// Records `stat` in the parse status histogram.
    pub fn log_parse_status(&self, stat: ParsePsiMemStatus) {
        uma_histogram_exact_linear(
            PARSE_PSI_MEMORY_HISTOGRAM_NAME,
            stat as i64,
            ParsePsiMemStatus::MAX_VALUE as i64 + 1,
        );
    }

    /// Parses the PSI memory pressure from `content`, for the configured
    /// period. The some and full values are written to `metric_some` and
    /// `metric_full` only when the result is [`ParsePsiMemStatus::Success`].
    pub fn parse_metrics(
        &self,
        content: &[u8],
        metric_some: &mut i32,
        metric_full: &mut i32,
    ) -> ParsePsiMemStatus {
        // Example of content:
        //  some avg10=0.00 avg60=0.00 avg300=0.00 total=417963
        //  full avg10=0.00 avg60=0.00 avg300=0.00 total=205933
        // we will pick one of the columns depending on the colleciton period set

        let Some((str_some_start, str_some_end)) =
            internal::find_middle_string(content, 0, CONTENT_PREFIX_SOME, CONTENT_TERMINATOR)
        else {
            return ParsePsiMemStatus::UnexpectedDataFormat;
        };

        let Some((str_full_start, str_full_end)) = internal::find_middle_string(
            content,
            str_some_end + CONTENT_TERMINATOR.len(),
            CONTENT_PREFIX_FULL,
            CONTENT_TERMINATOR,
        ) else {
            return ParsePsiMemStatus::UnexpectedDataFormat;
        };

        let compute_some = self.get_metric_value(content, str_some_start, str_some_end);
        if compute_some < 0 {
            return ParsePsiMemStatus::InvalidMetricFormat;
        }

        let compute_full = self.get_metric_value(content, str_full_start, str_full_end);
        if compute_full < 0 {
            return ParsePsiMemStatus::InvalidMetricFormat;
        }

        *metric_some = compute_some;
        *metric_full = compute_full;
        ParsePsiMemStatus::Success
    }

    /// Retrieves one metric value from `content`, for the configured period.
    /// Only the part between `start` (inclusive) and `end` (exclusive) is
    /// considered. Returns the value multiplied by 100, with rounding, as in
    /// `10.20 = 1020`. Returns -1 when the value is missing or malformed.
    fn get_metric_value(&self, content: &[u8], start: usize, end: usize) -> i32 {
        let Some((value_start, value_end)) = internal::find_middle_string(
            content,
            start,
            self.metric_prefix.as_bytes(),
            METRIC_TERMINATOR,
        ) else {
            return -1;
        };
        if value_end > end {
            return -1; // Out of bounds of the search area.
        }

        let Some(metric_value_text) = content.get(value_start..value_end) else {
            return -1;
        };
        let Some(n) = string_to_double(metric_value_text) else {
            return -1; // Unable to convert string to number
        };

        // Want to multiply by 100, but to avoid integer truncation,
        // do best-effort rounding.
        let preround = (n * 1000.0) as i32;
        preround.saturating_add(5) / 10
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Just as the kernel outputs.
    const FILE_CONTENTS_1: &[u8] = b"some avg10=23.10 avg60=5.06 avg300=15.10 total=417963\n\
full avg10=9.00 avg60=19.20 avg300=3.23 total=205933\n";

    // Number of decimals not consistent, slightly malformed - but acceptable.
    const FILE_CONTENTS_2: &[u8] = b"some avg10=24 avg60=5.06 avg300=15.10 total=417963\n\
full avg10=9.2 avg60=19.20 avg300=3.23 total=205933\n";

    fn init(period: TimeDelta) -> PsiMemoryParser {
        PsiMemoryParser::new(period)
    }

    #[test]
    fn custom_interval() {
        let parser = init(TimeDelta::from_secs(60));
        assert_eq!(TimeDelta::from_secs(60), parser.get_period());
    }

    #[test]
    fn invalid_interval() {
        let parser = init(TimeDelta::from_secs(15));
        assert_eq!(TimeDelta::from_secs(10), parser.get_period());
    }

    #[test]
    fn internals_a() {
        let parser = init(TimeDelta::from_secs(10));

        let test_content1 = format!("prefix{}9.37 suffix", parser.metric_prefix);
        let test_content1 = test_content1.as_bytes();
        assert_eq!(TimeDelta::from_secs(10), parser.get_period());

        assert_eq!(
            None,
            internal::find_middle_string(test_content1, 0, b"nothere", b"suffix")
        );
        assert_eq!(
            None,
            internal::find_middle_string(test_content1, 0, b"prefix", b"notthere")
        );

        let (s, e) = internal::find_middle_string(test_content1, 0, b"prefix", b"suffix")
            .expect("prefix and suffix are present");
        assert_eq!(6, s);
        assert_eq!(17, e);

        assert_eq!(937, parser.get_metric_value(test_content1, s, e));

        let test_content2 = format!("extra prefix{}9.37 suffix", parser.metric_prefix);
        let test_content2 = test_content2.as_bytes();
        let (s, e) = internal::find_middle_string(test_content2, 0, b"prefix", b"suffix")
            .expect("prefix and suffix are present");
        assert_eq!(12, s);
        assert_eq!(23, e);

        assert_eq!(937, parser.get_metric_value(test_content2, s, e));
    }

    #[test]
    fn internals_b() {
        let parser = init(TimeDelta::from_secs(300));
        let mut msome = 0;
        let mut mfull = 0;

        let stat = parser.parse_metrics(FILE_CONTENTS_1, &mut msome, &mut mfull);

        assert_eq!(ParsePsiMemStatus::Success, stat);
        assert_eq!(1510, msome);
        assert_eq!(323, mfull);
    }

    #[test]
    fn internals_c() {
        let parser = init(TimeDelta::from_secs(60));
        let mut msome = 0;
        let mut mfull = 0;

        let stat = parser.parse_metrics(FILE_CONTENTS_1, &mut msome, &mut mfull);

        assert_eq!(ParsePsiMemStatus::Success, stat);
        assert_eq!(506, msome);
        assert_eq!(1920, mfull);
    }

    #[test]
    fn internals_d() {
        let parser = init(TimeDelta::from_secs(10));
        let mut msome = 0;
        let mut mfull = 0;

        let stat = parser.parse_metrics(FILE_CONTENTS_1, &mut msome, &mut mfull);

        assert_eq!(ParsePsiMemStatus::Success, stat);
        assert_eq!(2310, msome);
        assert_eq!(900, mfull);
    }

    #[test]
    fn internals_e() {
        let parser = init(TimeDelta::from_secs(10));
        let mut msome = 0;
        let mut mfull = 0;

        let stat = parser.parse_metrics(FILE_CONTENTS_2, &mut msome, &mut mfull);

        assert_eq!(ParsePsiMemStatus::Success, stat);
        assert_eq!(2400, msome);
        assert_eq!(920, mfull);
    }

    #[test]
    fn parse_failures_leave_outputs_unchanged() {
        let parser = init(TimeDelta::from_secs(10));
        let mut msome = 7;
        let mut mfull = 8;

        assert_eq!(
            ParsePsiMemStatus::UnexpectedDataFormat,
            parser.parse_metrics(b"no data here", &mut msome, &mut mfull)
        );
        assert_eq!(
            ParsePsiMemStatus::InvalidMetricFormat,
            parser.parse_metrics(
                b"some avg10=abc total=1\nfull avg10=9.2 total=2\n",
                &mut msome,
                &mut mfull
            )
        );
        assert_eq!((7, 8), (msome, mfull));
    }

    #[test]
    fn parse_result_counter() {
        let parser = init(TimeDelta::from_secs(10));

        parser.log_parse_status(ParsePsiMemStatus::Success);
        parser.log_parse_status(ParsePsiMemStatus::InvalidMetricFormat);
        parser.log_parse_status(ParsePsiMemStatus::InvalidMetricFormat);

        let recorded = crate::uma::histograms();
        assert_eq!(
            1,
            recorded.count(
                "ChromeOS.CWP.ParsePSIMemory",
                ParsePsiMemStatus::Success as i64
            )
        );
        assert_eq!(
            2,
            recorded.count(
                "ChromeOS.CWP.ParsePSIMemory",
                ParsePsiMemStatus::InvalidMetricFormat as i64
            )
        );
    }
}
