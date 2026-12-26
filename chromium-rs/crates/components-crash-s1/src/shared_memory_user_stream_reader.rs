// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/crash/core/common/shared_memory_user_stream_reader.h` and `.cc`.
//!
//! The C++ reads the region with atomic acquire loads and copies each slot
//! between two reads of its generation. Safe Rust has no atomic loads on a plain
//! byte slice, so the fields are read as ordinary native-endian values. The
//! generation checks still detect a writer that changed the slot during the copy,
//! as in C++, but without the ordering guarantees of the atomics.

use std::mem::align_of;

use crate::shared_memory_user_stream::{
    SharedMemoryUserStreamHeader, SharedMemoryUserStreamSlotHeader, NO_ACTIVE_SLOT_HEADER_OFFSET,
    USER_STREAM_MAGIC, USER_STREAM_VERSION,
};

/// The byte size of the envelope header.
const HEADER_SIZE: usize = std::mem::size_of::<SharedMemoryUserStreamHeader>();
/// The byte size of a slot header.
const SLOT_HEADER_SIZE: usize = std::mem::size_of::<SharedMemoryUserStreamSlotHeader>();

// Byte offsets of the fields, following the `repr(C)` layout.
const HEADER_MAGIC: usize = 0;
const HEADER_VERSION: usize = 4;
const HEADER_USER_STREAM_TYPE: usize = 8;
const HEADER_ACTIVE_SLOT_HEADER_OFFSET: usize = 12;
const SLOT_GENERATION: usize = 0;
const SLOT_PAYLOAD_SIZE: usize = 4;

/// How many times a read is retried while a writer is updating the slot.
const MAX_ATTEMPTS: usize = 10;

/// Holds the minidump user stream metadata and payload that were extracted
/// from a shared memory region.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserStreamData {
    pub user_stream_type: u32,
    pub payload: Vec<u8>,
}

/// Why one attempt to read a slot payload failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReadSlotError {
    /// A writer was changing the slot (an odd generation, or the generation
    /// changed during the read).
    TransientConflict,
    /// The slot header or payload is malformed, or outside the buffer, while the
    /// slot is stable.
    CorruptData,
}

/// Reads the native-endian `u32` at `offset`, or None if it is outside `bytes`.
fn read_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    let end = offset.checked_add(4)?;
    let field: [u8; 4] = bytes.get(offset..end)?.try_into().ok()?;
    Some(u32::from_ne_bytes(field))
}

/// Validates the envelope header: its size, its alignment, the magic and the
/// version.
fn validate_and_get_header(user_stream_buffer: &[u8]) -> bool {
    if user_stream_buffer.len() < HEADER_SIZE
        || !(user_stream_buffer.as_ptr() as usize)
            .is_multiple_of(align_of::<SharedMemoryUserStreamHeader>())
    {
        return false;
    }
    read_u32(user_stream_buffer, HEADER_MAGIC) == Some(USER_STREAM_MAGIC)
        && read_u32(user_stream_buffer, HEADER_VERSION) == Some(USER_STREAM_VERSION)
}

/// Validates that `active_slot_header_offset` is a usable slot header offset in
/// `user_stream_buffer`, and returns it as an index. The offset must not be the
/// sentinel, must be past the envelope header, must be aligned, and the slot
/// header must fit in the buffer.
fn validate_and_get_slot_header(
    user_stream_buffer: &[u8],
    active_slot_header_offset: u32,
) -> Option<usize> {
    if active_slot_header_offset == NO_ACTIVE_SLOT_HEADER_OFFSET {
        return None;
    }
    let offset = usize::try_from(active_slot_header_offset).ok()?;
    if offset < HEADER_SIZE
        || !offset.is_multiple_of(align_of::<SharedMemoryUserStreamSlotHeader>())
    {
        return None;
    }
    let slot_header_end = offset.checked_add(SLOT_HEADER_SIZE)?;
    if slot_header_end > user_stream_buffer.len() {
        return None;
    }
    Some(offset)
}

