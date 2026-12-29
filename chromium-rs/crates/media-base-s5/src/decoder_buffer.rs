// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/decoder_buffer.h` and `decoder_buffer.cc`.
//!
//! A `DecoderBuffer` is one buffer of encoded media data, with its timestamps,
//! its side data and its decryption parameters. The C++ object is reference
//! counted, and the factories return `scoped_refptr`. Here the factories return
//! the buffer by value, and a caller that shares it wraps it in `Arc` (or `Rc`).
//!
//! An end of stream buffer carries no data. Most methods are not allowed on it
//! (a `DCHECK` in C++, a `debug_assert!` here), and only `end_of_stream` and
//! `next_config` are.

use crate::decoder_buffer_side_data::{ConfigVariant, DecoderBufferSideData, DiscardPadding};
use crate::decrypt_config::DecryptConfig;
use crate::video_decoder_config::GfxToString;
use chromium_base::time::TimeDelta;
use media_base_s1::timestamp_constants::{INFINITE_DURATION, NO_TIMESTAMP};
use media_base_s2::encryption_scheme::EncryptionScheme;
use media_base_s3::subsample_entry::verify_subsamples_match_size;
use std::fmt::Write as _;

/// The C++ `DecoderBuffer::ExternalMemory`: an owner of buffer data, which
/// exposes it through `span`.
pub trait ExternalMemory {
    /// The data of the buffer.
    fn span(&self) -> &[u8];
}

/// The C++ `DecoderBuffer::UnownedExternalMemory`.
///
/// The C++ class refers to the caller's memory. A Rust value cannot hold a
/// borrowed span for as long as the buffer lives, so this copies the data. The
/// copy has the same contents as [`DecoderBuffer::copy_from`] gives.
pub struct UnownedExternalMemory {
    span: Box<[u8]>,
}

impl UnownedExternalMemory {
    /// The C++ constructor. The data is copied.
    pub fn new(span: &[u8]) -> Self {
        Self { span: span.into() }
    }
}

impl ExternalMemory for UnownedExternalMemory {
    fn span(&self) -> &[u8] {
        &self.span
    }
}

/// The C++ `DecoderBuffer::ExternalSharedMemoryAdapter`: external memory that
/// keeps a mapping of a shared memory region, and exposes its bytes.
pub struct ExternalSharedMemoryAdapter<M> {
    mapping: M,
}

impl<M: AsRef<[u8]>> ExternalSharedMemoryAdapter<M> {
    /// The C++ constructor, which keeps the mapping.
    pub fn new(mapping: M) -> Self {
        Self { mapping }
    }
}

impl<M: AsRef<[u8]>> ExternalMemory for ExternalSharedMemoryAdapter<M> {
    fn span(&self) -> &[u8] {
        self.mapping.as_ref()
    }
}

/// A mapping of a shared memory region, which the C++ `FromSharedMemoryRegion`
/// maps. Mapping memory needs OS calls, and so the caller provides it.
///
/// `map_at` maps `size` bytes at `offset`. It returns `None` if the mapping is
/// not valid. The mapping is kept by the buffer, and it is the data.
pub trait MapSharedMemoryRegion {
    /// Maps `size` bytes of the region at `offset`, or returns `None` if the
    /// mapping is not valid.
    fn map_at(self, offset: u64, size: usize) -> Option<Box<dyn ExternalMemory>>;
}

/// The type of a buffer that is created with the end of stream flag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecoderBufferType {
    Normal,
    EndOfStream,
}

