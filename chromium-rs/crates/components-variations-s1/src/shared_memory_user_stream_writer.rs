// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/crash/core/common/shared_memory_user_stream_writer.{h,cc}`.
//!
//! The layout comes from [`components_crash_s1::shared_memory_user_stream`].
//! The C++ maps a shared memory region and writes through pointers. That needs
//! `unsafe` code, which this crate forbids, so the mapping is the
//! [`UserStreamRegion`] trait. The caller supplies a region that is shared with
//! the crash handler. The header and slot words of the region are accessed only
//! through [`UserStreamRegion::atomic_u32`], and the payload only through
//! [`UserStreamRegion::with_payload_mut`], so the two views never overlap.

use std::ops::Range;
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
const ACTIVE_SLOT_OFFSET_FIELD: usize =
    std::mem::offset_of!(SharedMemoryUserStreamHeader, active_slot_header_offset);
/// The byte offset of `generation` in a slot header.
const GENERATION_FIELD: usize = std::mem::offset_of!(SharedMemoryUserStreamSlotHeader, generation);
/// The byte offset of `payload_size` in a slot header.
const PAYLOAD_SIZE_FIELD: usize =
    std::mem::offset_of!(SharedMemoryUserStreamSlotHeader, payload_size);

/// A shared memory region that the writer maps. The caller supplies it, since the
/// mapping needs `unsafe` code.
pub trait UserStreamRegion: Sized {
    /// The read-only handle that the crash handler processes receive.
    type Duplicate;

    /// Creates a zeroed region of `size` bytes. Returns `None` if it cannot be
    /// created, which the writer treats as a failed CHECK.
    fn create(size: usize) -> Option<Self>;

    /// Runs `f` on the writable payload bytes at `range` of the region. Returns
    /// `None` if `range` is not inside the region. The words of the header and of
    /// the slot headers are never passed to `f`.
    fn with_payload_mut<T>(
        &mut self,
        range: Range<usize>,
        f: impl FnOnce(&mut [u8]) -> T,
    ) -> Option<T>;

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

/// The byte offsets of the generation and of the payload size of the slot header
/// at `slot_header_offset`. These are the words that `GetSlotHeader` gives in C++.
fn slot_header_word_offsets(slot_header_offset: usize) -> (usize, usize) {
    (
        slot_header_offset + GENERATION_FIELD,
        slot_header_offset + PAYLOAD_SIZE_FIELD,
    )
}

/// The total size of the header and both slots. `None` on overflow.
fn buffer_size(slot_capacity_bytes: u32) -> Option<usize> {
    slot_size(slot_capacity_bytes)?
        .checked_mul(2)?
        .checked_add(HEADER_SIZE)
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
        let mapped_region = R::create(size).unwrap_or_else(|| panic!("no shared memory"));
        // The four header words, in the order of `SharedMemoryUserStreamHeader`.
        let words = [
            USER_STREAM_MAGIC,
            USER_STREAM_VERSION,
            user_stream_type,
            NO_ACTIVE_SLOT_HEADER_OFFSET,
        ];
        for (index, word) in words.into_iter().enumerate() {
            mapped_region
                .atomic_u32(index * std::mem::size_of::<u32>())
                .store(word, Ordering::Relaxed);
        }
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
        let (generation_offset, payload_size_offset) = slot_header_word_offsets(new_active_offset);
        // The generation is incremented before the update, so it is odd while the
        // slot is dirty.
        self.mapped_region
            .atomic_u32(generation_offset)
            .fetch_add(1, Ordering::AcqRel);

        let capacity = self.slot_capacity_bytes as usize;
        let payload_start = new_active_offset + SLOT_HEADER_SIZE;
        let Some(bytes_written) = self
            .mapped_region
            .with_payload_mut(payload_start..payload_start + capacity, producer)
        else {
            panic!("slot payload is out of the region");
        };

        let Some(bytes_written) = bytes_written else {
            // Restore an even generation, so the reader can still detect a
            // concurrent change of a slot that was active.
            self.mapped_region
                .atomic_u32(generation_offset)
                .fetch_add(1, Ordering::Release);
            return false;
        };
        assert!(
            bytes_written <= capacity,
            "producer wrote more than the slot holds"
        );
        let Ok(payload_size) = u32::try_from(bytes_written) else {
            panic!("payload size does not fit in 32 bits");
        };
        self.mapped_region
            .atomic_u32(payload_size_offset)
            .store(payload_size, Ordering::Relaxed);

        // The generation is incremented after the update, so it is even again.
        self.mapped_region
            .atomic_u32(generation_offset)
            .fetch_add(1, Ordering::Release);
        // Make the slot active.
        let Ok(offset) = u32::try_from(new_active_offset) else {
            panic!("slot offset does not fit in 32 bits");
        };
        self.mapped_region
            .atomic_u32(ACTIVE_SLOT_OFFSET_FIELD)
            .store(offset, Ordering::Release);
        self.inactive_slot_index = 1 - self.inactive_slot_index;
        true
    }

