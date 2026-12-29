// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `tracing::ChromeBaseSharedMemory`: the shared memory of the perfetto
//! producer, kept as a `base::UnsafeSharedMemoryRegion` with its mapping.
//!
//! Creating and mapping the memory are system calls, and mapping needs unsafe
//! code, which this crate does not use. The caller supplies them with
//! [`SharedMemoryMapper`]. The rest of the logic is here.
//!
//! The C++ class derives from perfetto's `SharedMemory` and `SharedMemory::Factory`.
//! Perfetto is not ported, so the factory is [`Factory`], and `start` and `size`
//! are methods.

use std::marker::PhantomData;

use chromium_base::shared_memory::UnsafeSharedMemoryRegion;

/// A mapping of a shared memory region: `base::WritableSharedMemoryMapping`.
pub trait SharedMemoryMapping {
    /// `IsValid`.
    fn is_valid(&self) -> bool;
    /// `data()`, with the length of the mapping. Empty if it is not valid.
    fn data(&self) -> &[u8];
}

/// The system calls for shared memory.
pub trait SharedMemoryMapper {
    type Mapping: SharedMemoryMapping;

    /// `base::UnsafeSharedMemoryRegion::Create(size)`.
    fn create_region(size: usize) -> UnsafeSharedMemoryRegion;
    /// `region.Map()`.
    fn map(region: &UnsafeSharedMemoryRegion) -> Self::Mapping;
}

/// `tracing::ChromeBaseSharedMemory`.
pub struct ChromeBaseSharedMemory<M: SharedMemoryMapper> {
    region: UnsafeSharedMemoryRegion,
    mapping: M::Mapping,
}

impl<M: SharedMemoryMapper> ChromeBaseSharedMemory<M> {
    /// `ChromeBaseSharedMemory::ChromeBaseSharedMemory(size)`: creates the
    /// memory and maps it.
    pub fn new(size: usize) -> Self {
        let region = M::create_region(size);
        // The C++ code uses DCHECK here, as creation failures are handled by the
        // producer.
        debug_assert!(region.is_valid());
        let mapping = M::map(&region);
        debug_assert!(mapping.is_valid());
        Self { region, mapping }
    }

    /// `ChromeBaseSharedMemory::ChromeBaseSharedMemory(region)`: maps a region
    /// that was received from another process.
    pub fn from_region(region: UnsafeSharedMemoryRegion) -> Self {
        let mapping = M::map(&region);
        debug_assert!(mapping.is_valid());
        Self { region, mapping }
    }

    /// `ChromeBaseSharedMemory::CloneRegion`: another handle to the same memory,
    /// for sending to other processes.
    pub fn clone_region(&self) -> UnsafeSharedMemoryRegion {
        self.region.duplicate()
    }

    /// `ChromeBaseSharedMemory::region`.
    pub fn region(&self) -> &UnsafeSharedMemoryRegion {
        &self.region
    }

    /// `ChromeBaseSharedMemory::start`: the mapped memory.
    pub fn start(&self) -> &[u8] {
        self.mapping.data()
    }

    /// `ChromeBaseSharedMemory::size`: the size of the region.
    pub fn size(&self) -> usize {
        self.region.size()
    }
}

/// `ChromeBaseSharedMemory::Factory`.
pub struct Factory<M: SharedMemoryMapper>(PhantomData<M>);

impl<M: SharedMemoryMapper> Default for Factory<M> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

impl<M: SharedMemoryMapper> Factory<M> {
    /// `Factory::CreateSharedMemory`.
    pub fn create_shared_memory(&self, size: usize) -> ChromeBaseSharedMemory<M> {
        ChromeBaseSharedMemory::new(size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::fs::File;
    use std::os::fd::OwnedFd;

    use chromium_base::token::Token;

    /// The mapping of the tests. It holds its bytes, so no memory is mapped.
    struct VecMapping(Vec<u8>);

    impl SharedMemoryMapping for VecMapping {
        fn is_valid(&self) -> bool {
            true
        }
        fn data(&self) -> &[u8] {
            &self.0
        }
    }

    /// The system calls of the tests. Regions have a descriptor, but no data is
    /// written through it.
    struct FakeMapper;

    impl SharedMemoryMapper for FakeMapper {
        type Mapping = VecMapping;

        fn create_region(size: usize) -> UnsafeSharedMemoryRegion {
            let Ok(file) = File::open("/dev/null") else {
                panic!("/dev/null should open");
            };
            UnsafeSharedMemoryRegion::new(OwnedFd::from(file), size, Token::default())
        }

        fn map(region: &UnsafeSharedMemoryRegion) -> VecMapping {
            VecMapping(vec![0; region.size()])
        }
    }

    #[test]
    fn new_creates_and_maps_the_region() {
        let shared_memory = ChromeBaseSharedMemory::<FakeMapper>::new(16);
        assert!(shared_memory.region().is_valid());
        assert_eq!(shared_memory.size(), 16);
        assert_eq!(shared_memory.start().len(), 16);
    }

    #[test]
    fn from_region_maps_the_received_region() {
        let region = FakeMapper::create_region(8);
        let shared_memory = ChromeBaseSharedMemory::<FakeMapper>::from_region(region);
        assert_eq!(shared_memory.size(), 8);
        assert_eq!(shared_memory.start().len(), 8);
    }

    #[test]
    fn clone_region_is_another_handle_to_the_same_memory() {
        let shared_memory = ChromeBaseSharedMemory::<FakeMapper>::new(32);
        let clone = shared_memory.clone_region();
        assert!(clone.is_valid());
        assert_eq!(clone.size(), 32);
    }

    #[test]
    fn factory_creates_shared_memory_of_the_size() {
        let factory = Factory::<FakeMapper>::default();
        assert_eq!(factory.create_shared_memory(4).size(), 4);
    }
}