/// The C++ `DecoderBuffer`.
pub struct DecoderBuffer {
    // Encoded data, if it is stored on the heap. Empty if `external_memory` is
    // set.
    data: Vec<u8>,
    // Presentation time of the frame.
    timestamp: TimeDelta,
    // Presentation duration of the frame.
    duration: TimeDelta,
    // Structured side data.
    side_data: Option<Box<DecoderBufferSideData>>,
    // The data, if it is not on the heap.
    external_memory: Option<Box<dyn ExternalMemory>>,
    // Encryption parameters for the encoded data.
    decrypt_config: Option<Box<DecryptConfig>>,
    // Whether the frame was marked as a keyframe in the container.
    is_key_frame: bool,
    // Whether the buffer represents the end of stream.
    is_end_of_stream: bool,
}

impl DecoderBuffer {
    /// Allocates a buffer of `size` zero bytes. `is_key_frame` is false. If
    /// `size` is 0, no data is allocated.
    ///
    /// The C++ constructor is marked for removal. Use [`DecoderBuffer::from_array`].
    pub fn new(size: usize) -> Self {
        Self::from_heap_array(vec![0; size])
    }

    /// The C++ constructor that takes a heap array, which keeps it.
    fn from_heap_array(data: Vec<u8>) -> Self {
        Self {
            data,
            timestamp: TimeDelta::default(),
            duration: TimeDelta::default(),
            side_data: None,
            external_memory: None,
            decrypt_config: None,
            is_key_frame: false,
            is_end_of_stream: false,
        }
    }

    /// The C++ constructor that takes a span, which copies it.
    fn from_span(data: &[u8]) -> Self {
        Self::from_heap_array(data.to_vec())
    }

    /// The C++ constructor that takes external memory, which it keeps.
    fn from_external(external_memory: Box<dyn ExternalMemory>) -> Self {
        Self {
            external_memory: Some(external_memory),
            ..Self::from_heap_array(Vec::new())
        }
    }

    /// The C++ constructor for an end of stream buffer, with the optional
    /// config of the next stream.
    fn from_type(
        decoder_buffer_type: DecoderBufferType,
        next_config: Option<ConfigVariant>,
    ) -> Self {
        let is_end_of_stream = decoder_buffer_type == DecoderBufferType::EndOfStream;
        let mut buffer = Self::from_heap_array(Vec::new());
        buffer.is_end_of_stream = is_end_of_stream;
        if let Some(next_config) = next_config {
            debug_assert!(buffer.end_of_stream());
            buffer.side_data = Some(Box::new(DecoderBufferSideData {
                next_config: Some(next_config),
                ..DecoderBufferSideData::default()
            }));
        }
        buffer
    }

    /// `DecoderBuffer::CopyFrom`: a buffer whose data is a copy of `data`.
    pub fn copy_from(data: &[u8]) -> Self {
        Self::from_span(data)
    }

    /// `DecoderBuffer::FromArray`: a buffer that keeps `data`.
    pub fn from_array(data: Vec<u8>) -> Self {
        Self::from_heap_array(data)
    }

    /// `DecoderBuffer::FromSharedMemoryRegion`: a buffer whose data is `size`
    /// bytes of `region` at `offset`, mapped read-only. Returns `None` if
    /// `size` is 0, or if the mapping fails.
    pub fn from_shared_memory_region<R: MapSharedMemoryRegion>(
        region: R,
        offset: u64,
        size: usize,
    ) -> Option<Self> {
        if size == 0 {
            return None;
        }
        let mapping = region.map_at(offset, size)?;
        Self::from_external_memory(mapping)
    }

    /// `DecoderBuffer::FromExternalMemory`: a buffer that uses `external_memory`
    /// as its data. Returns `None` if that memory is empty.
    pub fn from_external_memory(external_memory: Box<dyn ExternalMemory>) -> Option<Self> {
        if external_memory.span().is_empty() {
            return None;
        }
        Some(Self::from_external(external_memory))
    }

