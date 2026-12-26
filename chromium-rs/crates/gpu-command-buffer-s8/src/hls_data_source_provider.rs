// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/filters/hls_data_source_provider.h` and `.cc`: the interface
//! that reads HLS segments from URLs, and the stream that holds the data read.
//!
//! The provider's implementation (`hls_data_source_provider_impl`) is not in
//! this crate. The interface is the trait [`HlsDataSourceProvider`].

use content_public_s4::id_type::IdType32;
use media_base_s6::data_source::{CacheMode, EncodingMode, RangeMode};
use media_formats_s2::types::ByteRange;
use sql_s2::security_metadata::SecurityMetadata;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use crate::hls_demuxer_status::{HlsDemuxerStatus, HlsDemuxerStatusCb};

/// `HlsDataSourceProvider::UrlDataSegment`: a read from one URI at a byte
/// range. Several segments can be queued to join chunks together.
#[derive(Clone, Debug)]
pub struct UrlDataSegment {
    /// `uri`.
    pub uri: GURL,
    /// `range`: the bytes to read, or `None` for the whole resource.
    pub range: Option<ByteRange>,
    /// `cache_mode`.
    pub cache_mode: CacheMode,
    /// `encoding_mode`: identity unless set.
    pub encoding_mode: EncodingMode,
    /// `is_manifest`: false unless set.
    pub is_manifest: bool,
}

impl UrlDataSegment {
    /// A segment with the default encoding (identity) that is not a manifest,
    /// as the C++ default member values give.
    pub fn new(uri: GURL, range: Option<ByteRange>, cache_mode: CacheMode) -> Self {
        Self {
            uri,
            range,
            cache_mode,
            encoding_mode: EncodingMode::Identity,
            is_manifest: false,
        }
    }
}

/// `HlsDataSourceProvider::ReadResult`: a stream, or the reason it failed.
pub type ReadResult = Result<Box<HlsDataSourceStream>, HlsDemuxerStatus>;

/// `HlsDataSourceProvider::ReadCb`.
pub type ReadCb = HlsDemuxerStatusCb<Box<HlsDataSourceStream>>;

/// `HlsDataSourceProvider`: reads segments. Multiple segments can be added to
/// a read queue.
pub trait HlsDataSourceProvider {
    /// `ReadFromUrl`: starts a read of one segment, and replies with a stream
    /// that can be used to continue fetching partial data.
    fn read_from_url(&mut self, segment: UrlDataSegment, callback: ReadCb);

    /// `ReadFromExistingStream`: continues to read from a stream.
    fn read_from_existing_stream(&mut self, stream: Box<HlsDataSourceStream>, callback: ReadCb);

    /// `AbortPendingReads`: aborts all pending reads, then calls `callback`.
    fn abort_pending_reads(&mut self, callback: Box<dyn FnOnce()>);
}

/// `HlsDataSourceStream::StreamId`.
pub type StreamId = IdType32<HlsDataSourceStream>;

/// `HlsDataSourceStream`: the data read from one segment, which can be
/// continued. A stream must not be locked when it is destroyed.
pub struct HlsDataSourceStream {
    stream_id: StreamId,
    // Critical info about the security of the requests.
    security_info: SecurityMetadata,
    // Active buffer data. Reading without clearing appends new data to the
    // end of the buffer. Clearing empties this buffer but keeps the read head.
    buffer: Vec<u8>,
    // The memory usage of all streams used in this playback.
    memory_usage: u64,
    read_position: usize,
    // The write index into `buffer`. It is reset on clear.
    write_index: usize,
    // If set, data can't be read past this position.
    max_read_position: Option<usize>,
    // The data source read response indicated the end of the stream.
    reached_end_of_stream: bool,
    // A second write or clear is not allowed until
    // `unlock_stream_post_write`.
    stream_locked: bool,
    segment: UrlDataSegment,
    // The URL after redirects, unknown until reading has started.
    uri: Option<GURL>,
    requires_init: bool,
    on_destructed_cb: Option<Box<dyn FnOnce()>>,
}

