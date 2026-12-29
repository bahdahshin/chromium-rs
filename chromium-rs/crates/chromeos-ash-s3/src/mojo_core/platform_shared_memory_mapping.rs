// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/core/platform_shared_memory_mapping.h`
//! and `.cc`.
//!
//! The C++ class maps a `base::subtle::PlatformSharedMemoryRegion` in one of
//! three modes (read-only, writable and unsafe). The operating system calls
//! that deserialize, map and serialize a region are not in this crate. The
//! caller supplies them with [`PlatformSharedMemoryRegionOps`], and the logic
//! around them is ported here.

/// `PlatformSharedMemoryRegion::Mode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegionMode {
    /// `kReadOnly`.
    ReadOnly,
    /// `kUnsafe`.
    Unsafe,
    /// `kWritable`.
    Writable,
}

/// A mapping of a shared memory region, as `base::ReadOnlySharedMemoryMapping`
/// and `base::WritableSharedMemoryMapping` are. Its memory is owned by the
/// implementation, which must keep `data()` as long as the mapping lives.
pub trait SharedMemoryMapping {
    /// `IsValid()`.
    fn is_valid(&self) -> bool;

    /// `size()`: the length of the mapping in bytes.
    fn size(&self) -> usize;

    /// `data()`: the mapped bytes. Its length is [`SharedMemoryMapping::size`].
    fn data(&self) -> &[u8];
}

/// The calls on `base`'s region types that the mapping needs, which the caller
/// supplies. Each `map_*` call deserializes the region, maps `length` bytes at
/// `offset`, and serializes the region again, so the returned region holds
/// its handle, as in the C++ `TakeHandleForSerialization`.
pub trait PlatformSharedMemoryRegionOps {
    /// `base::subtle::PlatformSharedMemoryRegion`.
    type Region;
    /// The mapping of a read-only region.
    type ReadOnlyMapping: SharedMemoryMapping;
    /// The mapping of a writable region, which an unsafe region also gives.
    type WritableMapping: SharedMemoryMapping;

    /// `region->GetMode()`.
    fn mode(&self, region: &Self::Region) -> RegionMode;

    /// Maps the region as a `ReadOnlySharedMemoryRegion`.
    fn map_read_only(
        &self,
        region: Self::Region,
        offset: usize,
        length: usize,
    ) -> (Self::Region, Self::ReadOnlyMapping);

    /// Maps the region as an `UnsafeSharedMemoryRegion`. The mapping is
    /// writable.
    fn map_unsafe(
        &self,
        region: Self::Region,
        offset: usize,
        length: usize,
    ) -> (Self::Region, Self::WritableMapping);

    /// Maps the region as a `WritableSharedMemoryRegion`.
    fn map_writable(
        &self,
        region: Self::Region,
        offset: usize,
        length: usize,
    ) -> (Self::Region, Self::WritableMapping);
}

/// `mojo_legacy::core::PlatformSharedMemoryMapping`: the variant of the C++
/// class, which is either empty (`std::monostate`), a read-only mapping, or a
/// writable mapping.
#[derive(Debug)]
pub enum PlatformSharedMemoryMapping<R, W> {
    /// `std::monostate`: nothing is mapped.
    Empty,
    /// `base::ReadOnlySharedMemoryMapping`.
    ReadOnly(R),
    /// `base::WritableSharedMemoryMapping`.
    Writable(W),
}

impl<R: SharedMemoryMapping, W: SharedMemoryMapping> PlatformSharedMemoryMapping<R, W> {
    /// The constructor: maps `length` bytes at `offset` of `region`. Returns
    /// the region as it is serialized again, and the mapping.
    ///
    /// The C++ constructor writes the region back through its pointer. Here
    /// the region is passed in and returned.
    pub fn new<O>(ops: &O, region: O::Region, offset: usize, length: usize) -> (O::Region, Self)
    where
        O: PlatformSharedMemoryRegionOps<ReadOnlyMapping = R, WritableMapping = W>,
    {
        match ops.mode(&region) {
            RegionMode::ReadOnly => {
                let (region, mapping) = ops.map_read_only(region, offset, length);
                (region, PlatformSharedMemoryMapping::ReadOnly(mapping))
            }
            RegionMode::Unsafe => {
                let (region, mapping) = ops.map_unsafe(region, offset, length);
                (region, PlatformSharedMemoryMapping::Writable(mapping))
            }
            RegionMode::Writable => {
                let (region, mapping) = ops.map_writable(region, offset, length);
                (region, PlatformSharedMemoryMapping::Writable(mapping))
            }
        }
    }

    /// `IsValid()`. An empty mapping is not valid.
    pub fn is_valid(&self) -> bool {
        match self {
            PlatformSharedMemoryMapping::Empty => false,
            PlatformSharedMemoryMapping::ReadOnly(mapping) => mapping.is_valid(),
            PlatformSharedMemoryMapping::Writable(mapping) => mapping.is_valid(),
        }
    }

