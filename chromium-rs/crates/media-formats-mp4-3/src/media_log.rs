// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The log that the MP4 parsers write their messages to.
//!
//! In the C++ this is `media::MediaLog`, used with `MEDIA_LOG(level, log)`.
//! The parsers here take a `&dyn MediaLog`, and call `error` or `debug` where
//! the C++ uses `MEDIA_LOG(ERROR, ...)` or `MEDIA_LOG(DEBUG, ...)`.

/// Receives the messages that the C++ sends with `MEDIA_LOG`.
pub trait MediaLog {
    /// Records an error message, as `MEDIA_LOG(ERROR, ...)` does.
    fn error(&self, message: &str);

    /// Records a debug message, as `MEDIA_LOG(DEBUG, ...)` does.
    fn debug(&self, message: &str);
}

/// A `MediaLog` that drops every message. The C++ `NullMediaLog`.
#[derive(Clone, Copy, Debug, Default)]
pub struct NullMediaLog;

impl MediaLog for NullMediaLog {
    fn error(&self, _message: &str) {}

    fn debug(&self, _message: &str) {}
}
