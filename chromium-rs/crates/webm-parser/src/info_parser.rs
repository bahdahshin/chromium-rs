// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Parser for the WebM Info element.
//!
//! Ported from media/formats/webm/webm_info_parser.{h,cc}.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::constants::{ID_DATE_UTC, ID_DURATION, ID_INFO, ID_TIMECODE_SCALE};
use crate::parser::{ParseError, WebMListParser, WebMParserClient};

/// Timecode scale in nanoseconds, used when the Info element has no
/// TimecodeScale child.
const DEFAULT_TIMECODE_SCALE_NS: i64 = 1_000_000;

/// Seconds from 1970-01-01T00:00:00Z to 2001-01-01T00:00:00Z.
const UNIX_SECONDS_AT_2001_EPOCH: u64 = 978_307_200;

/// Parses a WebM Info element and keeps its timecode scale, duration and
/// creation date.
#[derive(Debug, Default)]
pub struct WebMInfoParser {
    timecode_scale_ns: Option<i64>,
    duration: Option<f64>,
    date_utc: Option<SystemTime>,
}

impl WebMInfoParser {
    /// Parses an Info element from `buf`.
    ///
    /// Returns the number of bytes consumed once the whole element has been
    /// parsed. Returns `Ok(0)` if more data is needed; nothing is consumed in
    /// that case. Returns an error if the data is malformed.
    ///
    /// The timecode scale and duration are reset on each call. The creation
    /// date is kept from earlier calls if this element does not contain one.
    pub fn parse(&mut self, buf: &[u8]) -> Result<usize, ParseError> {
        self.timecode_scale_ns = None;
        self.duration = None;

        let (result, complete) = {
            let mut list = WebMListParser::new(ID_INFO, self).ok_or(ParseError)?;
            let result = list.parse(buf)?;
            (result, list.is_parsing_complete())
        };
        // Only complete Info elements are reported. Partial input is consumed
        // later once the whole element has arrived.
        Ok(if complete { result } else { 0 })
    }

    /// Returns the timecode scale in nanoseconds. This is the default of
    /// 1000000 if the element has no TimecodeScale child.
    pub fn timecode_scale_ns(&self) -> Option<i64> {
        self.timecode_scale_ns
    }

    /// Returns the duration, if one was parsed.
    pub fn duration(&self) -> Option<f64> {
        self.duration
    }

    /// Returns the creation date, if one was parsed. The date counts from
    /// 2001-01-01T00:00:00Z.
    pub fn date_utc(&self) -> Option<SystemTime> {
        self.date_utc
    }
}

/// Converts a number of microseconds since 2001-01-01T00:00:00Z to a
/// `SystemTime`.
fn date_from_micros_since_2001(micros: i64) -> Option<SystemTime> {
    let epoch = UNIX_EPOCH.checked_add(Duration::from_secs(UNIX_SECONDS_AT_2001_EPOCH))?;
    let magnitude = Duration::from_micros(micros.unsigned_abs());
    if micros >= 0 {
        epoch.checked_add(magnitude)
    } else {
        epoch.checked_sub(magnitude)
    }
}

impl WebMParserClient for WebMInfoParser {
    fn on_list_start(&mut self, _id: u32) -> bool {
        true
    }

    fn on_list_end(&mut self, id: u32) -> bool {
        if id == ID_INFO && self.timecode_scale_ns.is_none() {
            self.timecode_scale_ns = Some(DEFAULT_TIMECODE_SCALE_NS);
        }
        true
    }

    fn on_uint(&mut self, id: u32, value: i64) -> bool {
        if id != ID_TIMECODE_SCALE {
            return true;
        }
        if value <= 0 {
            return false;
        }
        if self.timecode_scale_ns.is_some() {
            return false;
        }
        self.timecode_scale_ns = Some(value);
        true
    }

    fn on_float(&mut self, id: u32, value: f64) -> bool {
        if id != ID_DURATION {
            return false;
        }
        // The C++ code uses -1 as the "unset" marker, so a duration of exactly
        // -1.0 does not count as set and may be replaced. This is kept as is.
        if matches!(self.duration, Some(existing) if existing != -1.0) {
            return false;
        }
        self.duration = Some(value);
        true
    }

    fn on_binary(&mut self, id: u32, data: &[u8]) -> bool {
        if id != ID_DATE_UTC {
            return true;
        }
        let Ok(bytes) = <[u8; 8]>::try_from(data) else {
            return false;
        };
        let nanos = i64::from_be_bytes(bytes);
        match date_from_micros_since_2001(nanos / 1000) {
            Some(date) => {
                self.date_utc = Some(date);
                true
            }
            None => false,
        }
    }

    fn on_string(&mut self, _id: u32, _value: &[u8]) -> bool {
        true
    }
}
