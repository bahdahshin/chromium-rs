// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/content_decoding_util.{h,cc}`.
//!
//! `ContentDecodingUtil::Decode` runs a synchronous in-memory source stream
//! through the decoders of `net::FilterSourceStream` and collects the output
//! in a `DataBufferList`.
//!
//! Differences from the C++:
//! - The brotli, gzip and zstd decoders are not in any slice. The caller gives
//!   them as a [`DecodingSourceStreamFactory`] argument, which the C++ does not
//!   have. Its `Decode` makes the decoders itself.
//! - The C++ `SpanSourceStream` refers to the caller's bytes. This port copies
//!   the input into the stream, since a `Box<dyn SourceStream>` cannot keep a
//!   borrow.
//! - The C++ read buffer is `buffer->data()` of the output buffer, written
//!   directly. Here each read goes into a [`FillOnceIOBuffer`], and the bytes
//!   that were read are copied into the output buffer.
//! - The C++ `NOTREACHED()` calls become `assert!`s, which panic. They guard
//!   invariants of the synchronous stream, not data from outside.

use std::rc::Rc;

use net_base_s2::net_error_list::{ERR_IO_PENDING, OK};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::io_buffer::{FillOnceIOBuffer, IOBuffer};
use net_dns_s2::filter::filter_source_stream::{
    create_decoding_source_stream, DecodingSourceStreamFactory,
};
use net_http_s1::source_stream_type::SourceStreamType;
use net_url_request_s3::source_stream::SourceStream;
use services_network_s6::data_buffer_factory::{DataBufferFactory, DataBufferList};

/// The default `buffer_size` of `ContentDecodingUtil::Decode`.
pub const DEFAULT_BUFFER_SIZE: u32 = 64 * 1024;

/// `SpanSourceStream`: an in-memory, synchronous `net::SourceStream`.
///
/// Its reads always complete synchronously, so the callback of `read` is never
/// called.
struct SpanSourceStream {
    data: Vec<u8>,
}

impl SpanSourceStream {
    fn new(data: &[u8]) -> Self {
        Self {
            data: data.to_vec(),
        }
    }
}

impl SourceStream for SpanSourceStream {
    /// The C++ constructor passes `SourceStreamType::kNone`.
    fn stream_type(&self) -> SourceStreamType {
        SourceStreamType::None
    }

    fn read(
        &mut self,
        dest_buffer: Rc<dyn IOBuffer>,
        buffer_size: i32,
        _callback: CompletionOnceCallback,
    ) -> i32 {
        assert!(buffer_size >= 0, "buffer_size must not be negative");
        if self.data.is_empty() {
            return 0;
        }
        let bytes_to_copy = self.data.len().min(buffer_size as usize);
        let copied: Vec<u8> = self.data.drain(..bytes_to_copy).collect();
        // The destination is a buffer that is filled once, and it is big enough
        // for `buffer_size` bytes, so this is always true.
        let stored = dest_buffer.fill(&copied);
        assert!(stored, "the destination buffer must be large enough");
        i32::try_from(bytes_to_copy).unwrap_or(i32::MAX)
    }

    fn description(&self) -> String {
        "SpanSourceStream".to_string()
    }

    fn may_have_more_bytes(&self) -> bool {
        !self.data.is_empty()
    }
}

