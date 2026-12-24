// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Error messages from the parsers.
//!
//! In the C++ the parsers write to a `MediaLog`, the browser's log of media
//! events. Here the caller passes a `MediaLog` to each parse call, and the
//! parser sends it the same messages, with the same text.

/// Receives the error messages that the C++ sends with `MEDIA_LOG(ERROR, ...)`.
pub trait MediaLog {
    /// Records one error message.
    fn error(&self, message: &str);
}

/// A `MediaLog` that drops every message. The C++ `NullMediaLog`.
#[derive(Clone, Copy, Debug, Default)]
pub struct NullMediaLog;

impl MediaLog for NullMediaLog {
    fn error(&self, _message: &str) {}
}
