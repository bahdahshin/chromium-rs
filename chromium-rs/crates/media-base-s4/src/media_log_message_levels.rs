// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/media_log_message_levels.h` and `.cc`.

/// The level of a media log message. The C++ names are `kERROR`, `kWARNING`,
/// `kINFO` and `kDEBUG`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MediaLogMessageLevel {
    Error,
    Warning,
    Info,
    Debug,
}

/// `MediaLogMessageLevelToString`: the lower-case name of the level.
pub fn media_log_message_level_to_string(level: MediaLogMessageLevel) -> &'static str {
    match level {
        MediaLogMessageLevel::Error => "error",
        MediaLogMessageLevel::Warning => "warning",
        MediaLogMessageLevel::Info => "info",
        MediaLogMessageLevel::Debug => "debug",
    }
}