/// `ContentDecodingUtil::Decode`. Decodes `upstream_data` with the encodings
/// `types`, in the order of the Content-Encoding header. The decoding is done
/// in the reverse order, as `create_decoding_source_stream` does.
///
/// Returns `None` if the input is too large for an `int` size, if
/// `buffer_size` does not fit in an `i32`, if a decoder cannot be made, or if
/// decoding fails.
///
/// # Panics
///
/// Panics if `buffer_size` is 0, as the C++ `CHECK_GT` does.
pub fn decode(
    upstream_data: &[u8],
    types: &[SourceStreamType],
    data_buffer_factory: &dyn DataBufferFactory,
    decoders: &dyn DecodingSourceStreamFactory,
    buffer_size: u32,
) -> Option<Box<dyn DataBufferList>> {
    assert!(buffer_size > 0, "buffer_size must be positive");
    let read_buffer_size = i32::try_from(buffer_size).ok()?;
    // The C++ returns null when the input does not fit in an `int`.
    i32::try_from(upstream_data.len()).ok()?;

    let source_stream: Box<dyn SourceStream> = Box::new(SpanSourceStream::new(upstream_data));
    // The chain of decoders. A missing decoder gives null.
    let mut decoding_stream = create_decoding_source_stream(source_stream, types, decoders)?;

    let mut buffers = data_buffer_factory.create_data_buffer_list();
    // Read and decode data in chunks until EOF.
    loop {
        let io_buffer = Rc::new(FillOnceIOBuffer::new(buffer_size as usize));
        let dest: Rc<dyn IOBuffer> = io_buffer.clone();
        let result = decoding_stream.read(
            dest,
            read_buffer_size,
            Box::new(|_| unreachable!("the synchronous source stream never calls back")),
        );
        if result < OK {
            // The stream is dropped here, before the output is used, as the C++
            // resets the stream on this path.
            drop(decoding_stream);
            // The decoders are synchronous, so ERR_IO_PENDING is not expected.
            assert!(
                result != ERR_IO_PENDING,
                "a synchronous decoding stream returned ERR_IO_PENDING"
            );
            return None;
        }
        if result == 0 {
            // EOF. The stream is dropped before the output is finished.
            drop(decoding_stream);
            break;
        }
        // Copy the bytes that were read. An output buffer is never empty here.
        let read = usize::try_from(result).ok()?;
        let read_bytes = io_buffer.span().get(..read)?;
        // C++ allocates `buffer_size` bytes and shrinks the buffer to `result`.
        // Allocating `result` bytes gives the same contents.
        let mut buffer = data_buffer_factory.allocate_data_buffer(u32::try_from(read).ok()?);
        buffer.data_mut().copy_from_slice(read_bytes);
        buffers.append(buffer);
    }
    Some(buffers)
}

