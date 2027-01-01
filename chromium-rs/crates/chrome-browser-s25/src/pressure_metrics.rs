// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/metrics/pressure/pressure_metrics.{h,cc}`.
//!
//! Tracing is not in this crate. [`PressureMetrics::emit_counters`] returns the
//! counter that the C++ `TRACE_COUNTER1` emits, and the caller passes it on.

use std::path::{Path, PathBuf};

use chromium_base::metrics::Histograms;

/// The category of the trace counters.
pub const TRACE_CATEGORY_FOR_PRESSURE_EVENTS: &str = "resources";

/// The `some` and `full` prefixes, as C++ counts them. `kSomePrefix` and
/// `kFullPrefix` are char arrays, so `std::size` counts their NUL too.
const SOME_PREFIX: &str = "some";
const FULL_PREFIX: &str = "full";
const SOME_PREFIX_SIZE: usize = SOME_PREFIX.len() + 1;
const FULL_PREFIX_SIZE: usize = FULL_PREFIX.len() + 1;

/// Percentages of pressure. A value of 0.12 is 0.12%.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sample {
    pub some_avg10: f64,
    pub some_avg60: f64,
    pub some_avg300: f64,
    pub full_avg10: f64,
    pub full_avg60: f64,
    pub full_avg300: f64,
}

/// The arguments of `TRACE_COUNTER1`: a counter with a category, a name and a
/// value.
#[derive(Clone, Debug, PartialEq)]
pub struct TraceCounter {
    pub category: &'static str,
    pub name: String,
    pub value: f64,
}

/// `PressureMetrics`: reads one pressure file, such as `/proc/pressure/cpu`.
#[derive(Clone, Debug)]
pub struct PressureMetrics {
    histogram_name: String,
    metric_path: PathBuf,
}

/// The whitespace that `base::TRIM_WHITESPACE` removes from a `std::string`.
fn is_trim_whitespace(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\x0b' | b'\x0c' | b'\r')
}

/// Removes the whitespace at both ends of `text`.
fn trim_whitespace(text: &[u8]) -> &[u8] {
    let start = text
        .iter()
        .position(|byte| !is_trim_whitespace(*byte))
        .unwrap_or(text.len());
    let end = text
        .iter()
        .rposition(|byte| !is_trim_whitespace(*byte))
        .map_or(start, |last| last + 1);
    &text[start..end]
}

/// `base::SplitString` with `TRIM_WHITESPACE` and `SPLIT_WANT_NONEMPTY`: the
/// pieces are trimmed, and the empty ones are left out.
fn split_lines(content: &[u8]) -> Vec<&[u8]> {
    content
        .split(|byte| *byte == b'\n')
        .map(trim_whitespace)
        .filter(|piece| !piece.is_empty())
        .collect()
}

/// `base::SplitStringIntoKeyValuePairs(input, '=', ' ')`. Each pair is split at its
/// first `=`, and the value starts after the `=` characters that follow. Returns
/// `None` if a pair has no `=`, or no value after it. The keys are not checked.
fn split_key_value_pairs(input: &[u8]) -> Option<Vec<(&[u8], &[u8])>> {
    let pieces: Vec<&[u8]> = input
        .split(|byte| *byte == b' ')
        .map(trim_whitespace)
        .filter(|piece| !piece.is_empty())
        .collect();
    let mut pairs = Vec::with_capacity(pieces.len());
    let mut success = true;
    for piece in pieces {
        let Some(end_of_key) = piece.iter().position(|byte| *byte == b'=') else {
            // Without a delimiter, the pair is empty, and the split fails.
            pairs.push((&piece[..0], &piece[..0]));
            success = false;
            continue;
        };
        let (key, remains) = piece.split_at(end_of_key);
        match remains.iter().position(|byte| *byte != b'=') {
            Some(begin_value) => pairs.push((key, &remains[begin_value..])),
            None => {
                pairs.push((key, &remains[remains.len()..]));
                success = false;
            }
        }
    }
    success.then_some(pairs)
}

/// `base::StringToDouble`: the whole text must be a number, with an optional
/// sign, digits, a fraction and an exponent. It does not accept leading
/// whitespace, `inf` or `nan`, and a value that overflows is rejected.
fn string_to_double(text: &[u8]) -> Option<f64> {
    let is_digit = |byte: Option<&u8>| byte.is_some_and(u8::is_ascii_digit);
    let mut rest = text;
    if matches!(rest.first(), Some(b'+' | b'-')) {
        rest = &rest[1..];
    }
    let integer_digits = rest.iter().take_while(|byte| byte.is_ascii_digit()).count();
    let mut index = integer_digits;
    let mut fraction_digits = 0;
    if rest.get(index) == Some(&b'.') {
        index += 1;
        fraction_digits = rest[index..]
            .iter()
            .take_while(|byte| byte.is_ascii_digit())
            .count();
        index += fraction_digits;
    }
    if integer_digits + fraction_digits == 0 {
        return None;
    }
    if matches!(rest.get(index), Some(b'e' | b'E')) {
        index += 1;
        if matches!(rest.get(index), Some(b'+' | b'-')) {
            index += 1;
        }
        let exponent_start = index;
        while is_digit(rest.get(index)) {
            index += 1;
        }
        if index == exponent_start {
            return None;
        }
    }
    if index != rest.len() {
        return None;
    }
    let value: f64 = std::str::from_utf8(text).ok()?.parse().ok()?;
    value.is_finite().then_some(value)
}