impl HlsDataSourceStream {
    /// `HlsDataSourceStream(stream_id, segment, on_destructed_cb)`.
    pub fn new(
        stream_id: StreamId,
        segment: UrlDataSegment,
        on_destructed_cb: Box<dyn FnOnce()>,
    ) -> Self {
        Self {
            stream_id,
            security_info: SecurityMetadata::default(),
            buffer: Vec::new(),
            memory_usage: 0,
            read_position: 0,
            write_index: 0,
            max_read_position: None,
            reached_end_of_stream: false,
            stream_locked: false,
            segment,
            uri: None,
            requires_init: true,
            on_destructed_cb: Some(on_destructed_cb),
        }
    }

    /// `stream_id()`.
    pub fn stream_id(&self) -> StreamId {
        self.stream_id
    }

    /// `is_manifest()`.
    pub fn is_manifest(&self) -> bool {
        self.segment.is_manifest
    }

    /// `uri()`: the URI after any redirects. `None` until reading has started.
    pub fn uri(&self) -> Option<&GURL> {
        self.uri.as_ref()
    }

    /// `read_position()`: where new data is read from. It only goes up.
    pub fn read_position(&self) -> usize {
        self.read_position
    }

    /// `buffer_size()`.
    pub fn buffer_size(&self) -> usize {
        self.buffer.len()
    }

    /// `max_read_position()`.
    pub fn max_read_position(&self) -> Option<usize> {
        self.max_read_position
    }

    /// `data()`: all the buffered bytes.
    pub fn data(&self) -> &[u8] {
        &self.buffer
    }

    /// `memory_usage()`.
    pub fn memory_usage(&self) -> u64 {
        self.memory_usage
    }

    /// `SecurityInfo()`.
    pub fn security_info(&self) -> &SecurityMetadata {
        &self.security_info
    }

    /// `SetSecurityInfoForTesting(inf)`.
    pub fn set_security_info_for_testing(&mut self, info: SecurityMetadata) {
        self.security_info = info;
    }

    /// `SetPostRedirectUri(uri)`: the URI must come from the post-redirect
    /// URI of the data source.
    pub fn set_post_redirect_uri(&mut self, uri: GURL) {
        self.uri = Some(uri);
    }

    /// `MergeSecurityMetadata(other)`: combines the origins and merges the
    /// security flags.
    pub fn merge_security_metadata(&mut self, other: &SecurityMetadata) {
        self.security_info.merge_from(other);
    }

    /// `PrependInitStream(init_stream)`: puts the data of an init stream in
    /// front of this stream. This is used to fetch the init segment and the
    /// media segment in parallel. The security metadata is always merged,
    /// even when there is no data.
    ///
    /// # Panics
    ///
    /// Panics if this stream is locked, as the C++ CHECK does.
    pub fn prepend_init_stream(&mut self, init_stream: Box<HlsDataSourceStream>) {
        assert!(!self.stream_locked, "PrependInitStream on a locked stream");
        self.merge_security_metadata(&init_stream.security_info);
        let init_size = init_stream.buffer.len();
        if init_size == 0 {
            return;
        }
        self.buffer.splice(0..0, init_stream.buffer.iter().copied());
        self.write_index += init_size;
    }

    /// `TrackOrigin(origin)`: records an origin of the data.
    pub fn track_origin(&mut self, origin: Origin) {
        self.security_info.response_origins.insert(origin);
    }

    /// `set_would_taint_origin()`: a tainted backing data source makes the
    /// origin of the stream tainted.
    pub fn set_would_taint_origin(&mut self) {
        self.security_info.would_taint_origin = true;
    }

    /// `set_requires_range_request()`.
    pub fn set_requires_range_request(&mut self) {
        self.security_info.has_range_request = true;
    }

    /// `set_did_redirect()`. This never unsets.
    pub fn set_did_redirect(&mut self) {
        self.security_info.did_redirect = true;
    }

    /// `set_total_memory_usage(usage)`: the creator updates the usage after
    /// the first or the later reads.
    pub fn set_total_memory_usage(&mut self, usage: u64) {
        self.memory_usage = usage;
    }

    /// `AsString()`: the fetched data. The data is bytes, not necessarily
    /// UTF-8, so this is a byte slice.
    pub fn as_string(&self) -> &[u8] {
        &self.buffer
    }

    /// `RequiresInit()`.
    pub fn requires_init(&self) -> bool {
        self.requires_init
    }

