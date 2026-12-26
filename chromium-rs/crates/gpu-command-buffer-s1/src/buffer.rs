// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/common/buffer.h` and `buffer.cc`.
//!
//! A [`Buffer`] is memory shared between the client and the service. In C++
//! the memory is bytes that both sides change at any time, through pointers.
//! Here the memory is a list of 32-bit atomic words, so that it can be shared
//! and changed without `unsafe` code. Byte offsets are converted to words in
//! little-endian order, which is the byte order of the C++ on the platforms
//! that are ported.

use std::rc::Rc;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::OnceLock;

use chromium_base::shared_memory::UnsafeSharedMemoryRegion;
use chromium_base::token::Token;
use third_party_api::crypto::{Digest, HashKind};

/// Size of one memory word, in bytes (`sizeof(base::subtle::Atomic32)`).
const WORD_SIZE: u32 = 4;

/// `base::WritableSharedMemoryMapping`. Mapping memory is an operating system
/// call, so the caller supplies the mapping. It must cover [`Self::size`] bytes
/// with words, and the words must stay valid while the buffer lives.
pub trait WritableSharedMemoryMapping {
    /// `guid()`: the GUID of the region that was mapped.
    fn guid(&self) -> Token;
    /// `size()`: the size of the mapping, in bytes.
    fn size(&self) -> usize;
    /// The mapped memory, as words. There are at least `ceil(size() / 4)`.
    fn words(&self) -> &[AtomicI32];
}

/// `gpu::BufferBacking`: the memory of a [`Buffer`].
pub trait BufferBacking {
    /// `shared_memory_region()`: the region, or an invalid region when the
    /// memory is not shared.
    fn shared_memory_region(&self) -> &UnsafeSharedMemoryRegion {
        static INVALID_REGION: OnceLock<UnsafeSharedMemoryRegion> = OnceLock::new();
        INVALID_REGION.get_or_init(UnsafeSharedMemoryRegion::default)
    }
    /// `GetGUID()`: the GUID of the shared memory. It is zero when there is none.
    fn get_guid(&self) -> Token {
        Token::default()
    }
    /// `GetMemory()`: the memory, as words.
    fn get_memory(&self) -> &[AtomicI32];
    /// `GetSize()`: the size of the memory, in bytes.
    fn get_size(&self) -> u32;
    /// `as_byte_span()`: the first `get_size()` bytes of the memory, in
    /// little-endian order. The C++ returns a view. Here it is a copy, since
    /// the memory is atomic words that cannot be viewed as bytes safely.
    fn as_byte_span(&self) -> Vec<u8> {
        let size = self.get_size() as usize;
        self.get_memory()
            .iter()
            .flat_map(|word| word.load(Ordering::Relaxed).to_le_bytes())
            .take(size)
            .collect()
    }
}

/// `gpu::MemoryBufferBacking`: memory that is only in this process.
#[derive(Debug)]
pub struct MemoryBufferBacking {
    memory: Box<[AtomicI32]>,
    size: u32,
}

impl MemoryBufferBacking {
    /// `MemoryBufferBacking(size, alignment)`. The memory is zeroed. The
    /// alignment must be zero or a power of two. The memory is always 4-byte
    /// aligned in Rust, so a larger alignment cannot be observed.
    pub fn new(size: u32, alignment: u32) -> Self {
        debug_assert!(
            alignment == 0 || alignment.is_power_of_two(),
            "the alignment must be a power of two"
        );
        let words = size.div_ceil(WORD_SIZE) as usize;
        let memory = (0..words).map(|_| AtomicI32::new(0)).collect();
        Self { memory, size }
    }
}

impl BufferBacking for MemoryBufferBacking {
    fn get_memory(&self) -> &[AtomicI32] {
        &self.memory
    }

    fn get_size(&self) -> u32 {
        self.size
    }
}

/// `gpu::SharedMemoryBufferBacking`: memory from a shared memory region, which
/// is mapped in this process.
pub struct SharedMemoryBufferBacking {
    shared_memory_region: UnsafeSharedMemoryRegion,
    shared_memory_mapping: Box<dyn WritableSharedMemoryMapping>,
}

impl SharedMemoryBufferBacking {
    /// `SharedMemoryBufferBacking(region, mapping)`. The GUIDs of the region
    /// and the mapping must be the same.
    pub fn new(
        shared_memory_region: UnsafeSharedMemoryRegion,
        shared_memory_mapping: Box<dyn WritableSharedMemoryMapping>,
    ) -> Self {
        debug_assert_eq!(
            shared_memory_region.guid().copied().unwrap_or_default(),
            shared_memory_mapping.guid()
        );
        debug_assert!(shared_memory_mapping.size() <= u32::MAX as usize);
        Self {
            shared_memory_region,
            shared_memory_mapping,
        }
    }
}