/// `Path` of a file that has no bytes is not a pressure file.
fn read_file(path: &Path) -> Option<Vec<u8>> {
    std::fs::read(path).ok()
}

impl PressureMetrics {
    /// `PressureMetrics(histogram_name, metric_path)`.
    pub fn new(histogram_name: &str, metric_path: PathBuf) -> Self {
        Self {
            histogram_name: histogram_name.to_string(),
            metric_path,
        }
    }

    /// `CollectCurrentPressure()`: reads and parses the file. The file has two
    /// lines, `some` and `full`, each with four `key=value` pairs. Returns `None`
    /// if the file cannot be read, or if it does not have that form.
    pub fn collect_current_pressure(&self) -> Option<Sample> {
        let content = read_file(&self.metric_path)?;
        if content.is_empty() {
            return None;
        }
        // Example file content:
        //  some avg10=0.12 avg60=0.00 avg300=0.00 total=123456
        //  full avg10=0.01 avg60=0.00 avg300=0.00 total=776655
        let lines = split_lines(&content);
        if lines.len() != 2
            || !lines[0].starts_with(SOME_PREFIX.as_bytes())
            || !lines[1].starts_with(FULL_PREFIX.as_bytes())
        {
            return None;
        }
        if lines[0].len() <= SOME_PREFIX_SIZE || lines[1].len() <= FULL_PREFIX_SIZE {
            return None;
        }
        let some_kv_pairs = split_key_value_pairs(&lines[0][SOME_PREFIX_SIZE..])?;
        let full_kv_pairs = split_key_value_pairs(&lines[1][FULL_PREFIX_SIZE..])?;
        if some_kv_pairs.len() != 4 || full_kv_pairs.len() != 4 {
            return None;
        }
        Some(Sample {
            some_avg10: string_to_double(some_kv_pairs[0].1)?,
            some_avg60: string_to_double(some_kv_pairs[1].1)?,
            some_avg300: string_to_double(some_kv_pairs[2].1)?,
            full_avg10: string_to_double(full_kv_pairs[0].1)?,
            full_avg60: string_to_double(full_kv_pairs[1].1)?,
            full_avg300: string_to_double(full_kv_pairs[2].1)?,
        })
    }

    /// The name of the histogram, which is also the name of the trace counter.
    pub fn histogram_name(&self) -> &str {
        &self.histogram_name
    }

    /// `EmitCounters()`: the counter that `TRACE_COUNTER1` emits for the `some`
    /// average over 10 seconds.
    pub fn emit_counters(&self, sample: &Sample) -> TraceCounter {
        TraceCounter {
            category: TRACE_CATEGORY_FOR_PRESSURE_EVENTS,
            name: self.histogram_name.clone(),
            value: sample.some_avg10,
        }
    }

