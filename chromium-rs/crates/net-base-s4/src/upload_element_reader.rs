// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/upload_element_reader.h` and `net/base/upload_element_reader.cc`.
//!
//! The C++ class is an interface with three pure virtual methods, `Init`,
//! `GetContentLength`, `BytesRemaining` and `Read`, and one default method,
//! `IsInMemory`. It is a trait here. The C++ methods that take an `IOBuffer*`
//! take `&mut [u8]` instead, and the buffer length is the slice length.
//!
//! The C++ `DCHECK` that `buf_length` is greater than 0 is left out. A `Read`
//! with an empty slice must still return a value, which implementations give.

use net_base_s2::net_error_list::Error;
use net_base_s3::completion_once_callback::CompletionOnceCallback;

/// An interface to read an upload data element.
pub trait UploadElementReader {
    /// This method must be called before calling any other method. It is not
    /// valid to call any method (other than the destructor) if `init` fails.
    /// It can be called several times. Calling it results in resetting the
    /// state, so the stream is rewound, and any pending `init` or `read` calls
    /// are aborted.
    ///
    /// Initializes the instance synchronously when possible. Otherwise it
    /// initializes asynchronously, returns `ERR_IO_PENDING` and runs
    /// `callback`.
    fn init(&mut self, callback: CompletionOnceCallback) -> Error;

    /// The byte length of the element. For files that do not exist, 0 is
    /// returned, for consistency with Mozilla.
    fn get_content_length(&self) -> u64;

    /// The number of bytes remaining to read.
    fn bytes_remaining(&self) -> u64;

    /// Whether the upload element is entirely in memory. The default is `false`.
    fn is_in_memory(&self) -> bool {
        false
    }

    /// Reads up to `buf.len()` bytes synchronously, and returns the number of
    /// bytes read or an error code when possible. Otherwise it returns
    /// `ERR_IO_PENDING` and runs `callback` with the result.
    fn read(&mut self, buf: &mut [u8], callback: CompletionOnceCallback) -> Error;
}
