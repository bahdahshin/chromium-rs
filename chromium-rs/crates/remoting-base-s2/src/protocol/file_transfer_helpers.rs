// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Helpers for file transfer errors. Ports
//! `remoting/protocol/file_transfer_helpers.{h,cc}`.

use std::fmt::Write;

use chromium_proto::remoting::proto::file_transfer::{FileTransfer_Error, FileTransfer_Error_Type};

use crate::result::Result;
use crate::source_location::SourceLocation;

/// The result of a file transfer operation.
pub type FileTransferResult<SuccessType> = Result<SuccessType, FileTransfer_Error>;

/// Makes a `FileTransfer_Error` at `location`. `location` is a `base::Location`
/// in C++, which is `remoting_base_s1::loggable::Location` here, or a
/// `SourceLocation`.
pub fn make_file_transfer_error(
    location: impl Into<SourceLocation>,
    error_type: FileTransfer_Error_Type,
    api_error_code: Option<i32>,
) -> FileTransfer_Error {
    let location = location.into();
    FileTransfer_Error {
        r#type: Some(error_type),
        api_error_code,
        function: Some(location.function_name().unwrap_or("").to_string()),
        source_file: Some(location.file_name().unwrap_or("").to_string()),
        // The line number is a `uint32` in the message. A line of -1 wraps, as
        // the conversion from `int` does in C++.
        line_number: Some(location.line_number() as u32),
        ..FileTransfer_Error::default()
    }
}

/// `operator<<` for `FileTransfer_Error`: `[file:line (function): code]`, where
/// the code is only shown if it is set. The orphan rule keeps `Display` out of
/// this crate, so this is a function.
pub fn file_transfer_error_to_string(error: &FileTransfer_Error) -> String {
    let mut text = String::new();
    // Writing to a `String` does not fail.
    let _ = write!(
        text,
        "[{}:{} ({})",
        error.source_file(),
        error.line_number(),
        error.function()
    );
    if error.has_api_error_code() {
        let _ = write!(text, ": {}", error.api_error_code());
    }
    text.push(']');
    text
}
