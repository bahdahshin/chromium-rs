// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/bitstream_buffer.h`: a bitstream in a shared memory
//! region, which the video decoders of the old interface read.
//!
//! The region is read through `DecoderBuffer::from_shared_memory_region`. This
//! crate has no memory mapping, so the bytes are read from the region's file
//! descriptor into memory at the time of the conversion. The data is the same;
//! the buffer does not follow later writes to the region.

use std::fs::File;
use std::os::unix::fs::FileExt;
use std::sync::Arc;

use chromium_base::shared_memory::UnsafeSharedMemoryRegion;
use chromium_base::time::TimeDelta;
use media_base_s1::timestamp_constants::NO_TIMESTAMP;
use media_base_s3::subsample_entry::SubsampleEntry;
use media_base_s5::decoder_buffer::{DecoderBuffer, ExternalMemory, MapSharedMemoryRegion};
use media_base_s5::decrypt_config::DecryptConfig;

/// `media::BitstreamBuffer`. It cannot be copied, only moved.
#[derive(Debug)]
pub struct BitstreamBuffer {
    id: i32,
    region: UnsafeSharedMemoryRegion,
    size: usize,
    offset: u64,
    /// The timestamp is only valid if it is not [`NO_TIMESTAMP`].
    presentation_timestamp: TimeDelta,
    // The decryption settings, from `set_decryption_settings`.
    key_id: Vec<u8>,
    iv: Vec<u8>,
    subsamples: Vec<SubsampleEntry>,
}

impl Default for BitstreamBuffer {
    /// `BitstreamBuffer()`: id -1, no region and no size.
    fn default() -> Self {
        Self::new(-1, UnsafeSharedMemoryRegion::default(), 0, 0, NO_TIMESTAMP)
    }
}

impl BitstreamBuffer {
    /// Constructs a buffer. The content of the bitstream is at `offset` bytes
    /// from the start of the shared memory, and is `size` bytes long.
    /// `presentation_timestamp` is when the decoded frame is shown, or
    /// [`NO_TIMESTAMP`].
    pub fn new(
        id: i32,
        region: UnsafeSharedMemoryRegion,
        size: usize,
        offset: u64,
        presentation_timestamp: TimeDelta,
    ) -> Self {
        Self {
            id,
            region,
            size,
            offset,
            presentation_timestamp,
            key_id: Vec::new(),
            iv: Vec::new(),
            subsamples: Vec::new(),
        }
    }

    /// `BitstreamBuffer::ToDecoderBuffer()`: the whole bitstream, as in
    /// [`Self::to_decoder_buffer_at`] with offset 0 and the size of the
    /// bitstream.
    pub fn to_decoder_buffer(&mut self) -> Option<Arc<DecoderBuffer>> {
        let size = self.size;
        self.to_decoder_buffer_at(0, size)
    }

    /// `BitstreamBuffer::ToDecoderBuffer(offset, size)`: `size` bytes that
    /// start `offset` bytes after the bitstream. The range may go beyond the
    /// size of the bitstream, but not beyond the shared memory region. Returns
    /// `None` if the range is not valid. The region is consumed once the
    /// conversion has started, even if `None` is returned.
    pub fn to_decoder_buffer_at(&mut self, offset: i64, size: usize) -> Option<Arc<DecoderBuffer>> {
        // Checked arithmetic, as the C++ code does with `CheckedNumeric`.
        let own_offset = i64::try_from(self.offset).ok()?;
        let final_offset = own_offset.checked_add(offset)?;
        let total = final_offset.checked_add(i64::try_from(size).ok()?)?;
        let total = usize::try_from(total).ok()?;
        if total > self.region.size() {
            return None;
        }
        let final_offset = u64::try_from(final_offset).ok()?;
        let region = MappedRegion(self.region.take());
        let mut buffer = DecoderBuffer::from_shared_memory_region(region, final_offset, size)?;
        buffer.set_timestamp(self.presentation_timestamp);
        if !self.key_id.is_empty() {
            let config =
                DecryptConfig::create_cenc_config(&self.key_id, &self.iv, &self.subsamples);
            buffer.set_decrypt_config(Some(Box::new(config)));
        }
        // `Arc` is the handle that the decoder interface takes, so it is kept
        // even though the buffer is not `Send`.
        #[allow(clippy::arc_with_non_send_sync)]
        Some(Arc::new(buffer))
    }

