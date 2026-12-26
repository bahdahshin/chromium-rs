// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.
//! Port of `components/crash/core/common/shared_memory_user_stream_writer.{h,cc}`.
//!
//! The layout comes from [`components_crash_s1::shared_memory_user_stream`].
//! The C++ maps a shared memory region and writes through pointers. That needs
//! `unsafe` code, which this crate forbids, so the mapping is the
//! [`UserStreamRegion`] trait. The caller supplies a region that is shared with
//! the crash handler, and whose header words can be read and written atomically.

use std::sync::atomic::{AtomicU32, Ordering};

use components_crash_s1::shared_memory_user_stream::{
    SharedMemoryUserStreamHeader, SharedMemoryUserStreamSlotHeader, NO_ACTIVE_SLOT_HEADER_OFFSET,
    USER_STREAM_MAGIC, USER_STREAM_VERSION,
};

/// The largest slot capacity, in bytes: 4 MiB.
pub const MAX_USER_STREAM_SLOT_CAPACITY_BYTES: u32 = 4 * 1024 * 1024;

/// The size of the header, which the `repr(C)` layout gives as 16 bytes.
const HEADER_SIZE: usize = std::mem::size_of::<SharedMemoryUserStreamHeader>();
/// The size of a slot header, which is 8 bytes.
const SLOT_HEADER_SIZE: usize = std::mem::size_of::<SharedMemoryUserStreamSlotHeader>();
/// The byte offset of `active_slot_header_offset` in the header.
const ACTIVE_SLOT_OFFSET_FIELD: usize = 12;

/// A shared memory region that the writer maps. The caller supplies it, since the
/// mapping needs `unsafe` code.
pub trait UserStreamRegion: Sized {
    /// The read-only handle that the crash handler processes receive.
    type Duplicate;

    /// Creates a zeroed region of `size` bytes. Returns `None` if it cannot be
    /// created, which the writer treats as a failed CHECK.
    fn create(size: usize) -> Option<Self>;

    /// The writable bytes of the region.
    fn bytes_mut(&mut self) -> &mut [u8];

    /// The 4-byte aligned word at the byte `offset`, accessed atomically so that
    /// the crash handler can read it while the writer updates it.
    fn atomic_u32(&self, offset: usize) -> &AtomicU32;

    /// Duplicates the read-only region, to pass to the handler processes.
    fn duplicate_region(&self) -> Self::Duplicate;
}

/// Returns the size of a slot (its header and payload), rounded up to the
/// alignment of the slot header. `None` on overflow.
fn slot_size(slot_capacity_bytes: u32) -> Option<usize> {
    let unaligned = SLOT_HEADER_SIZE.checked_add(usize::try_from(slot_capacity_bytes).ok()?)?;
    let align = std::mem::align_of::<SharedMemoryUserStreamSlotHeader>();
    unaligned.checked_add(align - 1).map(|v| v / align * align)
}

/// Returns the byte offset of the slot header at `slot_index`. `None` on overflow.
///
/// # Panics
///
/// Panics if `slot_index > 1`, as the C++ `CHECK_LE` does.
fn slot_header_offset(slot_index: u32, slot_capacity_bytes: u32) -> Option<usize> {
    assert!(slot_index <= 1, "slot index must be 0 or 1");
    let size = slot_size(slot_capacity_bytes)?;
    HEADER_SIZE.checked_add(usize::try_from(slot_index).ok()?.checked_mul(size)?)
}

/// The bytes of the slot header at `slot_header_offset`, which is the range of
/// `SharedMemoryUserStreamSlotHeader`.
fn slot_header_range(slot_header_offset: usize) -> std::ops::Range<usize> {
    slot_header_offset..slot_header_offset + SLOT_HEADER_SIZE
}

/// The total size of the header and both slots. `None` on overflow.
fn buffer_size(slot_capacity_bytes: u32) -> Option<usize> {
    slot_size(slot_capacity_bytes)?
        .checked_mul(2)?
        .checked_add(HEADER_SIZE)
}

/// Converts a header to the bytes that the crash handler reads, in the native byte
/// order.
fn header_bytes(header: &SharedMemoryUserStreamHeader) -> [u8; HEADER_SIZE] {
    let mut out = [0u8; HEADER_SIZE];
    let words = [
        header.magic,
        header.version,
        header.user_stream_type,
        header.active_slot_header_offset,
    ];
    for (chunk, word) in out.chunks_exact_mut(4).zip(words) {
        chunk.copy_from_slice(&word.to_ne_bytes());
    }
    out
}

/// Manages writing double-buffered user stream data into shared memory, for the
/// crash handler to read as minidump user streams.
///
/// The writer is not thread-safe for concurrent writes. The activation of a slot
/// is atomic, so the reads of the handler are consistent.
///
/// The two slots are the active one, which holds the last consistent snapshot,
/// and the inactive one, where [`Self::write_data`] writes. A successful write
/// activates the inactive slot.
pub struct SharedMemoryUserStreamWriter<R: UserStreamRegion> {
    mapped_region: R,
    slot_capacity_bytes: u32,
    inactive_slot_index: u32,
}

