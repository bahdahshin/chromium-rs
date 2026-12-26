// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The conversions between `protocol::FileTransfer_Error` and the Mojo
//! `FileTransferError` of `desktop_session.mojom`.
//!
//! In C++ these are the typemap of the Mojo struct. The typemap traits are not
//! in any crate, so the conversion is written here, for the two files that use
//! it. The fields are the same: the error type, the API error code, the
//! function, the source file and the line number.

use chromium_mojom::remoting::host::mojom::desktop_session::{
    FileTransferError, FileTransferError_Type,
};
use chromium_proto::remoting::proto::file_transfer::{FileTransfer_Error, FileTransfer_Error_Type};

/// Converts a protocol error to the Mojo error. The unknown fields are not
/// carried over, as the Mojo struct has no place for them.
pub(crate) fn to_mojom_error(error: &FileTransfer_Error) -> FileTransferError {
    let error_type = error
        .r#type
        .map(|error_type| FileTransferError_Type::from_i32(error_type.0))
        .unwrap_or(None)
        .unwrap_or_default();
    FileTransferError {
        r#type: error_type,
        api_error_code: error.api_error_code,
        function: error.function.clone().unwrap_or_default(),
        source_file: error.source_file.clone().unwrap_or_default(),
        line_number: error.line_number.unwrap_or_default(),
    }
}

/// Converts a Mojo error to the protocol error. A type that the protocol does
/// not know is kept as its number.
pub(crate) fn from_mojom_error(error: FileTransferError) -> FileTransfer_Error {
    FileTransfer_Error {
        r#type: Some(FileTransfer_Error_Type(error.r#type as i32)),
        api_error_code: error.api_error_code,
        function: Some(error.function),
        source_file: Some(error.source_file),
        line_number: Some(error.line_number),
        unknown_fields: Vec::new(),
    }
}
