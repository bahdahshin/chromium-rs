// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/crash/core/app/shared_memory_user_stream_data_source.h` and `.cc`.
//!
//! The data source gives the minidump the user stream of a shared memory region
//! at the time of the crash. Crashpad's `UserStreamDataSource`,
//! `MinidumpUserExtensionStreamDataSource`, `ProcessSnapshot` and the mapping of
//! `base::ReadOnlySharedMemoryMapping` are third-party or platform types, so
//! they are traits here, which the embedder supplies.

use chromium_base::shared_memory::UnsafeSharedMemoryRegion;

use crate::shared_memory_user_stream_reader::extract_shared_memory_user_stream_data;

/// `crashpad::ProcessSnapshot`. Only passed through, so it has no methods here.
pub trait ProcessSnapshot {}

/// `crashpad::MinidumpUserExtensionStreamDataSource::Delegate`.
pub trait ExtensionStreamDataSourceDelegate {
    /// Receives the stream data. Returns true if it was accepted.
    fn extension_stream_data_source_read(&mut self, data: &[u8]) -> bool;
}

/// `crashpad::MinidumpUserExtensionStreamDataSource`: a user stream for the
/// minidump.
pub trait MinidumpUserExtensionStreamDataSource {
    fn stream_type(&self) -> u32;
    fn stream_data_size(&self) -> usize;
    fn read_stream_data(&self, delegate: &mut dyn ExtensionStreamDataSourceDelegate) -> bool;
}

/// `crashpad::UserStreamDataSource`.
pub trait UserStreamDataSource {
    /// Returns the stream for the minidump, or None if there is none.
    fn produce_stream_data(
        &self,
        process_snapshot: Option<&dyn ProcessSnapshot>,
    ) -> Option<Box<dyn MinidumpUserExtensionStreamDataSource>>;
}

/// `crashpad::UserStreamDataSources`.
pub type UserStreamDataSources = Vec<Box<dyn UserStreamDataSource>>;

/// A mapping of shared memory: `base::ReadOnlySharedMemoryMapping`.
pub trait SharedMemoryMapping {
    fn is_valid(&self) -> bool;
    /// The bytes of the mapping. The mapping is shared, so another process may
    /// change them.
    fn as_bytes(&self) -> &[u8];
}

/// Maps a shared memory region (`base::ReadOnlySharedMemoryRegion::Map()`).
pub trait SharedMemoryMapper {
    /// Returns the mapping, or None if the region cannot be mapped.
    fn map(&self, region: &UnsafeSharedMemoryRegion) -> Option<Box<dyn SharedMemoryMapping>>;
}

/// A stream whose payload was copied out of a shared memory region.
struct VectorExtensionStreamDataSource {
    stream_type: u32,
    data: Vec<u8>,
}

impl MinidumpUserExtensionStreamDataSource for VectorExtensionStreamDataSource {
    fn stream_type(&self) -> u32 {
        self.stream_type
    }

    fn stream_data_size(&self) -> usize {
        self.data.len()
    }

    fn read_stream_data(&self, delegate: &mut dyn ExtensionStreamDataSourceDelegate) -> bool {
        delegate.extension_stream_data_source_read(&self.data)
    }
}

/// A `UserStreamDataSource` that extracts the stream of a shared memory mapping
/// in the `SharedMemoryUserStream` layout.
pub struct SharedMemoryUserStreamDataSource {
    mapping: Box<dyn SharedMemoryMapping>,
}

impl SharedMemoryUserStreamDataSource {
    /// `mapping` must hold a `SharedMemoryUserStream`. It may be invalid, and then
    /// there is no stream.
    pub fn new(mapping: Box<dyn SharedMemoryMapping>) -> Self {
        Self { mapping }
    }
}

impl UserStreamDataSource for SharedMemoryUserStreamDataSource {
    /// Reads the active snapshot of the mapping at the time of the crash. Returns
    /// None if the mapping is invalid, corrupt, or has no active data.
    fn produce_stream_data(
        &self,
        _process_snapshot: Option<&dyn ProcessSnapshot>,
    ) -> Option<Box<dyn MinidumpUserExtensionStreamDataSource>> {
        if !self.mapping.is_valid() {
            return None;
        }
        let stream_data = extract_shared_memory_user_stream_data(self.mapping.as_bytes())?;
        Some(Box::new(VectorExtensionStreamDataSource {
            stream_type: stream_data.user_stream_type,
            data: stream_data.payload,
        }))
    }
}

