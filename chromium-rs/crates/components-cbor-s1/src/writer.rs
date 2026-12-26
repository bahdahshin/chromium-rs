// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/cbor/writer.h` and `writer.cc`: the CBOR encoder.
//!
//! As in the reader, the C++ file has a C++ encoder and a Rust encoder. This
//! port has the one encoder, which produces the same bytes. UMA samples are
//! recorded through [`crate::uma_histograms`].

use std::time::Instant;

use components_update_client_s1::cbor_constants::{
    SimpleValue, ADDITIONAL_INFORMATION_1_BYTE, ADDITIONAL_INFORMATION_2_BYTES,
    ADDITIONAL_INFORMATION_4_BYTES, ADDITIONAL_INFORMATION_8_BYTES, ADDITIONAL_INFORMATION_MASK,
    MAJOR_TYPE_BIT_SHIFT, UNSUPPORTED_MAJOR_TYPE,
};
use components_update_client_s1::cbor_experiment_metrics::should_record_metrics;

use crate::values::{Type, ValueView};

/// `Writer::kDefaultMaxNestingDepth`: sufficient for most use cases.
pub const DEFAULT_MAX_NESTING_DEPTH: usize = 16;

/// `Writer::Config`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    /// The maximum depth of CBOR nesting in a value. Primitive values and
    /// empty containers have depth 0.
    pub max_nesting_level: i32,
    /// Allow `Value::InvalidUtf8` strings. The output is then invalid CBOR, so
    /// this may only be set in tests.
    pub allow_invalid_utf8_for_testing: bool,
    /// Selects the writer in C++. This port has one writer, so the value only
    /// decides whether UMA samples are recorded.
    pub use_rust: Option<bool>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            max_nesting_level: DEFAULT_MAX_NESTING_DEPTH as i32,
            allow_invalid_utf8_for_testing: false,
            use_rust: None,
        }
    }
}

/// `Writer`: appends the encoding of a value to a byte vector.
#[derive(Debug)]
pub struct Writer<'a> {
    encoded_cbor: &'a mut Vec<u8>,
}

impl Writer<'_> {
    /// `Writer::Write` with the default configuration apart from the nesting
    /// limit.
    ///
    /// # Panics
    ///
    /// If `max_nesting_level` does not fit in an `i32`, which is the
    /// `base::checked_cast<int>` CHECK of the C++ code.
    pub fn write(node: ValueView<'_>, max_nesting_level: usize) -> Option<Vec<u8>> {
        let max_nesting_level = match i32::try_from(max_nesting_level) {
            Ok(level) => level,
            Err(_) => panic!("max_nesting_level does not fit in an int"),
        };
        let config = Config {
            max_nesting_level,
            ..Config::default()
        };
        Self::write_with_config(node, &config)
    }

    /// `Writer::Write(node, const Config&)`: the CBOR encoding of `node`, or
    /// `None` if its nesting depth exceeds `max_nesting_level`.
    ///
    /// # Panics
    ///
    /// If `node` contains a `ValueView::InvalidUtf8` string and
    /// `allow_invalid_utf8_for_testing` is not set, which is `NOTREACHED` in
    /// C++.
    pub fn write_with_config(node: ValueView<'_>, config: &Config) -> Option<Vec<u8>> {
        let record = should_record_metrics(config.use_rust);
        let started = Instant::now();

        let mut cbor = Vec::new();
        let mut writer = Writer {
            encoded_cbor: &mut cbor,
        };
        let output_size = if writer.encode_cbor(
            node,
            config.max_nesting_level,
            config.allow_invalid_utf8_for_testing,
        ) {
            Some(cbor.len())
        } else {
            None
        };

        if record {
            record_write_metrics(started, output_size);
        }
        output_size.map(|_| cbor)
    }

    /// `Writer::EncodeCBOR`: encodes `node`, returning `false` if its nesting
    /// is too deep.
    fn encode_cbor(
        &mut self,
        node: ValueView<'_>,
        max_nesting_level: i32,
        allow_invalid_utf8: bool,
    ) -> bool {
        if max_nesting_level < 0 {
            return false;
        }

        match node {
            ValueView::InvalidUtf8(bytes) => {
                if !allow_invalid_utf8 {
                    panic!("{UNSUPPORTED_MAJOR_TYPE}");
                }
                // Encode a CBOR string with invalid UTF-8 data. This may produce
                // invalid CBOR and is reachable in tests only. See
                // |allow_invalid_utf8_for_testing| in Config.
                self.start_item(Type::String, len_as_u64(bytes.len()));
                self.encoded_cbor.extend_from_slice(bytes);
                true
            }
            ValueView::Integer(v) => {
                if v >= 0 {
                    self.start_item(Type::Unsigned, v as u64);
                } else {
                    // -(v + 1) is at most i64::MAX, so it does not overflow.
                    self.start_item(Type::Negative, (-(v + 1)) as u64);
                }
                true
            }
            ValueView::ByteString(bytes) => {
                self.start_item(Type::ByteString, len_as_u64(bytes.len()));
                self.encoded_cbor.extend_from_slice(bytes);
                true
            }
            ValueView::String(string) => {
                self.start_item(Type::String, len_as_u64(string.len()));
                self.encoded_cbor.extend_from_slice(string.as_bytes());
                true
            }
            ValueView::Array(array) => {
                self.start_item(Type::Array, len_as_u64(array.len()));
                for value in array {
                    if !self.encode_cbor(
                        ValueView::from(value),
                        max_nesting_level - 1,
                        allow_invalid_utf8,
                    ) {
                        return false;
                    }
                }
                true
            }
            ValueView::Map(map) => {
                self.start_item(Type::Map, len_as_u64(map.len()));
                for (key, value) in map.iter() {
                    if !self.encode_cbor(
                        ValueView::from(key),
                        max_nesting_level - 1,
                        allow_invalid_utf8,
                    ) {
                        return false;
                    }
                    if !self.encode_cbor(
                        ValueView::from(value),
                        max_nesting_level - 1,
                        allow_invalid_utf8,
                    ) {
                        return false;
                    }
                }
                true
            }
            ValueView::Bool(v) => {
                let simple = if v {
                    SimpleValue::True
                } else {
                    SimpleValue::False
                };
                self.start_item(Type::SimpleValue, simple as u64);
                true
            }
            ValueView::Null => {
                self.start_item(Type::SimpleValue, SimpleValue::Null as u64);
                true
            }
            ValueView::Undefined => {
                self.start_item(Type::SimpleValue, SimpleValue::Undefined as u64);
                true
            }
        }
    }

    /// `Writer::StartItem`: the initial byte and the length or value.
    fn start_item(&mut self, major_type: Type, size: u64) {
        // The major type is at most 7, so it fits in the three high bits.
        self.encoded_cbor
            .push((major_type as u8) << MAJOR_TYPE_BIT_SHIFT);
        self.set_uint(size);
    }

    /// `Writer::SetAdditionalInformation`: sets the low five bits of the last
    /// byte.
    fn set_additional_information(&mut self, additional_information: u8) {
        debug_assert_eq!(
            additional_information & ADDITIONAL_INFORMATION_MASK,
            additional_information
        );
        if let Some(last) = self.encoded_cbor.last_mut() {
            *last |= additional_information & ADDITIONAL_INFORMATION_MASK;
        }
    }

    /// `Writer::SetUint`: encodes an unsigned integer, or the length of a
    /// container, in the shortest form.
    fn set_uint(&mut self, value: u64) {
        // Values under 24 are encoded directly in the initial byte. Otherwise
        // the low five bits of the initial byte give the size of the integer
        // that follows.
        let (additional, shift): (u8, Option<u32>) = match get_num_uint_bytes(value) {
            0 => (value as u8, None),
            1 => (ADDITIONAL_INFORMATION_1_BYTE, Some(0)),
            2 => (ADDITIONAL_INFORMATION_2_BYTES, Some(1)),
            4 => (ADDITIONAL_INFORMATION_4_BYTES, Some(3)),
            _ => (ADDITIONAL_INFORMATION_8_BYTES, Some(7)),
        };
        self.set_additional_information(additional);
        if let Some(shift) = shift {
            for byte_index in (0..=shift).rev() {
                self.encoded_cbor.push((value >> (byte_index * 8)) as u8);
            }
        }
    }
}

