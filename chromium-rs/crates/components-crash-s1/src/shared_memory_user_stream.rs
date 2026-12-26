// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/crash/core/common/shared_memory_user_stream.h`.
//!
//! The memory layout of a shared memory region that an application uses to
//! expose data for minidump user streams to an out-of-process crash handler.
//! The data slots are double buffered: the application writes the inactive slot
//! and then points `active_slot_header_offset` at it. A crash in the middle of an
//! update leaves the previous slot intact.
//!
//! The structs are `repr(C)`, so their fields have the C++ layout. Each `u32`
//! field is stored in the native byte order of the machine.

/// "USTR" in little-endian.
pub const USER_STREAM_MAGIC: u32 = 0x5254_5355;

pub const USER_STREAM_VERSION: u32 = 1;

/// The sentinel offset that means no data slot is active, so no valid stream
/// data was written yet.
pub const NO_ACTIVE_SLOT_HEADER_OFFSET: u32 = 0;

/// The envelope header at the start of the region. The two data slots follow it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SharedMemoryUserStreamHeader {
    pub magic: u32,
    pub version: u32,
    /// The minidump user stream type, for example one registered with Crashpad.
    pub user_stream_type: u32,
    /// The byte offset, from the start of this header, of the latest consistent
    /// slot header, or `NO_ACTIVE_SLOT_HEADER_OFFSET` if nothing was written.
    pub active_slot_header_offset: u32,
}

/// The header at the start of each data slot.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SharedMemoryUserStreamSlotHeader {
    /// Counter that is incremented before and after each update. An odd value
    /// means an update is in progress.
    pub generation: u32,
    /// The number of payload bytes written to this slot.
    pub payload_size: u32,
}

const _: () = assert!(std::mem::size_of::<SharedMemoryUserStreamHeader>() == 16);
const _: () = assert!(std::mem::align_of::<SharedMemoryUserStreamHeader>() == 4);
const _: () = assert!(std::mem::size_of::<SharedMemoryUserStreamSlotHeader>() == 8);
const _: () = assert!(std::mem::align_of::<SharedMemoryUserStreamSlotHeader>() == 4);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn magic_is_usr_in_little_endian() {
        assert_eq!(USER_STREAM_MAGIC.to_le_bytes(), *b"USTR");
        assert_eq!(USER_STREAM_VERSION, 1);
        assert_eq!(NO_ACTIVE_SLOT_HEADER_OFFSET, 0);
    }

    #[test]
    fn header_layout_is_four_u32_fields() {
        assert_eq!(std::mem::size_of::<SharedMemoryUserStreamHeader>(), 16);
        assert_eq!(std::mem::size_of::<SharedMemoryUserStreamSlotHeader>(), 8);
    }
}