    /// `DecoderBuffer::CreateEOSBuffer`: a buffer that marks the end of the
    /// stream. If it is the end of a stream before a config change, the next
    /// config may be given, so that the decoder can make better decisions.
    ///
    /// # Panics
    ///
    /// Panics if the next config is not valid (a C++ `CHECK`).
    pub fn create_eos_buffer(next_config: Option<ConfigVariant>) -> Self {
        if let Some(config) = &next_config {
            let valid = match config {
                ConfigVariant::Audio(audio) => audio.is_valid_config(),
                ConfigVariant::Video(video) => video.is_valid_config(),
            };
            assert!(valid, "the next config must be valid");
        }
        Self::from_type(DecoderBufferType::EndOfStream, next_config)
    }

    /// `DecoderBuffer::DoSubsamplesMatch`: true if the subsamples of `buffer`
    /// add up to its size. An end of stream buffer, an unencrypted buffer, and
    /// a buffer without subsamples all pass.
    pub fn do_subsamples_match(buffer: &DecoderBuffer) -> bool {
        // If the buffer is at end of stream, there are no subsamples to verify.
        if buffer.end_of_stream() {
            return true;
        }

        // If the stream is unencrypted, there is no subsample size to verify.
        if !buffer.is_encrypted() {
            return true;
        }

        let subsamples = match buffer.decrypt_config() {
            Some(config) => config.subsamples(),
            None => return true,
        };
        if subsamples.is_empty() {
            return true;
        }
        verify_subsamples_match_size(subsamples, buffer.size())
    }

    /// `DecoderBuffer::timestamp`. Not allowed on an end of stream buffer.
    pub fn timestamp(&self) -> TimeDelta {
        debug_assert!(!self.end_of_stream());
        self.timestamp
    }

    /// `DecoderBuffer::set_timestamp`.
    ///
    /// # Panics
    ///
    /// Panics on an end of stream buffer (a C++ `CHECK`).
    pub fn set_timestamp(&mut self, timestamp: TimeDelta) {
        assert!(
            !self.end_of_stream(),
            "not allowed on an end of stream buffer"
        );
        self.timestamp = timestamp;
    }

    /// `DecoderBuffer::duration`. Not allowed on an end of stream buffer.
    pub fn duration(&self) -> TimeDelta {
        debug_assert!(!self.end_of_stream());
        self.duration
    }

    /// `DecoderBuffer::set_duration`.
    ///
    /// `duration` must be `NO_TIMESTAMP`, or a finite, non-negative value. The
    /// C++ check of this value is `NotFatalUntil` M164: it reports an invalid
    /// value, and does not stop. Here the invalid value is stored as it is, and
    /// a debug build asserts. Callers that receive durations from untrusted
    /// sources must validate them first.
    ///
    /// # Panics
    ///
    /// In a debug build, panics on an end of stream buffer (a C++ `DCHECK`).
    /// A release build stores the duration, as C++ does.
    pub fn set_duration(&mut self, duration: TimeDelta) {
        debug_assert!(
            !self.end_of_stream(),
            "not allowed on an end of stream buffer"
        );
        debug_assert!(
            duration == NO_TIMESTAMP
                || (duration >= TimeDelta::default() && duration != INFINITE_DURATION),
            "invalid duration {}",
            duration.in_secs_f64()
        );
        self.duration = duration;
    }

    /// `DecoderBuffer::size`: the number of bytes in the buffer. Not allowed on an
    /// end of stream buffer.
    pub fn size(&self) -> usize {
        debug_assert!(!self.end_of_stream());
        match &self.external_memory {
            Some(external) => external.span().len(),
            None => self.data.len(),
        }
    }

    /// `DecoderBuffer::writable_data`: the bytes of the buffer, for writing. Not
    /// allowed on an end of stream buffer, or on external memory.
    pub fn writable_data(&mut self) -> &mut [u8] {
        debug_assert!(!self.end_of_stream());
        debug_assert!(self.external_memory.is_none());
        &mut self.data
    }

    /// `DecoderBuffer::writable_span`: the same as [`DecoderBuffer::writable_data`].
    pub fn writable_span(&mut self) -> &mut [u8] {
        self.writable_data()
    }

