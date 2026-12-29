// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/filter/source_stream.h` and `net/filter/source_stream.cc`.
//!
//! A `SourceStream` is one filter in the chain that decodes a response body.
//! The C++ base class keeps the stream type. Here that is `SourceStreamBase`,
//! which a stream embeds.

use std::rc::Rc;

use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::io_buffer::IOBuffer;
use net_http_s1::source_stream_type::SourceStreamType;

/// The state that every `SourceStream` keeps: its type. This is the C++
/// `SourceStream` base class, which is copied in place of inheritance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceStreamBase {
    type_: SourceStreamType,
}

impl SourceStreamBase {
    /// `SourceStream(SourceStreamType type)`.
    pub fn new(type_: SourceStreamType) -> Self {
        SourceStreamBase { type_ }
    }

    /// `SourceStream::type()`.
    pub fn stream_type(&self) -> SourceStreamType {
        self.type_
    }
}

/// `net::SourceStream`: a stream of decoded bytes.
pub trait SourceStream {
    /// `type()`: the type of this stream. A stream returns the value it was
    /// created with, as `SourceStreamBase::stream_type` does.
    fn stream_type(&self) -> SourceStreamType;

    /// Starts a read into `dest_buffer`, of at most `buffer_size` bytes.
    ///
    /// If the read completes synchronously, it returns the number of bytes
    /// read, where 0 means EOF. The bytes are written into `dest_buffer`, and
    /// `callback` is not called. If the read completes asynchronously, it
    /// returns `ERR_IO_PENDING`, and calls `callback` once with an error code
    /// or the count of bytes read. The stream keeps a reference to
    /// `dest_buffer` until the read completes, so the buffer is not freed
    /// in between.
    fn read(
        &mut self,
        dest_buffer: Rc<dyn IOBuffer>,
        buffer_size: i32,
        callback: CompletionOnceCallback,
    ) -> i32;

    /// A string for UMA and NetLog. It names the stream.
    fn description(&self) -> String;

    /// Returns true if there may be more bytes to read. This is not a
    /// guarantee. If it returns false, the stream is complete.
    fn may_have_more_bytes(&self) -> bool;
}

/// `SourceStream::Description()` in the base class: the empty string. A
/// subclass that does not override `description` can return this.
pub fn default_description() -> String {
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_keeps_the_type() {
        let base = SourceStreamBase::new(SourceStreamType::Gzip);
        assert_eq!(SourceStreamType::Gzip, base.stream_type());
    }

    #[test]
    fn default_description_is_empty() {
        assert_eq!("", default_description());
    }
}