impl<R: UserStreamRegion> SharedMemoryUserStreamWriter<R> {
    /// Creates the writer, the region, and the stream header.
    ///
    /// # Panics
    ///
    /// Panics if `slot_capacity_bytes` is zero or above 4 MiB, if the sizes
    /// overflow, or if the region cannot be created, as the C++ `CHECK`s do.
    pub fn new(user_stream_type: u32, slot_capacity_bytes: u32) -> Self {
        assert!(slot_capacity_bytes > 0, "slot capacity must be non-zero");
        assert!(
            slot_capacity_bytes <= MAX_USER_STREAM_SLOT_CAPACITY_BYTES,
            "slot capacity is too large"
        );
        let size = buffer_size(slot_capacity_bytes).unwrap_or_else(|| panic!("size overflow"));
        // Validate the slot header offsets while constructing, as in C++.
        let _ = slot_header_offset(0, slot_capacity_bytes);
        let _ = slot_header_offset(1, slot_capacity_bytes);
        let mut mapped_region = R::create(size).unwrap_or_else(|| panic!("no shared memory"));
        let header = SharedMemoryUserStreamHeader {
            magic: USER_STREAM_MAGIC,
            version: USER_STREAM_VERSION,
            user_stream_type,
            active_slot_header_offset: NO_ACTIVE_SLOT_HEADER_OFFSET,
        };
        let bytes = mapped_region.bytes_mut();
        let Some(dst) = bytes.get_mut(..HEADER_SIZE) else {
            panic!("region is smaller than the header");
        };
        dst.copy_from_slice(&header_bytes(&header));
        SharedMemoryUserStreamWriter {
            mapped_region,
            slot_capacity_bytes,
            inactive_slot_index: 0,
        }
    }

    /// Runs `producer` on the inactive slot. It receives the writable payload of the
    /// slot, and returns the number of bytes written, or `None` on failure.
    /// Returns true if the write succeeded and the inactive slot became active.
    ///
    /// # Panics
    ///
    /// Panics if `producer` reports more bytes than the slot holds.
    pub fn write_data(&mut self, producer: impl FnOnce(&mut [u8]) -> Option<usize>) -> bool {
        let Some(new_active_offset) =
            slot_header_offset(self.inactive_slot_index, self.slot_capacity_bytes)
        else {
            panic!("slot offset overflow");
        };
        let generation = self.mapped_region.atomic_u32(new_active_offset);
        // The generation is incremented before the update, so it is odd while the
        // slot is dirty.
        generation.fetch_add(1, Ordering::AcqRel);

        let payload_start = new_active_offset + SLOT_HEADER_SIZE;
        let payload_end = payload_start + self.slot_capacity_bytes as usize;
        let bytes = self.mapped_region.bytes_mut();
        let Some(payload) = bytes.get_mut(payload_start..payload_end) else {
            panic!("slot payload is out of the region");
        };
        let payload_len = payload.len();
        let bytes_written = producer(payload);

        let Some(bytes_written) = bytes_written else {
            // Restore an even generation, so the reader can still detect a
            // concurrent change of a slot that was active.
            self.mapped_region
                .atomic_u32(new_active_offset)
                .fetch_add(1, Ordering::Release);
            return false;
        };
        assert!(
            bytes_written <= payload_len,
            "producer wrote more than the slot holds"
        );
        let Ok(payload_size) = u32::try_from(bytes_written) else {
            panic!("payload size does not fit in 32 bits");
        };
        let bytes = self.mapped_region.bytes_mut();
        if let Some(header) = bytes.get_mut(slot_header_range(new_active_offset)) {
            // `payload_size` is the second word of the slot header.
            if let Some(field) = header.get_mut(4..8) {
                field.copy_from_slice(&payload_size.to_ne_bytes());
            }
        }

        // The generation is incremented after the update, so it is even again.
        self.mapped_region
            .atomic_u32(new_active_offset)
            .fetch_add(1, Ordering::Release);
        // Make the slot active.
        let active_slot = self.mapped_region.atomic_u32(ACTIVE_SLOT_OFFSET_FIELD);
        let Ok(offset) = u32::try_from(new_active_offset) else {
            panic!("slot offset does not fit in 32 bits");
        };
        active_slot.store(offset, Ordering::Release);
        self.inactive_slot_index = 1 - self.inactive_slot_index;
        true
    }

    /// Duplicates the underlying read-only region, to pass to the handler processes.
    pub fn duplicate_region(&self) -> R::Duplicate {
        self.mapped_region.duplicate_region()
    }
}