    /// `ReportToUMA()`: `UmaHistogramPercentage` of the `some` average over 10
    /// seconds. The value is truncated to a whole percent.
    pub fn report_to_uma(&self, sample: &Sample, histograms: &Histograms) {
        histograms.record(&self.histogram_name, sample.some_avg10 as i64);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file in a fresh directory, which the test removes at the end.
    struct TempFile {
        dir: PathBuf,
        path: PathBuf,
    }

    impl TempFile {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "pressure-metrics-{}-{}",
                std::process::id(),
                name
            ));
            let _ = std::fs::remove_dir_all(&dir);
            assert!(std::fs::create_dir_all(&dir).is_ok());
            let path = dir.join("cpu");
            Self { dir, path }
        }

        fn write(&self, content: &[u8]) {
            assert!(std::fs::write(&self.path, content).is_ok());
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    const CPU_PRESSURE_HISTOGRAM_NAME: &str = "System.Pressure.CPU";

    #[test]
    fn parse_invalid_pressure_file() {
        let file = TempFile::new("invalid");
        let cpu_pressure = PressureMetrics::new(CPU_PRESSURE_HISTOGRAM_NAME, file.path.clone());
        let test_cases: [(&str, &[u8]); 7] = [
            ("An empty file should not parse", b""),
            (
                "Single line file should not parse",
                b"some avg10=27.12 avg60=20.01 avg300=10.42 total=13351656 full avg10=7.52 avg60=4.01 avg300=0.42 total=168256",
            ),
            (
                "Incorrect prefix should not parse",
                b"S0M3 avg10=27.12 avg60=20.01 avg300=10.42 total=13351656\nFU11 avg10=7.52 avg60=4.01 avg300=0.42 total=168256\n",
            ),
            ("Incomplete line should not parse", b"some\nfull"),
            (
                "Missing columns should not parse.",
                b"some avg10=27.12\nfull avg10=7.52",
            ),
            (
                "Invalid float values should not parse.",
                b"some avg10=XX.YY avg60=20.01 avg300=10.42 total=13351656\nfull avg10=7.52 avg60=4.01 avg300=0.42 total=168256\n",
            ),
            (
                "Flipped lines should not parse",
                b"full avg10=0.04 avg60=0.05 avg300=0.06 total=1\nsome avg10=0.01 avg60=0.02 avg300=0.03 total=1\n",
            ),
        ];
        for (message, file_content) in test_cases {
            file.write(file_content);
            assert!(
                cpu_pressure.collect_current_pressure().is_none(),
                "{message}"
            );
        }
    }

    #[test]
    fn parse_valid_pressure_file() {
        let file = TempFile::new("valid");
        let cpu_pressure = PressureMetrics::new(CPU_PRESSURE_HISTOGRAM_NAME, file.path.clone());
        let test_cases: [(&str, &[u8]); 3] = [
            (
                "No ending newline",
                b"some avg10=0.01 avg60=0.02 avg300=0.03 total=1\nfull avg10=0.04 avg60=0.05 avg300=0.06 total=1",
            ),
            (
                "One ending newline",
                b"some avg10=0.01 avg60=0.02 avg300=0.03 total=1\nfull avg10=0.04 avg60=0.05 avg300=0.06 total=1\n",
            ),
            (
                "Multiple ending newlines",
                b"some avg10=0.01 avg60=0.02 avg300=0.03 total=1\nfull avg10=0.04 avg60=0.05 avg300=0.06 total=1\n\n",
            ),
        ];
        for (message, file_content) in test_cases {
            file.write(file_content);
            assert!(
                cpu_pressure.collect_current_pressure().is_some(),
                "{message}"
            );
        }
    }

    #[test]
    fn parse_valid_pressure_file_and_pressure_values() {
        let file = TempFile::new("values");
        let cpu_pressure = PressureMetrics::new(CPU_PRESSURE_HISTOGRAM_NAME, file.path.clone());
        // Valid input should parse.
        file.write(
            b"some avg10=0.01 avg60=0.02 avg300=0.03 total=1\nfull avg10=0.04 avg60=0.05 avg300=0.06 total=1\n",
        );
        let sample = cpu_pressure.collect_current_pressure();
        let Some(sample) = sample else {
            panic!("expected a sample");
        };
        assert_eq!(sample.some_avg10, 0.01);
        assert_eq!(sample.some_avg60, 0.02);
        assert_eq!(sample.some_avg300, 0.03);
        assert_eq!(sample.full_avg10, 0.04);
        assert_eq!(sample.full_avg60, 0.05);
        assert_eq!(sample.full_avg300, 0.06);
    }

    #[test]
    fn metrics_are_emitted() {
        let file = TempFile::new("emitted");
        file.write(
            b"some avg10=27.12 avg60=20.01 avg300=10.42 total=13351656\nfull avg10=7.52 avg60=4.01 avg300=0.42 total=168256\n",
        );
        let cpu_pressure = PressureMetrics::new(CPU_PRESSURE_HISTOGRAM_NAME, file.path.clone());
        let sample = cpu_pressure.collect_current_pressure();
        let Some(sample) = sample else {
            panic!("expected a sample");
        };
        let histograms = Histograms::default();
        cpu_pressure.report_to_uma(&sample, &histograms);
        const EXPECTED_PRESSURE: i64 = 27;
        assert_eq!(
            histograms.samples(CPU_PRESSURE_HISTOGRAM_NAME),
            [EXPECTED_PRESSURE]
        );
        assert_eq!(
            cpu_pressure.emit_counters(&sample),
            TraceCounter {
                category: "resources",
                name: CPU_PRESSURE_HISTOGRAM_NAME.to_string(),
                value: 27.12,
            }
        );
    }

    #[test]
    fn string_to_double_follows_base() {
        assert_eq!(string_to_double(b"27.12"), Some(27.12));
        assert_eq!(string_to_double(b"+1"), Some(1.0));
        assert_eq!(string_to_double(b".5"), Some(0.5));
        assert_eq!(string_to_double(b"5."), Some(5.0));
        assert_eq!(string_to_double(b"1e2"), Some(100.0));
        assert_eq!(string_to_double(b""), None);
        assert_eq!(string_to_double(b" 1"), None);
        assert_eq!(string_to_double(b"1 "), None);
        assert_eq!(string_to_double(b"inf"), None);
        assert_eq!(string_to_double(b"nan"), None);
        assert_eq!(string_to_double(b"1e999"), None);
        assert_eq!(string_to_double(b"XX.YY"), None);
        assert_eq!(string_to_double(b"."), None);
        assert_eq!(string_to_double(b"1e"), None);
    }
}