impl BufferBacking for SharedMemoryBufferBacking {
    fn shared_memory_region(&self) -> &UnsafeSharedMemoryRegion {
        &self.shared_memory_region
    }

    fn get_guid(&self) -> Token {
        self.shared_memory_region
            .guid()
            .copied()
            .unwrap_or_default()
    }

    fn get_memory(&self) -> &[AtomicI32] {
        self.shared_memory_mapping.words()
    }

    fn get_size(&self) -> u32 {
        self.shared_memory_mapping.size() as u32
    }
}

impl std::fmt::Debug for Buffer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Buffer")
            .field("size", &self.size())
            .finish()
    }
}

/// `gpu::Buffer`: memory of a fixed size that is shared with the other side of
/// the command buffer. Create it with `Rc::new`, which is `scoped_refptr`.
pub struct Buffer {
    backing: Box<dyn BufferBacking>,
}

impl Buffer {
    /// `Buffer(backing)`. The memory must not be empty.
    pub fn new(backing: Box<dyn BufferBacking>) -> Self {
        debug_assert!(
            backing.get_size() != 0,
            "The memory must be mapped to create a Buffer"
        );
        Self { backing }
    }

    /// `backing()`.
    pub fn backing(&self) -> &dyn BufferBacking {
        self.backing.as_ref()
    }

    /// `memory()`: the memory, as words. The C++ returns a pointer to bytes.
    pub fn memory(&self) -> &[AtomicI32] {
        self.backing.get_memory()
    }

    /// `size()`: the size of the buffer, in bytes.
    pub fn size(&self) -> u32 {
        self.backing.get_size()
    }

    /// `as_byte_span()`: a copy of the whole buffer as bytes. See
    /// [`BufferBacking::as_byte_span`].
    pub fn as_byte_span(&self) -> Vec<u8> {
        self.backing.as_byte_span()
    }

    /// Reads `len` bytes at `offset`. Returns `None` if they are not all in the
    /// buffer. This is the bounded form of [`Buffer::as_byte_span`].
    pub fn read_bytes(&self, offset: u32, len: u32) -> Option<Vec<u8>> {
        if !self.in_bounds(offset, len) {
            return None;
        }
        let memory = self.memory();
        Some(
            (offset..offset + len)
                .map(|index| {
                    let word = memory
                        .get((index / WORD_SIZE) as usize)
                        .map_or(0, |word| word.load(Ordering::Relaxed));
                    (word as u32 >> (8 * (index % WORD_SIZE))) as u8
                })
                .collect(),
        )
    }

    /// Writes `data` at `offset`. Returns `false`, and writes nothing, if the
    /// data is not all in the buffer. Each word is changed atomically, so a
    /// byte next to it is not lost.
    pub fn write_bytes(&self, offset: u32, data: &[u8]) -> bool {
        let Ok(len) = u32::try_from(data.len()) else {
            return false;
        };
        if !self.in_bounds(offset, len) {
            return false;
        }
        let memory = self.memory();
        for (index, byte) in (offset..offset + len).zip(data.iter()) {
            let shift = 8 * (index % WORD_SIZE);
            if let Some(word) = memory.get((index / WORD_SIZE) as usize) {
                let _ = word.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |old| {
                    let cleared = (old as u32) & !(0xff << shift);
                    Some((cleared | (u32::from(*byte) << shift)) as i32)
                });
            }
        }
        true
    }

    /// `GetSpanData(offset, size)`. The C++ returns a view. Here it is a copy,
    /// and it is empty if the range is not in the buffer, as in C++.
    pub fn get_span_data(&self, data_offset: u32, data_size: u32) -> Vec<u8> {
        self.read_bytes(data_offset, data_size).unwrap_or_default()
    }

    /// `GetDataAddress(offset, size)`. Returns `None` if the range is not in
    /// the buffer. There are no pointers in safe Rust, so the address is the
    /// byte offset of the data in the buffer.
    pub fn get_data_address(&self, data_offset: u32, data_size: u32) -> Option<usize> {
        self.in_bounds(data_offset, data_size)
            .then_some(data_offset as usize)
    }

    /// `GetDataAddressAndSize(offset, size)`. Returns `None` if `offset` is past
    /// the end. Otherwise sets `data_size` to the remaining size and returns the
    /// byte offset, as the C++ returns a pointer. `data_size` is not changed
    /// when `None` is returned.
    pub fn get_data_address_and_size(
        &self,
        data_offset: u32,
        data_size: &mut u32,
    ) -> Option<usize> {
        if data_offset > self.size() {
            return None;
        }
        *data_size = self.get_remaining_size(data_offset);
        Some(data_offset as usize)
    }

    /// `GetRemainingSize(offset)`: the bytes after `offset`, or 0 if `offset` is
    /// past the end.
    pub fn get_remaining_size(&self, data_offset: u32) -> u32 {
        if data_offset > self.size() {
            return 0;
        }
        self.size() - data_offset
    }

    /// True if `offset + len` does not pass the end of the buffer, without
    /// overflow.
    fn in_bounds(&self, offset: u32, len: u32) -> bool {
        u64::from(offset) + u64::from(len) <= u64::from(self.size())
    }
}

