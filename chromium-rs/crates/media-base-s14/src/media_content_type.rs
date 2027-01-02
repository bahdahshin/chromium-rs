// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/media_content_type.{h,cc}`.

use chromium_base::time::TimeDelta;

/// Shortest duration, in seconds, of content that is not transient.
pub const MINIMUM_CONTENT_DURATION_SECS: i64 = 5;

/// The type of media content, by its duration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaContentType {
    /// Content that lasts.
    Persistent,
    /// Short content.
    Transient,
    /// Content that is played once.
    OneShot,
    /// Ambient content.
    Ambient,
}

/// The largest value of `MediaContentType`.
pub const MEDIA_CONTENT_TYPE_MAX: MediaContentType = MediaContentType::Ambient;

/// Returns `Persistent` for a zero duration or a duration longer than
/// `MINIMUM_CONTENT_DURATION_SECS`, and `Transient` otherwise.
pub fn duration_to_media_content_type(duration: TimeDelta) -> MediaContentType {
    if duration == TimeDelta::ZERO || duration > TimeDelta::from_secs(MINIMUM_CONTENT_DURATION_SECS)
    {
        MediaContentType::Persistent
    } else {
        MediaContentType::Transient
    }
}
