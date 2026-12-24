// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The result of reading a box from a buffer that may be incomplete.
//!
//! The C++ `RCHECK_OK_PARSE_RESULT` macro is not needed here. Callers use
//! `?` on a `Result<_, ParseResult>`, or a `match`.

/// Outcome of a top-level box read, after `media/formats/mp4/parse_result.h`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseResult {
    /// Parsing was successful.
    Ok,
    /// The data is invalid. This is usually unrecoverable.
    Error,
    /// More data is needed to parse successfully. Only returned when the
    /// buffer is not the end of the stream.
    NeedMoreData,
}
