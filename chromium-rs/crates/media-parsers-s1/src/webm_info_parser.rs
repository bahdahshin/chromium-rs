// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `media/formats/webm/webm_info_parser.{h,cc}`: the WebM Info element.
//!
//! The parser itself is ported in the `webm-parser` crate, as
//! [`webm_parser::info_parser::WebMInfoParser`]. This module gives it the
//! C++ name and the C++ member functions, and each call goes to that parser,
//! so the code is not written twice.
//!
//! The getters return `Option` where C++ returns the sentinel `-1` for a value
//! that was not parsed. Otherwise the values are the same.

use std::time::SystemTime;

use webm_parser::parser::ParseError;
use webm_parser::parser::WebMParserClient;

/// `WebMInfoParser`.
#[derive(Debug, Default)]
pub struct WebMInfoParser {
    inner: webm_parser::info_parser::WebMInfoParser,
}

impl WebMInfoParser {
    /// `WebMInfoParser::WebMInfoParser()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `WebMInfoParser::Parse(buf)`. Returns the number of bytes consumed once
    /// the whole Info element is parsed. Returns `Ok(0)` if more data is
    /// needed, and an error if the data is malformed.
    pub fn parse(&mut self, buf: &[u8]) -> Result<usize, ParseError> {
        self.inner.parse(buf)
    }

    /// `WebMInfoParser::timecode_scale_ns()`. `None` if it was not parsed.
    pub fn timecode_scale_ns(&self) -> Option<i64> {
        self.inner.timecode_scale_ns()
    }

    /// `WebMInfoParser::duration()`. `None` if it was not parsed.
    pub fn duration(&self) -> Option<f64> {
        self.inner.duration()
    }

    /// `WebMInfoParser::date_utc()`. `None` if it was not parsed.
    pub fn date_utc(&self) -> Option<SystemTime> {
        self.inner.date_utc()
    }
}

impl WebMParserClient for WebMInfoParser {
    fn on_list_start(&mut self, id: u32) -> bool {
        self.inner.on_list_start(id)
    }

    fn on_list_end(&mut self, id: u32) -> bool {
        self.inner.on_list_end(id)
    }

    fn on_uint(&mut self, id: u32, value: i64) -> bool {
        self.inner.on_uint(id, value)
    }

    fn on_float(&mut self, id: u32, value: f64) -> bool {
        self.inner.on_float(id, value)
    }

    fn on_binary(&mut self, id: u32, data: &[u8]) -> bool {
        self.inner.on_binary(id, data)
    }

    fn on_string(&mut self, id: u32, value: &[u8]) -> bool {
        self.inner.on_string(id, value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An Info element with a TimecodeScale child of 1000.
    const INFO_WITH_TIMECODE_SCALE: [u8; 11] = [
        0x15, 0x49, 0xA9, 0x66, // Info ID
        0x86, // size 6
        0x2A, 0xD7, 0xB1, // TimecodeScale ID
        0x82, // size 2
        0x03, 0xE8, // 1000
    ];

    /// An empty Info element.
    const EMPTY_INFO: [u8; 5] = [0x15, 0x49, 0xA9, 0x66, 0x80];

    #[test]
    fn parses_timecode_scale() {
        let mut parser = WebMInfoParser::new();
        assert_eq!(parser.timecode_scale_ns(), None);
        assert_eq!(parser.parse(&INFO_WITH_TIMECODE_SCALE), Ok(11));
        assert_eq!(parser.timecode_scale_ns(), Some(1000));
        assert_eq!(parser.duration(), None);
        assert_eq!(parser.date_utc(), None);
    }

    #[test]
    fn missing_timecode_scale_is_the_default() {
        // C++ OnListEnd sets 1000000 when the Info element has no scale.
        let mut parser = WebMInfoParser::new();
        assert_eq!(parser.parse(&EMPTY_INFO), Ok(5));
        assert_eq!(parser.timecode_scale_ns(), Some(1_000_000));
    }

    #[test]
    fn partial_element_consumes_nothing() {
        let mut parser = WebMInfoParser::new();
        assert_eq!(parser.parse(&INFO_WITH_TIMECODE_SCALE[..6]), Ok(0));
    }

    #[test]
    fn zero_timecode_scale_is_rejected() {
        // C++ OnUInt returns false for a scale that is not above zero.
        let zero_scale = [0x15, 0x49, 0xA9, 0x66, 0x85, 0x2A, 0xD7, 0xB1, 0x81, 0x00];
        let mut parser = WebMInfoParser::new();
        assert!(parser.parse(&zero_scale).is_err());
        assert_eq!(parser.timecode_scale_ns(), None);
    }
}
