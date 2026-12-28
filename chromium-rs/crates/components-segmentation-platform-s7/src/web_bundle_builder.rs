// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/web_package/web_bundle_builder.h` and `.cc`.
//!
//! [`WebBundleBuilder`] writes a Web Bundle in the b2 format: a CBOR array
//! with the sections "primary", "index" and "responses", followed by an
//! 8-byte big-endian size at the end.

use std::collections::BTreeMap;

use components_cbor_s1::values::{ArrayValue, MapValue, Value, ValueView};
use components_cbor_s1::writer::{Config, Writer, DEFAULT_MAX_NESTING_DEPTH};
use url_s2::gurl::GURL;

/// `web_package::BundleVersion`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BundleVersion {
    /// `BundleVersion::kB2`.
    KB2,
}

/// `WebBundleBuilder::Headers`: name and value of each response header.
pub type Headers = Vec<(String, String)>;

/// `WebBundleBuilder::ResponseLocation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResponseLocation {
    /// Offset of the response in the responses section, without the array
    /// header. `int64_t` in C++.
    pub offset: i64,
    /// Encoded length of the response. `int64_t` in C++.
    pub length: i64,
}

/// `web_package::WebBundleBuilder`: creates a Web Bundle.
#[derive(Debug)]
pub struct WebBundleBuilder {
    writer_config: Config,
    section_lengths: ArrayValue,
    sections: ArrayValue,
    /// Entries of the "index" section, sorted by URL, as a `std::map`.
    delayed_index: BTreeMap<String, ResponseLocation>,
    responses: ArrayValue,
    current_responses_offset: i64,
}

/// `CreateByteString`: a byte string value holding `s`.
fn create_byte_string(s: &[u8]) -> Value {
    Value::ByteString(s.to_vec())
}

/// `CreateHeaderMap`: a map from header name to value. A name that is already
/// in the map keeps its first value, as `flat_map::insert` does.
fn create_header_map(headers: &Headers) -> Value {
    let mut map = MapValue::new();
    for (name, value) in headers {
        map.insert(
            create_byte_string(name.as_bytes()),
            create_byte_string(value.as_bytes()),
        );
    }
    Value::Map(map)
}

