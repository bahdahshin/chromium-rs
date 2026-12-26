// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/media_log_record.h`. The header has only types.
//!
//! The C++ `MediaLogRecord::Type` is `MediaLogRecordType` here, and the field
//! `type` is `record_type`, since `type` is a keyword in Rust.

use crate::media_player_logging_id::MediaPlayerLoggingId;
use chromium_base::time::TimeTicks;
use chromium_base::value::Dict;

/// `MediaLogRecord::Type`: what the record holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MediaLogRecordType {
    /// See `media_log_message_levels` for info.
    #[default]
    Message,
    /// See `media_log_properties` for info.
    MediaPropertyChange,
    /// See `media_log_events` for info.
    MediaEventTriggered,
    /// The contents of some `TypedStatus<T>`.
    MediaStatus,
}

impl MediaLogRecordType {
    /// The C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::MediaStatus;
}

/// `MediaLogRecord`: one record of a media log.
///
/// The C++ `params` holds data of different meanings, packed by type. It is
/// kept as a `Dict` here, as the C++ `base::DictValue` is.
#[derive(Clone, Debug, PartialEq)]
pub struct MediaLogRecord {
    pub id: MediaPlayerLoggingId,
    pub record_type: MediaLogRecordType,
    pub params: Dict,
    pub time: TimeTicks,
}

impl Default for MediaLogRecord {
    /// The C++ default constructor leaves `type` uninitialized. This port uses
    /// `Message`, the first value. The ID is 0, the parameters are empty and
    /// the time is the default `TimeTicks`.
    fn default() -> Self {
        Self {
            id: MediaPlayerLoggingId::new(0),
            record_type: MediaLogRecordType::Message,
            params: Dict::new(),
            time: TimeTicks::default(),
        }
    }
}