    /// Duplicates the underlying read-only region, to pass to the handler processes.
    pub fn duplicate_region(&self) -> R::Duplicate {
        self.mapped_region.duplicate_region()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// The storage of a fake region. The words are atomic, as the header and the
    /// slot headers are in shared memory. The payload bytes are in their own
    /// buffer, so no byte of a word is also a payload byte.
    struct Shared {
        words: Vec<AtomicU32>,
        bytes: RefCell<Vec<u8>>,
    }

    /// A fake region. The writer and the reader share the storage, as the writer
    /// and the crash handler share the memory of a region.
    #[derive(Clone)]
    struct FakeRegion {
        shared: Rc<Shared>,
    }

    impl UserStreamRegion for FakeRegion {
        type Duplicate = FakeRegion;

        fn create(size: usize) -> Option<Self> {
            let words = (0..size.div_ceil(4)).map(|_| AtomicU32::new(0)).collect();
            Some(FakeRegion {
                shared: Rc::new(Shared {
                    words,
                    bytes: RefCell::new(vec![0; size]),
                }),
            })
        }

        fn with_payload_mut<T>(
            &mut self,
            range: Range<usize>,
            f: impl FnOnce(&mut [u8]) -> T,
        ) -> Option<T> {
            let mut bytes = self.shared.bytes.borrow_mut();
            let payload = bytes.get_mut(range)?;
            Some(f(payload))
        }

        fn atomic_u32(&self, offset: usize) -> &AtomicU32 {
            &self.shared.words[offset / 4]
        }

        fn duplicate_region(&self) -> FakeRegion {
            self.clone()
        }
    }

    impl FakeRegion {
        /// The reader's view of the word at `offset`.
        fn word(&self, offset: usize) -> u32 {
            self.atomic_u32(offset).load(Ordering::Acquire)
        }

        /// The reader's view of the payload bytes at `range`.
        fn payload(&self, range: Range<usize>) -> Vec<u8> {
            self.shared.bytes.borrow()[range].to_vec()
        }
    }

    /// True if `f` panics. Test helper for the `CHECK` failures of C++.
    fn panics<F: FnOnce()>(f: F) -> bool {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).is_err()
    }

    /// The offset of the first slot header, after the header.
    const SLOT0_OFFSET: usize = HEADER_SIZE;

    /// The offset of the second slot header, for a slot of `capacity` bytes.
    fn slot1_offset(capacity: u32) -> usize {
        SLOT0_OFFSET + slot_size(capacity).expect("size fits")
    }

    /// The offset of the inactive slot, given the active offset.
    fn inactive_slot_offset(active: u32, capacity: u32) -> usize {
        if active as usize == SLOT0_OFFSET {
            slot1_offset(capacity)
        } else {
            SLOT0_OFFSET
        }
    }

    #[test]
    fn valid_initializes_header() {
        const STREAM_TYPE: u32 = 1234;
        const SLOT_CAPACITY_BYTES: u32 = 1024;
        let writer =
            SharedMemoryUserStreamWriter::<FakeRegion>::new(STREAM_TYPE, SLOT_CAPACITY_BYTES);
        let region = writer.duplicate_region();
        assert_eq!(region.word(0), USER_STREAM_MAGIC);
        assert_eq!(region.word(4), USER_STREAM_VERSION);
        assert_eq!(region.word(8), STREAM_TYPE);
        assert_eq!(region.word(12), NO_ACTIVE_SLOT_HEADER_OFFSET);
        // Everything after the header is zero: the slot headers and the payloads.
        let buffer = buffer_size(SLOT_CAPACITY_BYTES).expect("size fits");
        for offset in (HEADER_SIZE..buffer).step_by(4) {
            assert_eq!(region.word(offset), 0, "word at {offset}");
        }
        assert!(region.payload(HEADER_SIZE..buffer).iter().all(|&b| b == 0));
    }