    /// `GetBase()`: the mapped bytes. An empty mapping has no bytes, where the
    /// C++ gives `nullptr`.
    pub fn get_base(&self) -> &[u8] {
        match self {
            PlatformSharedMemoryMapping::Empty => &[],
            PlatformSharedMemoryMapping::ReadOnly(mapping) => mapping.data(),
            PlatformSharedMemoryMapping::Writable(mapping) => mapping.data(),
        }
    }

    /// `GetLength()`: the length of the mapping. An empty mapping has length 0.
    pub fn get_length(&self) -> usize {
        match self {
            PlatformSharedMemoryMapping::Empty => 0,
            PlatformSharedMemoryMapping::ReadOnly(mapping) => mapping.size(),
            PlatformSharedMemoryMapping::Writable(mapping) => mapping.size(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A region that is a list of bytes, and a mapping that is a copy of part
    /// of it.
    #[derive(Debug, Clone, PartialEq, Eq)]
    struct FakeRegion {
        mode: RegionMode,
        bytes: Vec<u8>,
    }

    #[derive(Debug)]
    struct FakeMapping {
        valid: bool,
        data: Vec<u8>,
    }

    impl SharedMemoryMapping for FakeMapping {
        fn is_valid(&self) -> bool {
            self.valid
        }
        fn size(&self) -> usize {
            self.data.len()
        }
        fn data(&self) -> &[u8] {
            &self.data
        }
    }

    struct FakeOps;

    impl FakeOps {
        fn map(region: FakeRegion, offset: usize, length: usize) -> (FakeRegion, FakeMapping) {
            let data = region
                .bytes
                .get(offset..offset.saturating_add(length))
                .map(<[u8]>::to_vec)
                .unwrap_or_default();
            let valid = !data.is_empty();
            (region, FakeMapping { valid, data })
        }
    }

    impl PlatformSharedMemoryRegionOps for FakeOps {
        type Region = FakeRegion;
        type ReadOnlyMapping = FakeMapping;
        type WritableMapping = FakeMapping;

        fn mode(&self, region: &FakeRegion) -> RegionMode {
            region.mode
        }
        fn map_read_only(
            &self,
            region: FakeRegion,
            offset: usize,
            length: usize,
        ) -> (FakeRegion, FakeMapping) {
            Self::map(region, offset, length)
        }
        fn map_unsafe(
            &self,
            region: FakeRegion,
            offset: usize,
            length: usize,
        ) -> (FakeRegion, FakeMapping) {
            Self::map(region, offset, length)
        }
        fn map_writable(
            &self,
            region: FakeRegion,
            offset: usize,
            length: usize,
        ) -> (FakeRegion, FakeMapping) {
            Self::map(region, offset, length)
        }
    }

    fn fake_region(mode: RegionMode) -> FakeRegion {
        FakeRegion {
            mode,
            bytes: vec![1, 2, 3, 4],
        }
    }

    #[test]
    fn each_mode_gives_its_variant() {
        let (returned, mapping) =
            PlatformSharedMemoryMapping::new(&FakeOps, fake_region(RegionMode::ReadOnly), 1, 2);
        assert_eq!(returned, fake_region(RegionMode::ReadOnly));
        assert!(matches!(mapping, PlatformSharedMemoryMapping::ReadOnly(_)));
        assert!(mapping.is_valid());
        assert_eq!(mapping.get_base(), &[2, 3]);
        assert_eq!(mapping.get_length(), 2);

        let (_, mapping) =
            PlatformSharedMemoryMapping::new(&FakeOps, fake_region(RegionMode::Unsafe), 0, 4);
        assert!(matches!(mapping, PlatformSharedMemoryMapping::Writable(_)));
        assert_eq!(mapping.get_length(), 4);

        let (_, mapping) =
            PlatformSharedMemoryMapping::new(&FakeOps, fake_region(RegionMode::Writable), 3, 1);
        assert!(matches!(mapping, PlatformSharedMemoryMapping::Writable(_)));
        assert_eq!(mapping.get_base(), &[4]);
    }

    #[test]
    fn invalid_mapping_is_reported() {
        let (_, mapping) =
            PlatformSharedMemoryMapping::new(&FakeOps, fake_region(RegionMode::ReadOnly), 9, 1);
        assert!(!mapping.is_valid());
        assert!(mapping.get_base().is_empty());
        assert_eq!(mapping.get_length(), 0);
    }

    #[test]
    fn empty_mapping_has_no_bytes() {
        let mapping: PlatformSharedMemoryMapping<FakeMapping, FakeMapping> =
            PlatformSharedMemoryMapping::Empty;
        assert!(!mapping.is_valid());
        assert!(mapping.get_base().is_empty());
        assert_eq!(mapping.get_length(), 0);
    }
}