fn len_as_u64(len: usize) -> u64 {
    u64::try_from(len).unwrap_or(u64::MAX)
}

/// `Writer::GetNumUintBytes`.
fn get_num_uint_bytes(value: u64) -> usize {
    if value < 24 {
        0
    } else if value <= 0xFF {
        1
    } else if value <= 0xFFFF {
        2
    } else if value <= 0xFFFF_FFFF {
        4
    } else {
        8
    }
}

/// The `ScopedMetricsReporter` of `writer.cc`, run after the encode. The
/// duration is wall-clock time.
fn record_write_metrics(started: Instant, output_size: Option<usize>) {
    let elapsed = started.elapsed();
    let histograms = crate::uma_histograms();
    histograms.record("CBOR.Write.Success", i64::from(output_size.is_some()));
    if let Some(size) = output_size {
        // `saturated_cast<int>`.
        let size = size.min(i32::MAX as usize);
        histograms.record("CBOR.Write.Size", i64::try_from(size).unwrap_or(i64::MAX));
    }
    histograms.record(
        "CBOR.Write.Duration",
        i64::try_from(elapsed.as_micros()).unwrap_or(i64::MAX),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uint_lengths() {
        assert_eq!(get_num_uint_bytes(23), 0);
        assert_eq!(get_num_uint_bytes(24), 1);
        assert_eq!(get_num_uint_bytes(256), 2);
        assert_eq!(get_num_uint_bytes(65536), 4);
        assert_eq!(get_num_uint_bytes(1 << 32), 8);
    }

    #[test]
    fn writes_small_unsigned_in_the_initial_byte() {
        assert_eq!(Writer::write(ValueView::from(10), 16), Some(vec![0x0A]));
        assert_eq!(Writer::write(ValueView::from(-1), 16), Some(vec![0x20]));
    }

    #[test]
    fn nesting_limit_zero_rejects_containers() {
        let array = ValueView::Array(&[]);
        assert_eq!(Writer::write(array, 0), Some(vec![0x80]));
        // The outer array is at depth 0 and its element at depth -1.
        let elements = [crate::values::Value::Array(vec![])];
        let nested = ValueView::Array(&elements);
        assert_eq!(Writer::write(nested, 0), None);
        assert_eq!(Writer::write(nested, 1), Some(vec![0x81, 0x80]));
    }

    #[test]
    #[should_panic(expected = "does not fit in an int")]
    fn nesting_limit_above_int_max_is_a_check_failure() {
        let too_large = i32::MAX as usize + 1;
        let _ = Writer::write(ValueView::from(1), too_large);
    }
}
