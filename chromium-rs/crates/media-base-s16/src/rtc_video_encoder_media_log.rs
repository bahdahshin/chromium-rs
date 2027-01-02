// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/platform/peerconnection/
//! rtc_video_encoder_media_log.h` and `.cc`.
//!
//! The media log of the RTC video encoder. Each record is written to the
//! log as JSON.
//!
//! The C++ `AddLogRecordLocked` takes a `unique_ptr`, which may be null. In
//! Rust the record is always present, so the null check of the C++ is not
//! needed. The C++ `LOG(INFO)` goes to stderr here, as in Chromium.

use media_base_s4::media_log_record::MediaLogRecord;
use media_base_s6::media_log::{MediaLog, MediaLogBackend};

/// `blink::RTCVideoEncoderMediaLog`.
#[derive(Debug, Default)]
pub struct RtcVideoEncoderMediaLog;

impl RtcVideoEncoderMediaLog {
    /// `RTCVideoEncoderMediaLog::RTCVideoEncoderMediaLog()`.
    pub fn new() -> Self {
        Self
    }

    /// The log line for `record`: `MediaLog: ` and the JSON of its parameters.
    /// The C++ `WriteJson` returns an optional that `value_or("")` turns into
    /// an empty string. `to_json` is never empty here.
    pub fn format_record(record: &MediaLogRecord) -> String {
        let params = chromium_base::value::Value::Dict(record.params.clone()).to_json();
        format!("MediaLog: {params}")
    }

    /// Returns this log as a `MediaLog` that uses it as its backend.
    pub fn into_media_log(self) -> MediaLog {
        MediaLog::with_backend(Box::new(self))
    }
}

impl MediaLogBackend for RtcVideoEncoderMediaLog {
    /// `AddLogRecordLocked`: logs the record at INFO.
    fn add_log_record_locked(&mut self, record: MediaLogRecord) {
        eprintln!("{}", Self::format_record(&record));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::{Dict, Value};

    #[test]
    fn format_record_writes_params_as_json() {
        let mut params = Dict::new();
        params.insert("frames".to_string(), Value::Int(3));
        let record = MediaLogRecord {
            params,
            ..MediaLogRecord::default()
        };
        assert_eq!(
            RtcVideoEncoderMediaLog::format_record(&record),
            "MediaLog: {\"frames\":3}"
        );
    }

    #[test]
    fn empty_params_give_empty_object() {
        let record = MediaLogRecord::default();
        assert_eq!(
            RtcVideoEncoderMediaLog::format_record(&record),
            "MediaLog: {}"
        );
    }
}