    #[test]
    fn rejects_invalid_slot_size() {
        // Below minimum slot size (0).
        assert!(panics(|| {
            let _ = SharedMemoryUserStreamWriter::<FakeRegion>::new(1, 0);
        }));
        // Numeric overflow size.
        assert!(panics(|| {
            let _ = SharedMemoryUserStreamWriter::<FakeRegion>::new(1, u32::MAX);
        }));
    }

    #[test]
    fn consecutive_writes_ping_pong_slots() {
        const SLOT_CAPACITY_BYTES: u32 = 64;
        let mut writer = SharedMemoryUserStreamWriter::<FakeRegion>::new(100, SLOT_CAPACITY_BYTES);
        let read_mapping = writer.duplicate_region();
        // Initially no active slot.
        assert_eq!(read_mapping.word(12), NO_ACTIVE_SLOT_HEADER_OFFSET);
        let slot0_offset = SLOT0_OFFSET as u32;
        let slot1_offset = slot1_offset(SLOT_CAPACITY_BYTES) as u32;

        // Write 1: targets first slot.
        assert!(writer.write_data(|data| {
            data.fill(0x11);
            Some(10)
        }));
        assert_eq!(read_mapping.word(12), slot0_offset);
        assert_eq!(
            read_mapping.word(slot0_offset as usize + GENERATION_FIELD),
            2
        );
        assert_eq!(
            read_mapping.word(slot0_offset as usize + PAYLOAD_SIZE_FIELD),
            10
        );

        // Write 2: targets second slot.
        assert!(writer.write_data(|data| {
            data.fill(0x22);
            Some(20)
        }));
        assert_eq!(read_mapping.word(12), slot1_offset);
        assert_eq!(
            read_mapping.word(slot1_offset as usize + GENERATION_FIELD),
            2
        );
        assert_eq!(
            read_mapping.word(slot1_offset as usize + PAYLOAD_SIZE_FIELD),
            20
        );

        // Write 3: targets first slot again.
        assert!(writer.write_data(|data| {
            data.fill(0x33);
            Some(30)
        }));
        assert_eq!(read_mapping.word(12), slot0_offset);
        assert_eq!(
            read_mapping.word(slot0_offset as usize + GENERATION_FIELD),
            4
        );
        assert_eq!(
            read_mapping.word(slot0_offset as usize + PAYLOAD_SIZE_FIELD),
            30
        );
    }

    #[test]
    fn failed_write_preserves_previous_active_slot() {
        const SLOT_CAPACITY_BYTES: u32 = 64;
        let mut writer = SharedMemoryUserStreamWriter::<FakeRegion>::new(1, SLOT_CAPACITY_BYTES);
        let read_mapping = writer.duplicate_region();

        // Successful write to the new active slot.
        assert!(writer.write_data(|data| {
            data.fill(0xAA);
            Some(16)
        }));
        let active = read_mapping.word(12);
        let active_offset = active as usize;
        assert_eq!(read_mapping.word(active_offset + GENERATION_FIELD), 2);
        assert_eq!(read_mapping.word(active_offset + PAYLOAD_SIZE_FIELD), 16);

        // Producer returns None (failure).
        assert!(!writer.write_data(|_| None));

        // Active slot and its contents must remain untouched.
        assert_eq!(read_mapping.word(12), active);
        assert_eq!(read_mapping.word(active_offset + GENERATION_FIELD), 2);
        assert_eq!(read_mapping.word(active_offset + PAYLOAD_SIZE_FIELD), 16);

        // The inactive slot attempted an update, so its generation should have
        // incremented to 2 (even/clean state).
        let inactive = inactive_slot_offset(active, SLOT_CAPACITY_BYTES);
        assert_eq!(read_mapping.word(inactive + GENERATION_FIELD), 2);

        // Producer attempts write exceeding slot size (contract violation).
        assert!(panics(|| {
            writer.write_data(|_| Some(SLOT_CAPACITY_BYTES as usize + 1));
        }));
        assert_eq!(read_mapping.word(12), active);
        assert_eq!(read_mapping.word(active_offset + GENERATION_FIELD), 2);
        assert_eq!(read_mapping.word(active_offset + PAYLOAD_SIZE_FIELD), 16);

        // Verify active slot data was preserved intact.
        let payload_start = active_offset + SLOT_HEADER_SIZE;
        let active_payload = read_mapping.payload(payload_start..payload_start + 16);
        assert!(active_payload.iter().all(|&b| b == 0xAA));
    }

