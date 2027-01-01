// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/data_with_timestamp.{h,cc}`.

use chromium_base::strings::hex_encode;

/// EID-related data, with the times at which it becomes active and inactive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataWithTimestamp {
    /// The data valid for the given period. Not empty.
    pub data: Vec<u8>,
    /// The start of the period, in milliseconds since the Unix epoch, inclusive.
    pub start_timestamp_ms: i64,
    /// The end of the period, in milliseconds since the Unix epoch, exclusive.
    pub end_timestamp_ms: i64,
}

impl DataWithTimestamp {
    /// Creates the value. As in C++, `start_timestamp_ms < end_timestamp_ms`
    /// and a non-empty `data` are checked with `DCHECK`, so only debug builds
    /// check them.
    pub fn new(data: impl Into<Vec<u8>>, start_timestamp_ms: i64, end_timestamp_ms: i64) -> Self {
        let value = Self {
            data: data.into(),
            start_timestamp_ms,
            end_timestamp_ms,
        };
        value.debug_check();
        value
    }

    fn debug_check(&self) {
        debug_assert!(self.start_timestamp_ms < self.end_timestamp_ms);
        debug_assert!(!self.data.is_empty());
    }

    /// `DataWithTimestamp::ToDebugString`. `format_time` formats a time in
    /// milliseconds since the Unix epoch, as `TimeFormatShortDateAndTimeWithTimeZone`
    /// does in C++; the locale-dependent formatting is supplied by the caller.
    pub fn to_debug_string(
        data_with_timestamps: &[DataWithTimestamp],
        format_time: impl Fn(i64) -> String,
    ) -> String {
        let mut out = String::from("[");
        for data in data_with_timestamps {
            out.push_str(&format!(
                "\n  (data: {}, start: {}, end: {}),",
                data.data_in_hex(),
                format_time(data.start_timestamp_ms),
                format_time(data.end_timestamp_ms),
            ));
        }
        out.push_str("\n]");
        out
    }

    /// True when `timestamp_ms` is in `[start, end)`.
    pub fn contains_time(&self, timestamp_ms: i64) -> bool {
        self.start_timestamp_ms <= timestamp_ms && timestamp_ms < self.end_timestamp_ms
    }

    /// `"0x"` followed by the upper-case hex digits of the data.
    pub fn data_in_hex(&self) -> String {
        format!("0x{}", hex_encode(&self.data))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contains_time_is_start_inclusive_end_exclusive() {
        let value = DataWithTimestamp::new(vec![1u8], 100, 200);
        assert!(!value.contains_time(99));
        assert!(value.contains_time(100));
        assert!(value.contains_time(199));
        assert!(!value.contains_time(200));
    }

    #[test]
    fn data_in_hex_is_upper_case() {
        let value = DataWithTimestamp::new(vec![0x0a, 0xff], 1, 2);
        assert_eq!("0x0AFF", value.data_in_hex());
    }

    #[test]
    fn debug_string_lists_each_entry() {
        let values = vec![
            DataWithTimestamp::new(vec![0x01u8], 1, 2),
            DataWithTimestamp::new(vec![0xabu8], 3, 4),
        ];
        let text = DataWithTimestamp::to_debug_string(&values, |ms| format!("T{ms}"));
        assert_eq!(
            "[\n  (data: 0x01, start: T1, end: T2),\n  (data: 0xAB, start: T3, end: T4),\n]",
            text
        );
    }

    #[test]
    fn debug_string_of_empty_list() {
        assert_eq!(
            "[\n]",
            DataWithTimestamp::to_debug_string(&[], |ms| ms.to_string())
        );
    }

    #[test]
    fn equality_compares_all_fields() {
        let a = DataWithTimestamp::new(vec![1u8], 1, 2);
        assert_eq!(a, a.clone());
        assert_ne!(a, DataWithTimestamp::new(vec![1u8], 1, 3));
    }
}