/// Makes one read attempt of the payload of the slot whose header is at the
/// offset `slot`. The payload follows the slot header.
fn try_read_slot_payload(user_stream_buffer: &[u8], slot: usize) -> Result<Vec<u8>, ReadSlotError> {
    let generation_before =
        read_u32(user_stream_buffer, slot + SLOT_GENERATION).ok_or(ReadSlotError::CorruptData)?;
    if generation_before & 1 != 0 {
        // An odd generation means an update is in progress.
        return Err(ReadSlotError::TransientConflict);
    }

    let payload_size =
        read_u32(user_stream_buffer, slot + SLOT_PAYLOAD_SIZE).ok_or(ReadSlotError::CorruptData)?;

    let payload_range = slot
        .checked_add(SLOT_HEADER_SIZE)
        .and_then(|start| {
            start
                .checked_add(usize::try_from(payload_size).ok()?)
                .map(|end| (start, end))
        })
        .filter(|&(_, end)| end <= user_stream_buffer.len());
    let Some((payload_start, payload_end)) = payload_range else {
        // If the slot changed during the read, the bounds may be stale, so this
        // is a transient conflict. Otherwise the data is corrupt.
        let current_generation = read_u32(user_stream_buffer, slot + SLOT_GENERATION);
        if current_generation != Some(generation_before) {
            return Err(ReadSlotError::TransientConflict);
        }
        return Err(ReadSlotError::CorruptData);
    };

    let payload = user_stream_buffer
        .get(payload_start..payload_end)
        .ok_or(ReadSlotError::CorruptData)?
        .to_vec();

    let generation_after = read_u32(user_stream_buffer, slot + SLOT_GENERATION);
    if generation_after != Some(generation_before) {
        // The slot changed during the copy.
        return Err(ReadSlotError::TransientConflict);
    }

    Ok(payload)
}