/// Returns a data source for each region that can be mapped. Regions that cannot
/// be mapped are skipped.
pub fn create_shared_memory_user_stream_data_sources(
    regions: Vec<UnsafeSharedMemoryRegion>,
    mapper: &dyn SharedMemoryMapper,
) -> UserStreamDataSources {
    let mut sources: UserStreamDataSources = Vec::new();
    for region in &regions {
        if let Some(mapping) = mapper.map(region) {
            if mapping.is_valid() {
                sources.push(Box::new(SharedMemoryUserStreamDataSource::new(mapping)));
            }
        }
    }
    sources
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared_memory_user_stream::{USER_STREAM_MAGIC, USER_STREAM_VERSION};
    use std::os::fd::OwnedFd;

    /// The mapping is a copy of the bytes, held in memory.
    struct FakeMapping {
        valid: bool,
        bytes: Vec<u8>,
    }

    impl SharedMemoryMapping for FakeMapping {
        fn is_valid(&self) -> bool {
            self.valid
        }

        fn as_bytes(&self) -> &[u8] {
            &self.bytes
        }
    }

    /// Maps every region that is valid to 64 zero bytes.
    struct ZeroMapper;

    impl SharedMemoryMapper for ZeroMapper {
        fn map(&self, region: &UnsafeSharedMemoryRegion) -> Option<Box<dyn SharedMemoryMapping>> {
            if !region.is_valid() {
                return None;
            }
            Some(Box::new(FakeMapping {
                valid: true,
                bytes: vec![0; 64],
            }))
        }
    }

    #[derive(Default)]
    struct FakeDelegate {
        data: Vec<u8>,
    }

    impl ExtensionStreamDataSourceDelegate for FakeDelegate {
        fn extension_stream_data_source_read(&mut self, data: &[u8]) -> bool {
            self.data = data.to_vec();
            true
        }
    }

    fn write_u32(bytes: &mut [u8], offset: usize, value: u32) {
        if let Some(field) = bytes.get_mut(offset..offset + 4) {
            field.copy_from_slice(&value.to_ne_bytes());
        }
    }

    /// Builds the layout that the writer makes: the header, then a slot header at
    /// offset 16 with the payload after it.
    fn stream_buffer(payload: &[u8], user_stream_type: u32, capacity: usize) -> Vec<u8> {
        let mut buffer = vec![0u8; 16 + 8 + capacity];
        write_u32(&mut buffer, 0, USER_STREAM_MAGIC);
        write_u32(&mut buffer, 4, USER_STREAM_VERSION);
        write_u32(&mut buffer, 8, user_stream_type);
        write_u32(&mut buffer, 12, 16);
        write_u32(&mut buffer, 16, 2);
        write_u32(&mut buffer, 20, payload.len() as u32);
        if let Some(target) = buffer.get_mut(24..24 + payload.len()) {
            target.copy_from_slice(payload);
        }
        buffer
    }

    fn pipe_region(size: usize) -> UnsafeSharedMemoryRegion {
        let (_reader, writer) = std::io::pipe().expect("pipe");
        let owned: OwnedFd = writer.into();
        UnsafeSharedMemoryRegion::new(owned, size, chromium_base::token::Token { high: 1, low: 1 })
    }

    #[test]
    fn produces_stream_from_buffer() {
        let payload = b"Crashpad Shared Memory Stream Payload";
        let mapping = FakeMapping {
            valid: true,
            bytes: stream_buffer(payload, 0x1234, 128),
        };
        let source = SharedMemoryUserStreamDataSource::new(Box::new(mapping));
        let data_source = source.produce_stream_data(None);
        let Some(data_source) = data_source else {
            panic!("expected a stream");
        };
        assert_eq!(data_source.stream_type(), 0x1234);
        assert_eq!(data_source.stream_data_size(), payload.len());
        let mut delegate = FakeDelegate::default();
        assert!(data_source.read_stream_data(&mut delegate));
        assert_eq!(delegate.data, payload.to_vec());
    }

    #[test]
    fn rejects_invalid_mapping() {
        let mapping = FakeMapping {
            valid: false,
            bytes: Vec::new(),
        };
        let source = SharedMemoryUserStreamDataSource::new(Box::new(mapping));
        assert!(source.produce_stream_data(None).is_none());
    }

    #[test]
    fn rejects_invalid_stream_data() {
        // A zeroed mapping has no magic, so it holds no stream.
        let mapping = FakeMapping {
            valid: true,
            bytes: vec![0; 64],
        };
        let source = SharedMemoryUserStreamDataSource::new(Box::new(mapping));
        assert!(source.produce_stream_data(None).is_none());
    }

    #[test]
    fn creates_data_sources_from_regions() {
        let regions = vec![UnsafeSharedMemoryRegion::default(), pipe_region(64)];
        let sources = create_shared_memory_user_stream_data_sources(regions, &ZeroMapper);
        assert_eq!(sources.len(), 1);
    }
}