    /// `BitstreamBuffer::SetDecryptionSettings`: the key ID, the IV and the
    /// subsamples, used for the decryption config of the buffers.
    pub fn set_decryption_settings(
        &mut self,
        key_id: &[u8],
        iv: &[u8],
        subsamples: &[SubsampleEntry],
    ) {
        self.key_id = key_id.to_vec();
        self.iv = iv.to_vec();
        self.subsamples = subsamples.to_vec();
    }

    /// `BitstreamBuffer::TakeRegion`: takes the region, which leaves this
    /// buffer without one.
    pub fn take_region(&mut self) -> UnsafeSharedMemoryRegion {
        self.region.take()
    }

    /// `BitstreamBuffer::DuplicateRegion`: a second handle to the region.
    pub fn duplicate_region(&self) -> UnsafeSharedMemoryRegion {
        self.region.duplicate()
    }

    /// The region.
    pub fn region(&self) -> &UnsafeSharedMemoryRegion {
        &self.region
    }

    /// The id.
    pub fn id(&self) -> i32 {
        self.id
    }

    /// The number of bytes of the bitstream, not of the whole region.
    pub fn size(&self) -> usize {
        self.size
    }

    /// The offset of the bitstream in the shared memory.
    pub fn offset(&self) -> u64 {
        self.offset
    }

    /// The presentation timestamp, or [`NO_TIMESTAMP`] if it is not set.
    pub fn presentation_timestamp(&self) -> TimeDelta {
        self.presentation_timestamp
    }

    /// The key ID from [`Self::set_decryption_settings`].
    pub fn key_id(&self) -> &[u8] {
        &self.key_id
    }

    /// The IV from [`Self::set_decryption_settings`].
    pub fn iv(&self) -> &[u8] {
        &self.iv
    }

    /// The subsamples from [`Self::set_decryption_settings`].
    pub fn subsamples(&self) -> &[SubsampleEntry] {
        &self.subsamples
    }
}

/// The bytes of a region that were read into memory.
struct ReadBytes(Vec<u8>);

impl ExternalMemory for ReadBytes {
    fn span(&self) -> &[u8] {
        &self.0
    }
}

/// A shared memory region, which a decoder buffer reads from.
struct MappedRegion(UnsafeSharedMemoryRegion);

impl MapSharedMemoryRegion for MappedRegion {
    /// Reads `size` bytes at `offset`. Returns `None` if the region is not
    /// valid, or if the read fails or ends early.
    fn map_at(self, offset: u64, size: usize) -> Option<Box<dyn ExternalMemory>> {
        let (fd, _region_size, _guid) = self.0.into_parts()?;
        let file = File::from(fd);
        let mut bytes = vec![0u8; size];
        let mut filled = 0usize;
        while filled < size {
            let position = offset.checked_add(u64::try_from(filled).ok()?)?;
            let window = bytes.get_mut(filled..)?;
            let count = file.read_at(window, position).ok()?;
            if count == 0 {
                return None;
            }
            filled += count;
        }
        Some(Box::new(ReadBytes(bytes)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_buffer_has_no_region() {
        let buffer = BitstreamBuffer::default();
        assert_eq!(buffer.id(), -1);
        assert_eq!(buffer.size(), 0);
        assert_eq!(buffer.offset(), 0);
        assert_eq!(buffer.presentation_timestamp(), NO_TIMESTAMP);
        assert!(!buffer.region().is_valid());
        assert!(buffer.key_id().is_empty());
    }

    #[test]
    fn invalid_region_gives_no_decoder_buffer() {
        let mut buffer =
            BitstreamBuffer::new(3, UnsafeSharedMemoryRegion::default(), 16, 0, NO_TIMESTAMP);
        assert!(buffer.to_decoder_buffer().is_none());
    }

    #[test]
    fn decryption_settings_are_kept() {
        let mut buffer = BitstreamBuffer::default();
        let subsamples = [SubsampleEntry::new(2, 8)];
        buffer.set_decryption_settings(b"key", b"iv", &subsamples);
        assert_eq!(buffer.key_id(), b"key");
        assert_eq!(buffer.iv(), b"iv");
        assert_eq!(buffer.subsamples(), &subsamples);
    }
}