/// The version of [`decode`] with the default buffer size.
pub fn decode_with_default_buffer_size(
    upstream_data: &[u8],
    types: &[SourceStreamType],
    data_buffer_factory: &dyn DataBufferFactory,
    decoders: &dyn DecodingSourceStreamFactory,
) -> Option<Box<dyn DataBufferList>> {
    decode(
        upstream_data,
        types,
        data_buffer_factory,
        decoders,
        DEFAULT_BUFFER_SIZE,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_url_request_s3::source_stream::default_description;
    use services_network_s6::data_buffer_factory::DataBuffer;

    /// A data buffer of a fixed size, with a copy of its bytes.
    struct TestBuffer {
        bytes: Vec<u8>,
    }

    impl DataBuffer for TestBuffer {
        fn data(&self) -> &[u8] {
            &self.bytes
        }
        fn data_mut(&mut self) -> &mut [u8] {
            &mut self.bytes
        }
        fn shrink(&mut self, size: u32) {
            self.bytes.truncate(size as usize);
        }
        fn class_identifier(&self) -> *const () {
            std::ptr::null()
        }
    }

    #[derive(Default)]
    struct TestBufferList {
        buffers: Vec<Box<dyn DataBuffer>>,
    }

    impl DataBufferList for TestBufferList {
        fn append(&mut self, buffer: Box<dyn DataBuffer>) {
            assert!(!buffer.data().is_empty(), "an empty buffer is rejected");
            self.buffers.push(buffer);
        }
        fn size(&self) -> u32 {
            u32::try_from(self.buffers.len()).unwrap_or(u32::MAX)
        }
        fn get(&self, index: u32) -> &[u8] {
            self.buffers[index as usize].data()
        }
        fn class_identifier(&self) -> *const () {
            std::ptr::null()
        }
    }

    struct TestFactory;

    impl DataBufferFactory for TestFactory {
        fn create_data_buffer(&self, data: &[u8]) -> Box<dyn DataBuffer> {
            Box::new(TestBuffer {
                bytes: data.to_vec(),
            })
        }
        fn allocate_data_buffer(&self, size: u32) -> Box<dyn DataBuffer> {
            Box::new(TestBuffer {
                bytes: vec![0; size as usize],
            })
        }
        fn create_data_buffer_list(&self) -> Box<dyn DataBufferList> {
            Box::new(TestBufferList::default())
        }
    }

    /// Stands in for the decoders, which are in no slice. It gives the input
    /// back unchanged, which is what a decoder does for stored data.
    struct PassThroughDecoders;

    /// A stream that passes the upstream bytes on.
    struct PassThrough {
        upstream: Box<dyn SourceStream>,
        types: SourceStreamType,
    }

    impl SourceStream for PassThrough {
        fn stream_type(&self) -> SourceStreamType {
            self.types
        }
        fn read(
            &mut self,
            dest_buffer: Rc<dyn IOBuffer>,
            buffer_size: i32,
            callback: CompletionOnceCallback,
        ) -> i32 {
            self.upstream.read(dest_buffer, buffer_size, callback)
        }
        fn description(&self) -> String {
            default_description()
        }
        fn may_have_more_bytes(&self) -> bool {
            self.upstream.may_have_more_bytes()
        }
    }

    impl DecodingSourceStreamFactory for PassThroughDecoders {
        fn create_brotli_source_stream(
            &self,
            upstream: Box<dyn SourceStream>,
        ) -> Option<Box<dyn SourceStream>> {
            Some(Box::new(PassThrough {
                upstream,
                types: SourceStreamType::Brotli,
            }))
        }
        fn create_gzip_source_stream(
            &self,
            upstream: Box<dyn SourceStream>,
            stream_type: SourceStreamType,
        ) -> Option<Box<dyn SourceStream>> {
            Some(Box::new(PassThrough {
                upstream,
                types: stream_type,
            }))
        }
        fn create_zstd_source_stream(
            &self,
            upstream: Box<dyn SourceStream>,
        ) -> Option<Box<dyn SourceStream>> {
            Some(Box::new(PassThrough {
                upstream,
                types: SourceStreamType::Zstd,
            }))
        }
    }

    /// A decoder factory that cannot make any stream.
    struct NoDecoders;

    impl DecodingSourceStreamFactory for NoDecoders {
        fn create_brotli_source_stream(
            &self,
            _upstream: Box<dyn SourceStream>,
        ) -> Option<Box<dyn SourceStream>> {
            None
        }
        fn create_gzip_source_stream(
            &self,
            _upstream: Box<dyn SourceStream>,
            _stream_type: SourceStreamType,
        ) -> Option<Box<dyn SourceStream>> {
            None
        }
        fn create_zstd_source_stream(
            &self,
            _upstream: Box<dyn SourceStream>,
        ) -> Option<Box<dyn SourceStream>> {
            None
        }
    }

    fn collect(list: &dyn DataBufferList) -> Vec<u8> {
        let mut out = Vec::new();
        for index in 0..list.size() {
            out.extend_from_slice(list.get(index));
        }
        out
    }

    #[test]
    fn empty_input_gives_an_empty_list() {
        let result = decode_with_default_buffer_size(
            &[],
            &[SourceStreamType::Gzip],
            &TestFactory,
            &PassThroughDecoders,
        );
        let list = result.expect("an empty input decodes");
        assert!(list.is_empty());
    }

    #[test]
    fn missing_decoder_gives_none() {
        let result = decode_with_default_buffer_size(
            b"data",
            &[SourceStreamType::Gzip],
            &TestFactory,
            &NoDecoders,
        );
        assert!(result.is_none());
    }

    #[test]
    fn input_is_split_into_buffers_of_the_buffer_size() {
        // Real gzip data is in no slice, so the pass-through decoder checks the
        // chunking: 2000 bytes with a 1024 byte buffer give two buffers.
        let original: Vec<u8> = (0..2000u32).map(|i| (i % 251) as u8).collect();
        let result = decode(
            &original,
            &[SourceStreamType::Gzip],
            &TestFactory,
            &PassThroughDecoders,
            1024,
        );
        let list = result.expect("decodes");
        assert_eq!(list.size(), 2);
        assert_eq!(collect(list.as_ref()), original);
    }

    #[test]
    fn large_input_uses_more_than_one_buffer() {
        let original = vec![b'x'; 70 * 1024];
        let result = decode_with_default_buffer_size(
            &original,
            &[SourceStreamType::Brotli],
            &TestFactory,
            &PassThroughDecoders,
        );
        let list = result.expect("decodes");
        assert!(list.size() > 1);
        assert_eq!(collect(list.as_ref()), original);
    }

    #[test]
    #[should_panic(expected = "buffer_size must be positive")]
    fn zero_buffer_size_panics() {
        let _ = decode(
            b"x",
            &[SourceStreamType::Gzip],
            &TestFactory,
            &PassThroughDecoders,
            0,
        );
    }
}