    /// `DecoderBuffer::empty`: true if the buffer has no bytes.
    pub fn empty(&self) -> bool {
        self.span().is_empty()
    }

    /// The bytes of the buffer. This is the C++ implicit `span` conversion, and
    /// the view that `begin`, `end`, `first` and `subspan` use.
    fn span(&self) -> &[u8] {
        match &self.external_memory {
            Some(external) => external.span(),
            None => &self.data,
        }
    }

    /// `DecoderBuffer::begin`: an iterator over the bytes.
    pub fn begin(&self) -> std::slice::Iter<'_, u8> {
        self.span().iter()
    }

    /// `DecoderBuffer::end`: the end of the bytes.
    pub fn end(&self) -> std::slice::Iter<'_, u8> {
        // The iterator for the end is an empty iterator at the end of the bytes.
        let span = self.span();
        span[span.len()..].iter()
    }

    /// `DecoderBuffer::first`: the first `count` bytes.
    ///
    /// # Panics
    ///
    /// Panics if `count` is more than the size (a C++ `CHECK`).
    pub fn first(&self, count: usize) -> &[u8] {
        let span = self.span();
        assert!(count <= span.len(), "count is more than the size");
        &span[..count]
    }

    /// `DecoderBuffer::subspan`: `count` bytes from `offset`.
    ///
    /// # Panics
    ///
    /// Panics if the range is outside the buffer (a C++ `CHECK`).
    pub fn subspan(&self, offset: usize, count: usize) -> &[u8] {
        let span = self.span();
        assert!(
            offset <= span.len() && count <= span.len() - offset,
            "subspan is outside the buffer"
        );
        &span[offset..offset + count]
    }

    /// `DecoderBuffer::discard_padding`: the discard padding of the side data, if
    /// there is side data. Not allowed on an end of stream buffer.
    pub fn discard_padding(&self) -> Option<DiscardPadding> {
        debug_assert!(!self.end_of_stream());
        self.side_data
            .as_ref()
            .map(|side_data| side_data.discard_padding)
    }

    /// `DecoderBuffer::set_discard_padding`.
    ///
    /// # Panics
    ///
    /// Panics on an end of stream buffer (a C++ `CHECK`).
    pub fn set_discard_padding(&mut self, discard_padding: DiscardPadding) {
        assert!(
            !self.end_of_stream(),
            "not allowed on an end of stream buffer"
        );
        if self.side_data.is_none() && discard_padding == DiscardPadding::default() {
            return;
        }
        self.writable_side_data().discard_padding = discard_padding;
    }

    /// `DecoderBuffer::decrypt_config`: the decryption parameters, or `None` if
    /// the buffer is not encrypted. Not allowed on an end of stream buffer.
    pub fn decrypt_config(&self) -> Option<&DecryptConfig> {
        debug_assert!(!self.end_of_stream());
        self.decrypt_config.as_deref()
    }

    /// `DecoderBuffer::set_decrypt_config`. Not allowed on an end of stream
    /// buffer.
    pub fn set_decrypt_config(&mut self, decrypt_config: Option<Box<DecryptConfig>>) {
        debug_assert!(!self.end_of_stream());
        self.decrypt_config = decrypt_config;
    }

    /// `DecoderBuffer::end_of_stream`.
    pub fn end_of_stream(&self) -> bool {
        self.is_end_of_stream
    }

    /// `DecoderBuffer::is_key_frame`. Not allowed on an end of stream buffer.
    pub fn is_key_frame(&self) -> bool {
        debug_assert!(!self.end_of_stream());
        self.is_key_frame
    }

    /// `DecoderBuffer::is_encrypted`: true if there is a decryption config with an
    /// encryption scheme other than unencrypted. Not allowed on an end of stream
    /// buffer.
    pub fn is_encrypted(&self) -> bool {
        debug_assert!(!self.end_of_stream());
        self.decrypt_config()
            .is_some_and(|config| config.encryption_scheme() != EncryptionScheme::Unencrypted)
    }

    /// `DecoderBuffer::set_is_key_frame`. Not allowed on an end of stream buffer.
    pub fn set_is_key_frame(&mut self, is_key_frame: bool) {
        debug_assert!(!self.end_of_stream());
        self.is_key_frame = is_key_frame;
    }

    /// `DecoderBuffer::side_data`. Not allowed on an end of stream buffer.
    pub fn side_data(&self) -> Option<&DecoderBufferSideData> {
        debug_assert!(!self.end_of_stream());
        self.side_data.as_deref()
    }

    /// `DecoderBuffer::WritableSideData`: the side data, created if there is none.
    ///
    /// # Panics
    ///
    /// Panics on an end of stream buffer (a C++ `CHECK`).
    pub fn writable_side_data(&mut self) -> &mut DecoderBufferSideData {
        assert!(
            !self.end_of_stream(),
            "not allowed on an end of stream buffer"
        );
        self.side_data
            .get_or_insert_with(|| Box::new(DecoderBufferSideData::default()))
    }

    /// `DecoderBuffer::set_side_data`.
    ///
    /// # Panics
    ///
    /// Panics on an end of stream buffer (a C++ `CHECK`).
    pub fn set_side_data(&mut self, side_data: Option<Box<DecoderBufferSideData>>) {
        assert!(
            !self.end_of_stream(),
            "not allowed on an end of stream buffer"
        );
        self.side_data = side_data;
    }

    /// `DecoderBuffer::MatchesMetadataForTesting`: true if all the metadata of
    /// `buffer` matches this buffer. The data is not compared.
    pub fn matches_metadata_for_testing(&self, buffer: &DecoderBuffer) -> bool {
        if self.end_of_stream() != buffer.end_of_stream() {
            return false;
        }

        // The side data is compared directly, so that the end of stream buffers
        // are not checked here. If this buffer has side data and the other has
        // none, they do not match. The C++ dereferences the missing side data,
        // which is undefined behaviour.
        if let Some(side_data) = &self.side_data {
            match &buffer.side_data {
                Some(other_side_data) if side_data.matches(other_side_data) => {}
                _ => return false,
            }
        }

        // None of the following may be called on an end of stream buffer.
        if self.end_of_stream() {
            return true;
        }

        if self.timestamp() != buffer.timestamp()
            || self.duration() != buffer.duration()
            || self.is_key_frame() != buffer.is_key_frame()
        {
            return false;
        }

        match (self.decrypt_config(), buffer.decrypt_config()) {
            (None, None) => true,
            (Some(config), Some(other_config)) => config.matches(other_config),
            _ => false,
        }
    }

    /// `DecoderBuffer::CopyMetadataClearBufferFrom`: copies the metadata of
    /// `source` to this decrypted buffer. The decrypt config is not copied, as the
    /// decrypted buffer is clear, so this buffer must not have one.
    ///
    /// # Panics
    ///
    /// Panics if either buffer is an end of stream buffer, or if this buffer has a
    /// decrypt config (C++ `CHECK`s).
    pub fn copy_metadata_clear_buffer_from(&mut self, source: &DecoderBuffer) {
        // End of stream buffers are immutable, so they are not copied.
        assert!(
            !self.end_of_stream(),
            "not allowed on an end of stream buffer"
        );
        assert!(
            !source.end_of_stream(),
            "source must not be an end of stream buffer"
        );

        // The destination buffer must not have a DecryptConfig, because the
        // decrypted buffer is clear.
        assert!(
            self.decrypt_config().is_none(),
            "the destination must be clear"
        );

        self.side_data = source.side_data.clone();
        self.set_timestamp(source.timestamp());
        self.set_duration(source.duration());
        self.set_is_key_frame(source.is_key_frame());
    }

    /// `DecoderBuffer::MatchesForTesting`: true if all the metadata and the data
    /// of `buffer` match this buffer.
    ///
    /// # Panics
    ///
    /// Panics if this buffer is not an end of stream buffer and `buffer` is one
    /// (a C++ `CHECK`).
    pub fn matches_for_testing(&self, buffer: &DecoderBuffer) -> bool {
        if !self.matches_metadata_for_testing(buffer) {
            return false;
        }

        // It is illegal to call any member function if end of stream is true.
        if self.end_of_stream() {
            return true;
        }

        assert!(
            !buffer.end_of_stream(),
            "buffer must not be an end of stream buffer"
        );
        self.span() == buffer.span()
    }

    /// `DecoderBuffer::AsHumanReadableString`: a description of the buffer.
    ///
    /// The configs of an end of stream buffer are written with the human readable
    /// strings of the configs, which need the `gfx` calls in `gfx`.
    pub fn as_human_readable_string<S: GfxToString>(&self, gfx: &S, verbose: bool) -> String {
        if self.end_of_stream() {
            let Some(next_config) = self.next_config() else {
                return "EOS".to_owned();
            };
            let config = match &next_config {
                ConfigVariant::Audio(audio) => audio.as_human_readable_string(),
                ConfigVariant::Video(video) => video.as_human_readable_string(gfx),
            };
            return format!("EOS config=({config})");
        }

        let mut s = String::new();
        // Writing to a String does not fail.
        let _ = write!(
            s,
            "{{timestamp={} duration={} size={} is_key_frame={} encrypted={}",
            self.timestamp.in_micros(),
            self.duration.in_micros(),
            self.size(),
            u8::from(self.is_key_frame),
            u8::from(self.decrypt_config.is_some())
        );

        if verbose {
            let _ = write!(s, " side_data={}", u8::from(self.side_data().is_some()));
            if let Some(side_data) = self.side_data() {
                let (first, second) = side_data.discard_padding;
                let _ = write!(
                    s,
                    " discard_padding (us)=({}, {})",
                    first.in_micros(),
                    second.in_micros()
                );
            }
            if let Some(decrypt_config) = &self.decrypt_config {
                let _ = write!(s, " decrypt_config={decrypt_config}");
            }
        }

        s.push('}');
        s
    }

    /// `DecoderBuffer::GetMemoryUsage`: the memory of the bookkeeping and the
    /// buffered data. The result is not the same number as C++ gives. The
    /// `size_of` of the Rust types is not the `sizeof` of the C++ types, and
    /// the lengths of the vectors are counted where C++ counts their
    /// capacities.
    pub fn get_memory_usage(&self) -> usize {
        let mut memory_usage = std::mem::size_of::<DecoderBuffer>();

        if self.end_of_stream() {
            return memory_usage;
        }

        memory_usage += self.size();

        // Side data may be added after construction, so only the fields that do
        // not change are counted here.
        if let Some(side_data) = self.side_data() {
            memory_usage += std::mem::size_of::<u32>() * side_data.spatial_layers.len();
            memory_usage += side_data.alpha_data.len();
        }
        if let Some(decrypt_config) = &self.decrypt_config {
            memory_usage += std::mem::size_of::<DecryptConfig>();
            memory_usage += decrypt_config.key_id().len();
            memory_usage += decrypt_config.iv().len();
            memory_usage += std::mem::size_of_val(decrypt_config.subsamples());
        }

        memory_usage
    }

    /// `DecoderBuffer::next_config`: the config of the next stream, from the
    /// side data. Only allowed on an end of stream buffer.
    pub fn next_config(&self) -> Option<ConfigVariant> {
        debug_assert!(self.end_of_stream());
        self.side_data
            .as_ref()
            .and_then(|side_data| side_data.next_config.clone())
    }
}

#[cfg(test)]
#[path = "decoder_buffer_tests.rs"]
mod tests;
