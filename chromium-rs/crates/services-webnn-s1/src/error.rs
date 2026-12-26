// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/webnn/error.h`.

use chromium_mojom::services::webnn::public::mojom::webnn_error::{Error, Error_Code};

/// Bad message strings for Mojo errors.
pub const BAD_MESSAGE_INVALID_PENDING_CONSTANT: &str = "Invalid constant buffer from renderer.";
pub const BAD_MESSAGE_INVALID_GRAPH: &str = "Invalid graph from renderer.";
pub const BAD_MESSAGE_INVALID_TENSOR: &str = "Invalid tensor from renderer.";
pub const BAD_MESSAGE_ON_BUILT_GRAPH_BUILDER: &str =
    "Invalid message on an MLGraphBuilder which has already built a graph.";
pub const BAD_MESSAGE_INVALID_CONTEXT: &str = "Invalid context from renderer.";
pub const BAD_MESSAGE_INVALID_SYNC_TOKEN: &str = "Invalid sync token from renderer.";
pub const BAD_MESSAGE_GRAPH_BUILDER_BYPASSES_COMPILER: &str =
    "CreateGraphBuilder must go through the Compiler process.";
pub const BAD_MESSAGE_ASYNC_EXPORT_NOT_SUPPORTED: &str =
    "Async ExportTensor is not supported when \
     SyncPointGraphValidation is disabled.";

/// A Mojo result union that can hold an `Error`. C++ `MojoResultType::NewError`.
pub trait NewError {
    /// Wraps `error` in the error variant of the result.
    fn new_error(error: Error) -> Self;
}

/// `webnn::ToError`: builds the error variant of a Mojo result.
pub fn to_error<R: NewError>(error_code: Error_Code, error_message: String) -> R {
    R::new_error(Error {
        code: error_code,
        message: error_message,
    })
}