    /// `GetSegmentInfo()`: the segment information used to initialize the data
    /// source. Sets the read position from the range of the segment.
    ///
    /// # Panics
    ///
    /// Panics unless `requires_init()` is true, as the C++ CHECK does.
    pub fn get_segment_info(&mut self) -> (GURL, CacheMode, RangeMode, EncodingMode) {
        assert!(self.requires_init, "GetSegmentInfo without RequiresInit");
        let new_url = self.segment.uri.clone();
        let cache_mode = self.segment.cache_mode;
        let encoding_mode = self.segment.encoding_mode;
        let range_mode = match &self.segment.range {
            Some(range) => {
                self.read_position = usize::try_from(range.get_offset()).unwrap_or(usize::MAX);
                self.max_read_position =
                    Some(usize::try_from(range.get_end()).unwrap_or(usize::MAX));
                RangeMode::RangeRequest
            }
            None => {
                self.read_position = 0;
                self.max_read_position = None;
                RangeMode::FullRequest
            }
        };
        self.requires_init = false;
        (new_url, cache_mode, range_mode, encoding_mode)
    }

    /// `CanReadMore()`: false when all possible data has been read.
    pub fn can_read_more(&self) -> bool {
        if self.requires_init {
            return true;
        }
        if self.reached_end_of_stream {
            return false;
        }
        match self.max_read_position {
            None => true,
            Some(max) => max > self.read_position,
        }
    }

    /// `Clear()`: empties the buffer. Reads that follow refill it.
    ///
    /// # Panics
    ///
    /// Panics if the stream is locked, as the C++ CHECK does.
    pub fn clear(&mut self) {
        assert!(!self.stream_locked, "Clear on a locked stream");
        self.buffer.clear();
        self.write_index = 0;
    }

    /// `UnlockStreamPostWrite(read_size, end_of_stream)`: finishes a write.
    ///
    /// # Panics
    ///
    /// Panics if the stream is not locked, as the C++ CHECK does.
    pub fn unlock_stream_post_write(&mut self, read_size: usize, end_of_stream: bool) {
        assert!(self.stream_locked, "UnlockStreamPostWrite without a lock");
        self.write_index = self.write_index.wrapping_add(read_size);
        self.read_position = self.read_position.wrapping_add(read_size);
        // When `max_read_position` is set and `read_size` reaches it, the end
        // of stream flag is wrong, so it is set here.
        let end_of_stream = end_of_stream
            || self
                .max_read_position
                .is_some_and(|max| max == self.read_position);
        if end_of_stream {
            self.reached_end_of_stream = true;
            self.requires_init = false;
            // `resize`, as the C++ does: a `read_size` larger than the locked
            // span grows the buffer with zeros, instead of cutting it short.
            self.buffer.resize(self.write_index, 0);
        }
        self.stream_locked = false;
    }

    /// `LockStreamForWriting(ensure_minimum_space)`: locks the stream and
    /// returns the bytes to write into. There are at least
    /// `ensure_minimum_space` of them.
    ///
    /// # Panics
    ///
    /// Panics if the stream is locked, or the write would not fit in `usize`,
    /// as the C++ CHECKs do.
    pub fn lock_stream_for_writing(&mut self, ensure_minimum_space: usize) -> &mut [u8] {
        assert!(
            !self.stream_locked,
            "LockStreamForWriting on a locked stream"
        );
        self.stream_locked = true;
        assert!(self.buffer.len() >= self.write_index);
        let remaining_bytes = self.buffer.len() - self.write_index;
        let end = self
            .write_index
            .checked_add(ensure_minimum_space)
            .unwrap_or_else(|| panic!("the write does not fit in usize"));
        if ensure_minimum_space > remaining_bytes {
            self.buffer.resize(end, 0);
        }
        let start = self.write_index;
        match self.buffer.get_mut(start..end) {
            Some(span) => span,
            None => panic!("the write is out of the buffer"),
        }
    }
}

impl Drop for HlsDataSourceStream {
    /// The C++ destructor CHECKs that the stream is not locked, then runs the
    /// destruction callback.
    ///
    /// # Panics
    ///
    /// Panics if the stream is locked, as the C++ CHECK does.
    fn drop(&mut self) {
        assert!(!self.stream_locked, "a locked stream was destroyed");
        if let Some(on_destructed_cb) = self.on_destructed_cb.take() {
            on_destructed_cb();
        }
    }
}