/// `base::trace_event::MemoryAllocatorDumpGuid`. A GUID of a memory dump.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MemoryAllocatorDumpGuid(u64);

impl MemoryAllocatorDumpGuid {
    /// `MemoryAllocatorDumpGuid(uint64_t)`.
    pub fn from_u64(guid: u64) -> Self {
        Self(guid)
    }

    /// `MemoryAllocatorDumpGuid(const std::string&)`: the first 8 bytes of the
    /// SHA-256 of `guid_str`, read as a little-endian number. The hash comes
    /// from `digest`, since cryptography is not written in this crate.
    pub fn from_string(digest: &dyn Digest, guid_str: &str) -> Self {
        let hash = digest.hash(HashKind::Sha256, guid_str.as_bytes());
        let mut bytes = [0u8; 8];
        for (dst, src) in bytes.iter_mut().zip(hash.iter()) {
            *dst = *src;
        }
        Self(u64::from_le_bytes(bytes))
    }

    /// The value of the GUID.
    pub fn value(self) -> u64 {
        self.0
    }
}

/// `gpu::MakeBackingFromSharedMemory`.
pub fn make_backing_from_shared_memory(
    shared_memory_region: UnsafeSharedMemoryRegion,
    shared_memory_mapping: Box<dyn WritableSharedMemoryMapping>,
) -> Box<dyn BufferBacking> {
    Box::new(SharedMemoryBufferBacking::new(
        shared_memory_region,
        shared_memory_mapping,
    ))
}

/// `gpu::MakeBufferFromSharedMemory`.
pub fn make_buffer_from_shared_memory(
    shared_memory_region: UnsafeSharedMemoryRegion,
    shared_memory_mapping: Box<dyn WritableSharedMemoryMapping>,
) -> Rc<Buffer> {
    Rc::new(Buffer::new(make_backing_from_shared_memory(
        shared_memory_region,
        shared_memory_mapping,
    )))
}

/// `gpu::MakeMemoryBuffer`.
pub fn make_memory_buffer(size: u32, alignment: u32) -> Rc<Buffer> {
    Rc::new(Buffer::new(Box::new(MemoryBufferBacking::new(
        size, alignment,
    ))))
}

/// The next buffer ID. Starts at 1, since 0 is reserved.
static NEXT_BUFFER_ID: AtomicI32 = AtomicI32::new(0);

/// `gpu::GetNextBufferId()`. Generates a process unique buffer ID, which can
/// be used with [`get_buffer_guid_for_tracing`]. The ID is positive and not 0.
///
/// # Panics
///
/// Panics when the ID space is used up, as the C++ `CHECK_NE` does.
pub fn get_next_buffer_id() -> i32 {
    // The sequence starts at 0, and 0 is reserved, so the ID is one more.
    let next = NEXT_BUFFER_ID.fetch_add(1, Ordering::Relaxed);
    let id = next.wrapping_add(1);
    assert_ne!(id, i32::MAX, "buffer IDs are used up");
    id
}