    #[test]
    fn write_data_boundary_payload_sizes() {
        const SLOT_CAPACITY_BYTES: u32 = 64;
        let mut writer = SharedMemoryUserStreamWriter::<FakeRegion>::new(1, SLOT_CAPACITY_BYTES);
        let read_mapping = writer.duplicate_region();
        let initial = read_mapping.word(12);
        assert_eq!(initial, NO_ACTIVE_SLOT_HEADER_OFFSET);

        // Write zero bytes.
        assert!(writer.write_data(|_| Some(0)));
        let first = read_mapping.word(12);
        assert_ne!(first, initial);
        let first_offset = first as usize;
        assert_eq!(read_mapping.word(first_offset + GENERATION_FIELD), 2);
        assert_eq!(read_mapping.word(first_offset + PAYLOAD_SIZE_FIELD), 0);

        // Write exactly slot size.
        assert!(writer.write_data(|data| {
            data.fill(0xFF);
            Some(SLOT_CAPACITY_BYTES as usize)
        }));
        let second = read_mapping.word(12);
        assert_ne!(second, first);
        assert_ne!(second, initial);
        let second_offset = second as usize;
        assert_eq!(read_mapping.word(second_offset + GENERATION_FIELD), 2);
        assert_eq!(
            read_mapping.word(second_offset + PAYLOAD_SIZE_FIELD),
            SLOT_CAPACITY_BYTES
        );
    }

    #[test]
    fn generation_counter_allows_race_detection() {
        const SLOT_CAPACITY_BYTES: u32 = 64;
        let mut writer = SharedMemoryUserStreamWriter::<FakeRegion>::new(1, SLOT_CAPACITY_BYTES);
        let read_mapping = writer.duplicate_region();

        // Step 1: Writer populates Slot A. Record generation as the reader's initial
        // snapshot.
        assert!(writer.write_data(|data| {
            data.fill(0xAA);
            Some(16)
        }));
        let slot_a = read_mapping.word(12) as usize;
        let initial_gen_a = read_mapping.word(slot_a + GENERATION_FIELD);
        assert_eq!(initial_gen_a, 2);
        assert_eq!(initial_gen_a & 1, 0);

        // Step 2: Writer populates Slot B. Slot A is now the inactive slot.
        assert!(writer.write_data(|data| {
            data.fill(0xBB);
            Some(16)
        }));
        let slot_b = read_mapping.word(12) as usize;
        assert_ne!(slot_b, slot_a);

        // Step 3: Writer updates Slot A again. Intercept generation mid-write to
        // verify that a concurrent reader sees the odd (dirty) generation bit.
        let mut race_detected_mid_write = false;
        assert!(writer.write_data(|data| {
            let mid_write_gen_a = read_mapping.word(slot_a + GENERATION_FIELD);
            assert_eq!(mid_write_gen_a, 3);
            assert_ne!(mid_write_gen_a, initial_gen_a);
            assert_eq!(mid_write_gen_a & 1, 1);
            if mid_write_gen_a != initial_gen_a || (mid_write_gen_a & 1) == 1 {
                race_detected_mid_write = true;
            }
            data.fill(0xCC);
            Some(16)
        }));
        assert!(race_detected_mid_write);

        // Step 4: After write completes, reader verifies generation changed from
        // initial snapshot.
        let post_write_gen_a = read_mapping.word(slot_a + GENERATION_FIELD);
        assert_eq!(post_write_gen_a, 4);
        assert_ne!(post_write_gen_a, initial_gen_a);
    }
}