/// `GetNumUintBytes`: the number of bytes that the CBOR argument of `value`
/// takes after the initial byte.
fn get_num_uint_bytes(value: u64) -> u64 {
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

/// `*cbor::Writer::Write(value, config)`: the encoded bytes.
///
/// # Panics
///
/// Panics if the writer fails. The values that this file builds are nested
/// less than the default depth limit, and their strings are valid UTF-8, or
/// are written only when `allow_invalid_utf8_for_testing` is set, so the
/// writer does not fail for them.
fn encode_with(value: &Value, config: &Config) -> Vec<u8> {
    match Writer::write_with_config(ValueView::from(value), config) {
        Some(bytes) => bytes,
        None => panic!("CBOR writer failed on a value of a web bundle"),
    }
}

/// `GURL::spec()` as text. A canonical spec is ASCII, so the conversion is
/// exact.
fn spec_str(url: &GURL) -> String {
    String::from_utf8_lossy(url.spec()).into_owned()
}

impl WebBundleBuilder {
    /// `WebBundleBuilder::WebBundleBuilder(version, allow_invalid_utf8...)`.
    ///
    /// `BundleVersion` has only `kB2`, so the C++ `DCHECK_EQ` always holds and
    /// the version is not stored.
    pub fn new(version: BundleVersion, allow_invalid_utf8_strings_for_testing: bool) -> Self {
        // Currently the only supported bundle format is b2.
        match version {
            BundleVersion::KB2 => {}
        }
        let writer_config = Config {
            max_nesting_level: DEFAULT_MAX_NESTING_DEPTH as i32,
            allow_invalid_utf8_for_testing: allow_invalid_utf8_strings_for_testing,
            use_rust: None,
        };
        WebBundleBuilder {
            writer_config,
            section_lengths: ArrayValue::new(),
            sections: ArrayValue::new(),
            delayed_index: BTreeMap::new(),
            responses: ArrayValue::new(),
            current_responses_offset: 0,
        }
    }

    /// `GetCborValueOfURL`: a text string, or an invalid UTF-8 string when the
    /// builder allows it for tests.
    fn get_cbor_value_of_url(&self, url: &str) -> Value {
        if self.writer_config.allow_invalid_utf8_for_testing {
            return Value::invalid_utf8_string_value_for_testing(url);
        }
        Value::from(url)
    }

    /// `Encode`.
    fn encode(&self, value: &Value) -> Vec<u8> {
        encode_with(value, &self.writer_config)
    }

    /// `EncodedLength`.
    fn encoded_length(&self, value: &Value) -> i64 {
        self.encode(value).len() as i64
    }

    /// `WebBundleBuilder::AddExchange(const GURL&, ...)`.
    pub fn add_exchange_gurl(&mut self, url: &GURL, response_headers: &Headers, payload: &[u8]) {
        self.add_exchange(&spec_str(url), response_headers, payload);
    }

    /// `WebBundleBuilder::AddExchange(std::string_view, ...)`.
    pub fn add_exchange(&mut self, url: &str, response_headers: &Headers, payload: &[u8]) {
        let location = self.add_response(response_headers, payload);
        self.add_index_entry(url, location);
    }

    /// `WebBundleBuilder::AddResponse`.
    pub fn add_response(&mut self, headers: &Headers, payload: &[u8]) -> ResponseLocation {
        let response = Value::Array(vec![
            Value::ByteString(self.encode(&create_header_map(headers))),
            create_byte_string(payload),
        ]);
        let response_length = self.encoded_length(&response);
        let result = ResponseLocation {
            offset: self.current_responses_offset,
            length: response_length,
        };
        self.current_responses_offset += response_length;
        self.responses.push(response);
        result
    }

    /// `WebBundleBuilder::AddIndexEntry(const GURL&, ...)`.
    pub fn add_index_entry_gurl(&mut self, url: &GURL, response_location: ResponseLocation) {
        self.add_index_entry(&spec_str(url), response_location);
    }

    /// `WebBundleBuilder::AddIndexEntry(std::string_view, ...)`. The first
    /// entry for a URL is kept, as `std::map::insert` does.
    pub fn add_index_entry(&mut self, url: &str, response_location: ResponseLocation) {
        self.delayed_index
            .entry(url.to_string())
            .or_insert(response_location);
    }

    /// `WebBundleBuilder::AddSection`.
    pub fn add_section(&mut self, name: &str, section: Value) {
        self.section_lengths.push(Value::from(name));
        self.section_lengths
            .push(Value::Integer(self.encoded_length(&section)));
        self.sections.push(section);
    }

    /// `WebBundleBuilder::AddPrimaryURL(const GURL&)`.
    pub fn add_primary_url_gurl(&mut self, url: &GURL) {
        self.add_primary_url(&spec_str(url));
    }

    /// `WebBundleBuilder::AddPrimaryURL(std::string_view)`.
    pub fn add_primary_url(&mut self, url: &str) {
        let value = self.get_cbor_value_of_url(url);
        self.add_section("primary", value);
    }

    /// `WebBundleBuilder::CreateBundle`.
    pub fn create_bundle(&mut self) -> Vec<u8> {
        // Now that the number of responses is known, shift all offsets by the
        // bytes of the CBOR array header, and build the index section.
        let initial_offset = 1 + get_num_uint_bytes(self.responses.len() as u64) as i64;
        let mut index = MapValue::new();
        for (url, location) in &self.delayed_index {
            let index_value_array = vec![
                Value::Integer(location.offset + initial_offset),
                Value::Integer(location.length),
            ];
            index.insert(
                self.get_cbor_value_of_url(url),
                Value::Array(index_value_array),
            );
        }
        self.add_section("index", Value::Map(index));
        let responses = self.responses.clone();
        self.add_section("responses", Value::Array(responses));
        self.create_top_level()
    }

    /// `WebBundleBuilder::CreateTopLevel`.
    fn create_top_level(&self) -> Vec<u8> {
        let toplevel_array = vec![
            create_byte_string("🌐📦".as_bytes()),
            create_byte_string(b"b2\0\0"),
            Value::ByteString(self.encode(&Value::Array(self.section_lengths.clone()))),
            Value::Array(self.sections.clone()),
            // A dummy 8-byte byte string, overwritten with the size below.
            Value::ByteString(vec![0u8; 8]),
        ];

        let mut bundle = self.encode(&Value::Array(toplevel_array));
        // Overwrite the dummy byte string with the actual size.
        let size = (bundle.len() as u64).to_be_bytes();
        let len = bundle.len();
        bundle[len - 8..].copy_from_slice(&size);
        bundle
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&str, &str)]) -> Headers {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn last_8_bytes(bundle: &[u8]) -> u64 {
        let mut written = [0u8; 8];
        written.copy_from_slice(&bundle[bundle.len() - 8..]);
        u64::from_be_bytes(written)
    }

    #[test]
    fn correct_web_bundle_size_is_written() {
        let mut builder = WebBundleBuilder::new(BundleVersion::KB2, false);
        builder.add_exchange(
            "https://test.example.com/",
            &headers(&[(":status", "200"), ("content-type", "text/plain")]),
            b"payload",
        );
        let bundle = builder.create_bundle();
        assert_eq!(bundle.len() as u64, last_8_bytes(&bundle));
    }

    #[test]
    fn response_locations_are_consecutive() {
        // Each response starts where the previous one ends, relative to the
        // start of the responses array.
        let mut builder = WebBundleBuilder::new(BundleVersion::KB2, false);
        let h = headers(&[(":status", "200")]);
        let first = builder.add_response(&h, b"one");
        let second = builder.add_response(&h, b"two");
        assert_eq!(first.offset, 0);
        assert_eq!(second.offset, first.length);
        assert_eq!(builder.responses.len(), 2);
    }

    #[test]
    fn many_responses_use_wider_array_header() {
        assert_eq!(get_num_uint_bytes(23), 0);
        assert_eq!(get_num_uint_bytes(24), 1);
        assert_eq!(get_num_uint_bytes(0xFF), 1);
        assert_eq!(get_num_uint_bytes(0x100), 2);
        assert_eq!(get_num_uint_bytes(0xFFFF), 2);
        assert_eq!(get_num_uint_bytes(0x1_0000), 4);
        assert_eq!(get_num_uint_bytes(0xFFFF_FFFF), 4);
        assert_eq!(get_num_uint_bytes(0x1_0000_0000), 8);
    }

    #[test]
    fn duplicate_index_entry_keeps_first() {
        let mut builder = WebBundleBuilder::new(BundleVersion::KB2, false);
        builder.add_index_entry(
            "https://x.example/",
            ResponseLocation {
                offset: 1,
                length: 2,
            },
        );
        builder.add_index_entry(
            "https://x.example/",
            ResponseLocation {
                offset: 9,
                length: 9,
            },
        );
        assert_eq!(
            builder.delayed_index["https://x.example/"],
            ResponseLocation {
                offset: 1,
                length: 2
            }
        );
    }

    #[test]
    fn duplicate_header_keeps_first() {
        let map = create_header_map(&headers(&[("a", "1"), ("a", "2")]));
        assert_eq!(map.get_map().len(), 1);
    }

    #[test]
    fn primary_url_section_is_added() {
        let mut builder = WebBundleBuilder::new(BundleVersion::KB2, false);
        builder.add_primary_url("https://p.example/");
        assert_eq!(builder.section_lengths.len(), 2);
        assert_eq!(builder.section_lengths[0], Value::from("primary"));
        assert_eq!(builder.sections.len(), 1);
        assert_eq!(builder.sections[0], Value::from("https://p.example/"));
    }

    #[test]
    fn invalid_utf8_url_allowed_for_testing() {
        let mut builder = WebBundleBuilder::new(BundleVersion::KB2, true);
        builder.add_primary_url("https://p.example/");
        assert!(builder.sections[0].is_invalid_utf8());
        // Encoding must still succeed with the flag set.
        let _ = builder.create_bundle();
    }
}