/// `gpu::GetBufferGUIDForTracing`: the GUID of a buffer in one process, as
/// `gpu-buffer-x-process/<hex process ID>/<buffer ID>`.
pub fn get_buffer_guid_for_tracing(
    digest: &dyn Digest,
    tracing_process_id: u64,
    buffer_id: i32,
) -> MemoryAllocatorDumpGuid {
    MemoryAllocatorDumpGuid::from_string(
        digest,
        &format!("gpu-buffer-x-process/{tracing_process_id:x}/{buffer_id}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::token::Token;

    /// A mapping in memory, for tests.
    struct FakeMapping {
        guid: Token,
        size: usize,
        words: Vec<AtomicI32>,
    }

    impl WritableSharedMemoryMapping for FakeMapping {
        fn guid(&self) -> Token {
            self.guid
        }
        fn size(&self) -> usize {
            self.size
        }
        fn words(&self) -> &[AtomicI32] {
            &self.words
        }
    }

    #[test]
    fn shared_memory_handle() -> std::io::Result<()> {
        let size = 1024;
        let guid = Token { high: 7, low: 9 };
        let fd = std::fs::File::open("/dev/null")?.into();
        let region = UnsafeSharedMemoryRegion::new(fd, size, guid);
        let mapping = FakeMapping {
            guid,
            size,
            words: (0..size / 4).map(|_| AtomicI32::new(0)).collect(),
        };
        let buffer = make_buffer_from_shared_memory(region, Box::new(mapping));
        assert_eq!(buffer.backing().get_guid(), guid);
        Ok(())
    }

    #[test]
    fn memory_buffer_is_zeroed_and_sized() {
        let buffer = make_memory_buffer(10, 0);
        assert_eq!(buffer.size(), 10);
        assert_eq!(buffer.memory().len(), 3);
        assert_eq!(buffer.read_bytes(0, 10), Some(vec![0; 10]));
        assert_eq!(buffer.backing().get_guid(), Token::default());
        assert!(!buffer.backing().shared_memory_region().is_valid());
    }

    #[test]
    fn bytes_round_trip_in_little_endian_order() {
        let buffer = make_memory_buffer(8, 0);
        assert!(buffer.write_bytes(2, &[0x11, 0x22, 0x33]));
        assert_eq!(
            buffer.read_bytes(0, 8),
            Some(vec![0, 0, 0x11, 0x22, 0x33, 0, 0, 0])
        );
        assert_eq!(buffer.memory()[0].load(Ordering::Relaxed), 0x2211_0000);
        assert_eq!(buffer.memory()[1].load(Ordering::Relaxed), 0x0000_0033);
    }

    #[test]
    fn as_byte_span_copies_the_size_bytes_in_little_endian_order() {
        let buffer = make_memory_buffer(6, 0);
        assert!(buffer.write_bytes(0, &[1, 2, 3, 4, 5, 6]));
        assert_eq!(buffer.as_byte_span(), vec![1, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn out_of_bounds_access_is_refused() {
        let buffer = make_memory_buffer(8, 0);
        assert_eq!(buffer.read_bytes(6, 3), None);
        assert_eq!(buffer.read_bytes(u32::MAX, 2), None);
        assert!(!buffer.write_bytes(7, &[1, 2]));
        assert_eq!(buffer.read_bytes(0, 8), Some(vec![0; 8]));
        assert!(buffer.get_span_data(4, 5).is_empty());
        assert_eq!(buffer.get_span_data(4, 4), vec![0; 4]);
    }

    #[test]
    fn data_address_and_remaining_size() {
        let buffer = make_memory_buffer(10, 0);
        assert_eq!(buffer.get_data_address(0, 10), Some(0));
        assert_eq!(buffer.get_data_address(6, 5), None);
        assert_eq!(buffer.get_data_address(10, 0), Some(10));
        assert_eq!(buffer.get_remaining_size(4), 6);
        assert_eq!(buffer.get_remaining_size(11), 0);
        let mut size = 99;
        assert_eq!(buffer.get_data_address_and_size(11, &mut size), None);
        assert_eq!(size, 99);
        assert_eq!(buffer.get_data_address_and_size(3, &mut size), Some(3));
        assert_eq!(size, 7);
    }

    #[test]
    fn buffer_ids_are_positive_and_increase() {
        let first = get_next_buffer_id();
        let second = get_next_buffer_id();
        assert!(first > 0);
        assert!(second > first);
    }

    #[test]
    fn guid_for_tracing_hashes_its_name() {
        struct FakeDigest;
        impl Digest for FakeDigest {
            fn hash(&self, kind: HashKind, data: &[u8]) -> Vec<u8> {
                assert_eq!(kind, HashKind::Sha256);
                data.to_vec()
            }
            fn hmac(&self, _: HashKind, _: &[u8], _: &[u8]) -> Vec<u8> {
                Vec::new()
            }
            fn hkdf(&self, _: HashKind, _: &[u8], _: &[u8], _: &[u8], _: usize) -> Vec<u8> {
                Vec::new()
            }
        }
        let name = "gpu-buffer-x-process/1f/3";
        let expected = MemoryAllocatorDumpGuid::from_string(&FakeDigest, name);
        assert_eq!(get_buffer_guid_for_tracing(&FakeDigest, 0x1f, 3), expected);
        assert_eq!(MemoryAllocatorDumpGuid::from_u64(5).value(), 5);
    }
}
