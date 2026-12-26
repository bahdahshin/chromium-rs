// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/cbor/reader.h` and `reader.cc`: the CBOR decoder.
//!
//! The C++ file has two parsers, the C++ one and the Rust one behind
//! `kUseRustCborParser`. This port has only one parser, the same as the Rust
//! one, so [`Reader::read_with_config`] has no choice to make. The UMA
//! samples are recorded through [`crate::uma_histograms`].

use std::time::Instant;

use components_update_client_s1::cbor_constants::{
    SimpleValue, ADDITIONAL_INFORMATION_1_BYTE, ADDITIONAL_INFORMATION_2_BYTES,
    ADDITIONAL_INFORMATION_4_BYTES, ADDITIONAL_INFORMATION_8_BYTES, ADDITIONAL_INFORMATION_MASK,
    MAJOR_TYPE_BIT_SHIFT, MAJOR_TYPE_MASK, UNSUPPORTED_MAJOR_TYPE,
};
use components_update_client_s1::cbor_experiment_metrics::should_record_metrics;

use crate::values::{Less, MapValue, Type, Value};

/// `Reader::kCBORMaxDepth`: the nesting depth that is enough for most uses.
pub const CBOR_MAX_DEPTH: i32 = 16;

/// `Reader::DecoderError`. The discriminants are persisted to logs, so they
/// must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum DecoderError {
    CborNoError = 0,
    UnsupportedMajorType = 1,
    UnknownAdditionalInfo = 2,
    IncompleteCborData = 3,
    IncorrectMapKeyType = 4,
    TooMuchNesting = 5,
    InvalidUtf8 = 6,
    ExtraneousData = 7,
    // 8 was OUT_OF_ORDER_KEY.
    NonMinimalCborEncoding = 9,
    UnsupportedSimpleValue = 10,
    UnsupportedFloatingPointValue = 11,
    OutOfRangeIntegerValue = 12,
    // 13 was DUPLICATE_KEY.
    UnknownError = 14,
    OutOfOrderOrDuplicateKey = 15,
}

impl DecoderError {
    /// `Reader::DecoderError::kMaxValue`, the largest value of the enum.
    pub const MAX_VALUE: DecoderError = DecoderError::OutOfOrderOrDuplicateKey;
}

/// `Reader::Config`. The pointers of the C++ struct are `Option<&mut _>`.
///
/// `max_nesting_level` is an `i32`, as the parser takes it; the C++ field is a
/// `size_t` that is converted to an `int` when parsing.
#[derive(Debug)]
pub struct Config<'a> {
    /// Receives the number of bytes read. This suppresses the
    /// `ExtraneousData` error case.
    pub num_bytes_consumed: Option<&'a mut usize>,
    /// Receives the specific error when parsing fails.
    pub error_code_out: Option<&'a mut DecoderError>,
    /// The maximum depth of CBOR nesting that will be permitted.
    pub max_nesting_level: i32,
    /// Accept strings that are not valid UTF-8, as `Value::InvalidUtf8`,
    /// except as map keys.
    pub allow_invalid_utf8: bool,
    /// Selects the parser in C++. This port has one parser, so the value only
    /// decides whether UMA samples are recorded.
    pub use_rust: Option<bool>,
}

impl Default for Config<'_> {
    fn default() -> Self {
        Config {
            num_bytes_consumed: None,
            error_code_out: None,
            max_nesting_level: CBOR_MAX_DEPTH,
            allow_invalid_utf8: false,
            use_rust: None,
        }
    }
}

/// `DataItemHeader`: the initial byte and the variable-length integer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DataItemHeader {
    /// The major type. `None` for major type 6 (tags), which is not
    /// supported.
    major_type: Option<Type>,
    /// The raw 5-bit additional information from the initial byte.
    additional_info: u8,
    /// The integer decoded from the additional information and the
    /// variable-length integer, if any.
    value: u64,
}