/// Extracts the payload and the stream type from `user_stream_buffer`. Returns
/// None if the buffer or the active slot is invalid, corrupt, unaligned, or was
/// changed concurrently in every read attempt.
///
/// The buffer must follow the layout of `shared_memory_user_stream.rs`. Lengths
/// read from the buffer only decide which bytes are copied, and each read is
/// bounds checked, so a damaged buffer cannot make the copy larger than the
/// buffer.
pub fn extract_shared_memory_user_stream_data(user_stream_buffer: &[u8]) -> Option<UserStreamData> {
    if !validate_and_get_header(user_stream_buffer) {
        return None;
    }

    // Retry until a consistent snapshot of the active slot is read.
    for attempt in 0..MAX_ATTEMPTS {
        let active_slot_header_offset =
            read_u32(user_stream_buffer, HEADER_ACTIVE_SLOT_HEADER_OFFSET)?;
        let slot = validate_and_get_slot_header(user_stream_buffer, active_slot_header_offset)?;

        match try_read_slot_payload(user_stream_buffer, slot) {
            Ok(payload) => {
                return Some(UserStreamData {
                    user_stream_type: read_u32(user_stream_buffer, HEADER_USER_STREAM_TYPE)?,
                    payload,
                });
            }
            Err(ReadSlotError::CorruptData) => return None,
            Err(ReadSlotError::TransientConflict) => {
                if attempt + 1 < MAX_ATTEMPTS {
                    std::thread::yield_now();
                }
            }
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFAULT_USER_STREAM_TYPE: u32 = 123;
    const DEFAULT_SLOT_CAPACITY_BYTES: usize = 128;

    fn write_u32(bytes: &mut [u8], offset: usize, value: u32) {
        let end = offset + 4;
        if let Some(field) = bytes.get_mut(offset..end) {
            field.copy_from_slice(&value.to_ne_bytes());
        }
    }

    /// Builds a region the way the writer lays it out: the header, then one
    /// slot header at offset 16 with its payload right after it. The region
    /// size is the slot capacity plus the two headers.
    fn create_valid_buffer(
        payload: &[u8],
        user_stream_type: u32,
        slot_capacity_bytes: usize,
    ) -> Vec<u8> {
        let mut buffer = vec![0u8; HEADER_SIZE + SLOT_HEADER_SIZE + slot_capacity_bytes];
        let slot_offset = HEADER_SIZE as u32;
        write_u32(&mut buffer, HEADER_MAGIC, USER_STREAM_MAGIC);
        write_u32(&mut buffer, HEADER_VERSION, USER_STREAM_VERSION);
        write_u32(&mut buffer, HEADER_USER_STREAM_TYPE, user_stream_type);
        write_u32(&mut buffer, HEADER_ACTIVE_SLOT_HEADER_OFFSET, slot_offset);
        write_u32(&mut buffer, HEADER_SIZE + SLOT_GENERATION, 2);
        write_u32(
            &mut buffer,
            HEADER_SIZE + SLOT_PAYLOAD_SIZE,
            payload.len() as u32,
        );
        let payload_start = HEADER_SIZE + SLOT_HEADER_SIZE;
        if let Some(target) = buffer.get_mut(payload_start..payload_start + payload.len()) {
            target.copy_from_slice(payload);
        }
        buffer
    }

    fn default_buffer(payload: &[u8]) -> Vec<u8> {
        create_valid_buffer(
            payload,
            DEFAULT_USER_STREAM_TYPE,
            DEFAULT_SLOT_CAPACITY_BYTES,
        )
    }

    const SLOT_OFFSET: usize = HEADER_SIZE;

    #[test]
    fn extract_valid_data() {
        let expected = vec![0x01, 0x02, 0x03, 0x04, 0x05];
        let buffer = default_buffer(&expected);
        let stream_data = extract_shared_memory_user_stream_data(&buffer);
        assert_eq!(
            stream_data,
            Some(UserStreamData {
                user_stream_type: DEFAULT_USER_STREAM_TYPE,
                payload: expected,
            })
        );
    }

    #[test]
    fn extract_handles_zero_byte_payload() {
        let buffer = default_buffer(&[]);
        let stream_data = extract_shared_memory_user_stream_data(&buffer);
        assert_eq!(
            stream_data,
            Some(UserStreamData {
                user_stream_type: DEFAULT_USER_STREAM_TYPE,
                payload: Vec::new(),
            })
        );
    }

    #[test]
    fn extract_rejects_invalid_buffer() {
        assert_eq!(extract_shared_memory_user_stream_data(&[]), None);
        let small_buffer = vec![0u8; HEADER_SIZE - 1];
        assert_eq!(extract_shared_memory_user_stream_data(&small_buffer), None);
    }

    #[test]
    fn extract_returns_none_when_no_active_slot() {
        let mut buffer = default_buffer(&[]);
        write_u32(&mut buffer, HEADER_ACTIVE_SLOT_HEADER_OFFSET, 0);
        assert_eq!(extract_shared_memory_user_stream_data(&buffer), None);
    }

    #[test]
    fn extract_rejects_invalid_magic_or_version() {
        let mut buffer = default_buffer(&[1, 2, 3]);
        write_u32(&mut buffer, HEADER_MAGIC, 0xDEAD_BEEF);
        assert_eq!(extract_shared_memory_user_stream_data(&buffer), None);

        write_u32(&mut buffer, HEADER_MAGIC, USER_STREAM_MAGIC);
        write_u32(&mut buffer, HEADER_VERSION, 999);
        assert_eq!(extract_shared_memory_user_stream_data(&buffer), None);
    }

    #[test]
    fn extract_rejects_corrupt_payload_size() {
        let mut buffer = default_buffer(&[1, 2, 3]);
        write_u32(&mut buffer, SLOT_OFFSET + SLOT_PAYLOAD_SIZE, 0xFFFF_FFFF);
        assert_eq!(extract_shared_memory_user_stream_data(&buffer), None);
    }

    #[test]
    fn extract_rejects_corrupt_active_slot_header_offset() {
        let mut buffer = default_buffer(&[1, 2, 3]);
        // The end of the slot header overflows.
        write_u32(&mut buffer, HEADER_ACTIVE_SLOT_HEADER_OFFSET, 0xFFFF_FFF0);
        assert_eq!(extract_shared_memory_user_stream_data(&buffer), None);
        // The offset is past the end of the buffer.
        let past_end = (buffer.len() + 1024) as u32;
        write_u32(&mut buffer, HEADER_ACTIVE_SLOT_HEADER_OFFSET, past_end);
        assert_eq!(extract_shared_memory_user_stream_data(&buffer), None);
    }

    #[test]
    fn extract_rejects_dirty_slot_generation() {
        let mut buffer = default_buffer(&[1, 2, 3]);
        // An odd generation means an update is in progress.
        write_u32(&mut buffer, SLOT_OFFSET + SLOT_GENERATION, 1);
        assert_eq!(extract_shared_memory_user_stream_data(&buffer), None);
    }

    #[test]
    fn stream_type_comes_from_header() {
        let buffer = create_valid_buffer(&[9], 0xABCD, 16);
        let stream_data = extract_shared_memory_user_stream_data(&buffer);
        assert_eq!(stream_data.map(|data| data.user_stream_type), Some(0xABCD));
    }
}