/// `Reader`: decodes one CBOR data item from the front of a byte slice.
#[derive(Debug)]
pub struct Reader<'a> {
    rest: &'a [u8],
    error_code: DecoderError,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Reader {
            rest: data,
            error_code: DecoderError::CborNoError,
        }
    }

    /// `Reader::GetErrorCode`.
    fn error_code(&self) -> DecoderError {
        self.error_code
    }

    /// `Reader::num_bytes_remaining`.
    fn num_bytes_remaining(&self) -> usize {
        self.rest.len()
    }

    /// `Reader::Read` with the default parameters. Returns `None` if the input
    /// violates any syntax requirement, including trailing data.
    pub fn read(
        input: &[u8],
        error_code_out: Option<&mut DecoderError>,
        max_nesting_level: i32,
    ) -> Option<Value> {
        let mut config = Config {
            error_code_out,
            max_nesting_level,
            ..Config::default()
        };
        Self::read_with_config(input, &mut config)
    }

    /// `Reader::Read` that also reports the number of bytes consumed, which
    /// suppresses the trailing-data error.
    pub fn read_consumed(
        input: &[u8],
        num_bytes_consumed: &mut usize,
        error_code_out: Option<&mut DecoderError>,
        max_nesting_level: i32,
    ) -> Option<Value> {
        let mut config = Config {
            num_bytes_consumed: Some(num_bytes_consumed),
            error_code_out,
            max_nesting_level,
            ..Config::default()
        };
        Self::read_with_config(input, &mut config)
    }

    /// `Reader::Read(data, const Config&)`.
    pub fn read_with_config(input: &[u8], config: &mut Config<'_>) -> Option<Value> {
        let record = should_record_metrics(config.use_rust);
        let started = Instant::now();

        let mut ignored_error_code = DecoderError::CborNoError;
        let error_code_out: &mut DecoderError = config
            .error_code_out
            .as_deref_mut()
            .unwrap_or(&mut ignored_error_code);

        let mut reader = Reader::new(input);
        let mut value = reader.decode_complete_data_item(
            config.allow_invalid_utf8,
            config.max_nesting_level,
            /*is_key=*/ false,
        );

        *error_code_out = reader.error_code();
        let success = value.is_some();
        debug_assert_eq!(success, *error_code_out == DecoderError::CborNoError);

        let remaining = reader.num_bytes_remaining();
        match config.num_bytes_consumed.as_deref_mut() {
            Some(consumed) => {
                *consumed = if success {
                    input.len().saturating_sub(remaining)
                } else {
                    0
                };
            }
            None => {
                if success && remaining > 0 {
                    *error_code_out = DecoderError::ExtraneousData;
                    value = None;
                }
            }
        }

        if record {
            record_read_metrics(started, input.len(), *error_code_out);
        }
        value
    }

    /// `Reader::ErrorCodeToString`: a message for each error.
    pub fn error_code_to_string(error: DecoderError) -> &'static str {
        match error {
            DecoderError::CborNoError => "Successfully deserialized to a CBOR value.",
            DecoderError::UnsupportedMajorType => UNSUPPORTED_MAJOR_TYPE,
            DecoderError::UnknownAdditionalInfo => {
                "Unknown additional info format in the first byte."
            }
            DecoderError::IncompleteCborData => "Prematurely terminated CBOR data byte array.",
            DecoderError::IncorrectMapKeyType => {
                "Specified map key type is not supported by the current implementation."
            }
            DecoderError::TooMuchNesting => "Too much nesting.",
            DecoderError::InvalidUtf8 => "String encodings other than UTF-8 are not allowed.",
            DecoderError::ExtraneousData => "Trailing data bytes are not allowed.",
            DecoderError::NonMinimalCborEncoding => {
                "Unsigned integers must be encoded with minimum number of bytes."
            }
            DecoderError::UnsupportedSimpleValue => "Unsupported or unassigned simple value.",
            DecoderError::UnsupportedFloatingPointValue => {
                "Floating point numbers are not supported."
            }
            DecoderError::OutOfRangeIntegerValue => {
                "Integer values must be between INT64_MIN and INT64_MAX."
            }
            DecoderError::UnknownError => "An unknown error occured.",
            DecoderError::OutOfOrderOrDuplicateKey => {
                "Map keys must be strictly monotonically increasing based on major type, \
                 byte length and then by byte-wise lexical order."
            }
        }
    }

    fn decode_complete_data_item(
        &mut self,
        allow_invalid_utf8: bool,
        max_nesting_level: i32,
        is_key: bool,
    ) -> Option<Value> {
        if !(0..=CBOR_MAX_DEPTH).contains(&max_nesting_level) {
            self.error_code = DecoderError::TooMuchNesting;
            return None;
        }

        let header = self.decode_data_item_header()?;
        match header.major_type {
            Some(Type::Unsigned) => self.decode_value_to_unsigned(header.value),
            Some(Type::Negative) => self.decode_value_to_negative(header.value),
            Some(Type::ByteString) => self.read_byte_string_content(&header),
            Some(Type::String) => self.read_string_content(&header, allow_invalid_utf8 && !is_key),
            Some(Type::Array) => {
                if is_key {
                    self.error_code = DecoderError::IncorrectMapKeyType;
                    return None;
                }
                self.read_array_content(&header, allow_invalid_utf8, max_nesting_level)
            }
            Some(Type::Map) => {
                if is_key {
                    self.error_code = DecoderError::IncorrectMapKeyType;
                    return None;
                }
                self.read_map_content(&header, allow_invalid_utf8, max_nesting_level)
            }
            Some(Type::SimpleValue) => {
                if is_key {
                    self.error_code = DecoderError::IncorrectMapKeyType;
                    return None;
                }
                self.decode_to_simple_value(&header)
            }
            Some(Type::InvalidUtf8) | None => {
                self.error_code = DecoderError::UnsupportedMajorType;
                None
            }
        }
    }

    fn decode_data_item_header(&mut self) -> Option<DataItemHeader> {
        let initial_byte = self.read_byte()?;
        let major_type = get_major_type(initial_byte);
        let additional_info = get_additional_info(initial_byte);
        let value = self.read_variadic_length_integer(additional_info)?;
        Some(DataItemHeader {
            major_type,
            additional_info,
            value,
        })
    }

    fn read_variadic_length_integer(&mut self, additional_info: u8) -> Option<u64> {
        let additional_bytes: u8 = match additional_info {
            0..=23 => return Some(u64::from(additional_info)),
            ADDITIONAL_INFORMATION_1_BYTE => 1,
            ADDITIONAL_INFORMATION_2_BYTES => 2,
            ADDITIONAL_INFORMATION_4_BYTES => 4,
            ADDITIONAL_INFORMATION_8_BYTES => 8,
            _ => {
                self.error_code = DecoderError::UnknownAdditionalInfo;
                return None;
            }
        };

        let bytes = self.read_bytes(u64::from(additional_bytes))?;
        let int_data = bytes
            .iter()
            .fold(0u64, |acc, byte| (acc << 8) | u64::from(*byte));
        if self.is_encoding_minimal(additional_bytes, int_data) {
            Some(int_data)
        } else {
            None
        }
    }

    fn decode_value_to_negative(&mut self, value: u64) -> Option<Value> {
        // The value is -1 - value, which fits in an i64 exactly when value
        // does.
        let Ok(value) = i64::try_from(value) else {
            self.error_code = DecoderError::OutOfRangeIntegerValue;
            return None;
        };
        Some(Value::Integer(-value - 1))
    }

    fn decode_value_to_unsigned(&mut self, value: u64) -> Option<Value> {
        match i64::try_from(value) {
            Ok(value) => Some(Value::Integer(value)),
            Err(_) => {
                self.error_code = DecoderError::OutOfRangeIntegerValue;
                None
            }
        }
    }

    fn decode_to_simple_value(&mut self, header: &DataItemHeader) -> Option<Value> {
        // `read_variadic_length_integer` provides this bound (`CHECK_LE`).
        assert!(header.additional_info <= 27);
        // Floating point numbers.
        if header.additional_info > 24 {
            self.error_code = DecoderError::UnsupportedFloatingPointValue;
            return None;
        }

        // Since `additional_info` is at most 24, `read_variadic_length_integer`
        // also keeps the value in one byte here (`CHECK_LE`).
        assert!(header.value <= 255);
        let simple_value = if header.value == SimpleValue::False as u64 {
            Some(Value::Bool(false))
        } else if header.value == SimpleValue::True as u64 {
            Some(Value::Bool(true))
        } else if header.value == SimpleValue::Null as u64 {
            Some(Value::Null)
        } else if header.value == SimpleValue::Undefined as u64 {
            Some(Value::Undefined)
        } else {
            None
        };
        if simple_value.is_none() {
            self.error_code = DecoderError::UnsupportedSimpleValue;
        }
        simple_value
    }

    fn read_string_content(
        &mut self,
        header: &DataItemHeader,
        allow_invalid_utf8: bool,
    ) -> Option<Value> {
        let bytes = self.read_bytes(header.value)?;
        if let Ok(text) = std::str::from_utf8(bytes) {
            return Some(Value::String(text.to_owned()));
        }
        if allow_invalid_utf8 {
            return Some(Value::InvalidUtf8(bytes.to_vec()));
        }
        self.error_code = DecoderError::InvalidUtf8;
        None
    }

    fn read_byte_string_content(&mut self, header: &DataItemHeader) -> Option<Value> {
        let bytes = self.read_bytes(header.value)?;
        Some(Value::ByteString(bytes.to_vec()))
    }

    fn read_array_content(
        &mut self,
        header: &DataItemHeader,
        allow_invalid_utf8: bool,
        max_nesting_level: i32,
    ) -> Option<Value> {
        // The length is not used to reserve memory: each element consumes at
        // least one byte, so truncated input ends the loop.
        let mut cbor_array = Vec::new();
        for _ in 0..header.value {
            let element = self.decode_complete_data_item(
                allow_invalid_utf8,
                max_nesting_level - 1,
                /*is_key=*/ false,
            )?;
            cbor_array.push(element);
        }
        Some(Value::Array(cbor_array))
    }

    fn read_map_content(
        &mut self,
        header: &DataItemHeader,
        allow_invalid_utf8: bool,
        max_nesting_level: i32,
    ) -> Option<Value> {
        let mut items: Vec<(Value, Value)> = Vec::new();
        for _ in 0..header.value {
            let key = self.decode_complete_data_item(
                allow_invalid_utf8,
                max_nesting_level - 1,
                /*is_key=*/ true,
            )?;

            if let Some((last_key, _)) = items.last() {
                if !Less::call(&Less, last_key, &key) {
                    self.error_code = DecoderError::OutOfOrderOrDuplicateKey;
                    return None;
                }
            }

            let value = self.decode_complete_data_item(
                allow_invalid_utf8,
                max_nesting_level - 1,
                /*is_key=*/ false,
            )?;
            items.push((key, value));
        }
        Some(Value::Map(MapValue::from_sorted_unique(items)))
    }

    fn read_byte(&mut self) -> Option<u8> {
        self.read_bytes(1).and_then(|bytes| bytes.first().copied())
    }

    fn read_bytes(&mut self, num_bytes: u64) -> Option<&'a [u8]> {
        let available = u64::try_from(self.rest.len()).unwrap_or(u64::MAX);
        if available < num_bytes {
            self.error_code = DecoderError::IncompleteCborData;
            return None;
        }
        // `num_bytes` is at most `rest.len()`, so it fits in a `usize`.
        let count = usize::try_from(num_bytes).ok()?;
        let head = self.rest.get(..count)?;
        self.rest = self.rest.get(count..)?;
        Some(head)
    }

    fn is_encoding_minimal(&mut self, additional_bytes: u8, uint_data: u64) -> bool {
        // The largest value that a shorter encoding could hold: 0 for one byte,
        // then 2^8 - 1, 2^16 - 1 and 2^32 - 1.
        let shift = 8u32 * u32::from(additional_bytes >> 1);
        let limit = (1u64 << shift) - 1;
        if (additional_bytes == 1 && uint_data < 24) || uint_data <= limit {
            self.error_code = DecoderError::NonMinimalCborEncoding;
            return false;
        }
        true
    }
}

/// `GetMajorType`. Major type 6 has no `Type` and gives `None`.
fn get_major_type(initial_data_byte: u8) -> Option<Type> {
    match (initial_data_byte & MAJOR_TYPE_MASK) >> MAJOR_TYPE_BIT_SHIFT {
        0 => Some(Type::Unsigned),
        1 => Some(Type::Negative),
        2 => Some(Type::ByteString),
        3 => Some(Type::String),
        4 => Some(Type::Array),
        5 => Some(Type::Map),
        7 => Some(Type::SimpleValue),
        _ => None,
    }
}

/// `GetAdditionalInfo`.
fn get_additional_info(initial_data_byte: u8) -> u8 {
    initial_data_byte & ADDITIONAL_INFORMATION_MASK
}

/// The `ScopedMetricsReporter` of `reader.cc`, run after the parse. The
/// durations are wall-clock only: the standard library has no per-thread CPU
/// clock, so the on-CPU and off-CPU histograms are not recorded.
fn record_read_metrics(started: Instant, payload_size: usize, error_code: DecoderError) {
    let elapsed = started.elapsed();
    let histograms = crate::uma_histograms();
    histograms.record("CBOR.Read.Result", error_code as i64);
    // `saturated_cast<int>`.
    let size = payload_size.min(i32::MAX as usize);
    histograms.record("CBOR.Read.Size", i64::try_from(size).unwrap_or(i64::MAX));
    histograms.record(
        "CBOR.Read.Duration",
        i64::try_from(elapsed.as_micros()).unwrap_or(i64::MAX),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_major_type_maps_the_top_three_bits() {
        assert_eq!(get_major_type(0x00), Some(Type::Unsigned));
        assert_eq!(get_major_type(0x20), Some(Type::Negative));
        assert_eq!(get_major_type(0xC0), None);
        assert_eq!(get_major_type(0xE0), Some(Type::SimpleValue));
        assert_eq!(get_additional_info(0xFF), 0x1F);
    }

    #[test]
    fn max_value_is_the_last_error_code() {
        assert_eq!(DecoderError::MAX_VALUE as i32, 15);
    }

    #[test]
    fn error_messages_are_stable() {
        assert_eq!(
            Reader::error_code_to_string(DecoderError::TooMuchNesting),
            "Too much nesting."
        );
    }
}
