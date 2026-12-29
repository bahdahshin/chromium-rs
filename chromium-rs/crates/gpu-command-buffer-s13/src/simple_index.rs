// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the data types of `net/disk_cache/simple/simple_index.h` and of
//! their functions in `simple_index.cc`: `EntryMetadata`, the entry set, and
//! the enums of the index. The `SimpleIndex` class itself is not ported. Its
//! implementation is in no slice, and the index file needs only these types.

use std::collections::hash_map::Entry;
use std::collections::HashMap;

use chromium_base::pickle::{Pickle, PickleIterator};
use chromium_base::time::{Time, TimeDelta};
use net_base_s4::cache_type::CacheType;

/// `EntryMetadata::kOnDiskSizeBytes`: the size of one entry's metadata in the
/// index file, not counting the 8-byte hash key.
pub const ENTRY_METADATA_ON_DISK_SIZE_BYTES: usize = 16;

/// `SimpleIndex::IndexInitMethod`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndexInitMethod {
    InitializeMethodRecovered = 0,
    InitializeMethodLoaded = 1,
    InitializeMethodNewCache = 2,
    /// `INITIALIZE_METHOD_MAX`. The index has no method yet.
    InitializeMethodMax = 3,
}

/// `SimpleIndex::IndexWriteToDiskReason`, which is a `uint32_t` on disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndexWriteToDiskReason {
    Shutdown = 0,
    StartupMerge = 1,
    Idle = 2,
    AndroidStopped = 3,
    /// `INDEX_WRITE_REASON_MAX`.
    Max = 4,
}

impl IndexWriteToDiskReason {
    /// The reason with the value `raw`. A value that is not a reason becomes
    /// `Max`, which the index file check rejects.
    pub fn from_raw(raw: u32) -> Self {
        match raw {
            0 => Self::Shutdown,
            1 => Self::StartupMerge,
            2 => Self::Idle,
            3 => Self::AndroidStopped,
            _ => Self::Max,
        }
    }
}

/// `SimpleIndex::EntrySet`: the metadata of each entry, by hash key.
/// (`absl::flat_hash_map` in C++.)
pub type EntrySet = HashMap<u64, EntryMetadata>;

/// `SimpleIndex::InsertInEntrySet`: adds an entry unless the key is already in
/// the set. Returns true if it was added.
pub fn insert_in_entry_set(
    entry_hash: u64,
    entry_metadata: EntryMetadata,
    entry_set: &mut EntrySet,
) -> bool {
    match entry_set.entry(entry_hash) {
        Entry::Vacant(vacant) => {
            vacant.insert(entry_metadata);
            true
        }
        Entry::Occupied(_) => false,
    }
}

/// `EntryMetadata`. The C++ union of the last used time and the trailer prefetch
/// size is one `u32` here: the index stores the prefetch size for APP_CACHE and
/// the time for the other cache types.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EntryMetadata {
    /// `last_used_time_seconds_since_epoch_` or `trailer_prefetch_size_`.
    last_used_time_or_trailer_prefetch_size: u32,
    /// `entry_size_256b_chunks_`: a 30-bit field.
    entry_size_256b_chunks: u32,
    /// `in_memory_data_`: a 2-bit field.
    in_memory_data: u8,
}

/// `PackEntrySizeAndInMemoryData`: the disk format of the size and the memory
/// data.
fn pack_entry_size_and_in_memory_data(entry_size_256b_chunks: u32, in_memory_data: u8) -> u64 {
    (u64::from(entry_size_256b_chunks) << 8) | u64::from(in_memory_data)
}

impl EntryMetadata {
    /// `EntryMetadata(base::Time last_used_time, entry_size)`.
    ///
    /// # Panics
    ///
    /// Panics if `entry_size` is too large, as the C++ `CHECK` does.
    pub fn with_last_used_time(last_used_time: Time, entry_size: u64) -> Self {
        let mut metadata = Self::default();
        assert!(
            metadata.set_entry_size(entry_size),
            "Failed to create EntryMetadata due to too large entry_size: {entry_size}"
        );
        metadata.set_last_used_time(last_used_time);
        metadata
    }

    /// `EntryMetadata(uint32_t trailer_prefetch_size, entry_size)`.
    ///
    /// # Panics
    ///
    /// Panics if `entry_size` is too large, as the C++ `CHECK` does.
    pub fn with_trailer_prefetch_size(trailer_prefetch_size: u32, entry_size: u64) -> Self {
        let mut metadata = Self::default();
        assert!(
            metadata.set_entry_size(entry_size),
            "Failed to create EntryMetadata due to too large entry_size: {entry_size}"
        );
        metadata.set_trailer_prefetch_size(trailer_prefetch_size);
        metadata
    }

    /// `GetLastUsedTime`. The null time stays null.
    pub fn get_last_used_time(&self) -> Time {
        if self.last_used_time_or_trailer_prefetch_size == 0 {
            return Time::default();
        }
        Time::UNIX_EPOCH
            + TimeDelta::from_secs(i64::from(self.last_used_time_or_trailer_prefetch_size))
    }

    /// `SetLastUsedTime`. A null time stays 0. A time that is not null but
    /// rounds to 0 seconds is stored as 1 second. A time that does not fit is
    /// saturated.
    pub fn set_last_used_time(&mut self, last_used_time: Time) {
        if last_used_time.is_null() {
            self.last_used_time_or_trailer_prefetch_size = 0;
            return;
        }
        let seconds = (last_used_time - Time::UNIX_EPOCH).in_secs();
        let saturated = u32::try_from(seconds.clamp(0, i64::from(u32::MAX))).unwrap_or(0);
        self.last_used_time_or_trailer_prefetch_size = if saturated == 0 { 1 } else { saturated };
    }

    /// `GetTrailerPrefetchSize`.
    pub fn get_trailer_prefetch_size(&self) -> u32 {
        self.last_used_time_or_trailer_prefetch_size
    }

    /// `SetTrailerPrefetchSize`. A size of 0 changes nothing.
    pub fn set_trailer_prefetch_size(&mut self, size: u32) {
        if size == 0 {
            return;
        }
        self.last_used_time_or_trailer_prefetch_size = size;
    }

    /// `RawTimeForSorting`.
    pub fn raw_time_for_sorting(&self) -> u32 {
        self.last_used_time_or_trailer_prefetch_size
    }

    /// `GetEntrySize`: the size in bytes, as a multiple of 256.
    pub fn get_entry_size(&self) -> u64 {
        u64::from(self.entry_size_256b_chunks) << 8
    }

    /// `SetEntrySize`. Returns false if the size does not fit in 30 bits of
    /// 256-byte blocks. The rounding wraps around for sizes near `u64::MAX`, as
    /// the C++ unsigned addition does.
    pub fn set_entry_size(&mut self, entry_size: u64) -> bool {
        let rounded_chunk = entry_size.wrapping_add(255) >> 8;
        if rounded_chunk >> 30 != 0 {
            return false;
        }
        // The value fits in 30 bits, as checked above.
        self.entry_size_256b_chunks = rounded_chunk as u32;
        true
    }

    /// `GetInMemoryData`.
    pub fn get_in_memory_data(&self) -> u8 {
        self.in_memory_data
    }

    /// `SetInMemoryData`.
    ///
    /// # Panics
    ///
    /// Panics if `val` is more than 3, as the C++ `CHECK_LE` does.
    pub fn set_in_memory_data(&mut self, val: u8) {
        assert!(val <= 3, "in-memory data has 2 bits: {val}");
        self.in_memory_data = val;
    }

    /// `Serialize`: 8 bytes for the time, or the trailer prefetch size for
    /// APP_CACHE, then 8 bytes for the packed size and memory data.
    pub fn serialize(&self, cache_type: CacheType, pickle: &mut Pickle) {
        let packed_entry_info =
            pack_entry_size_and_in_memory_data(self.entry_size_256b_chunks, self.in_memory_data);
        if cache_type == CacheType::AppCache {
            pickle.write_i64(i64::from(self.last_used_time_or_trailer_prefetch_size));
        } else {
            pickle.write_i64(self.get_last_used_time().since_origin().in_micros());
        }
        pickle.write_u64(packed_entry_info);
    }

    /// `Deserialize`. Returns false if the data is too short, or if the entry
    /// size does not fit in 38 bits. On failure `self` may be partly changed,
    /// as in C++.
    pub fn deserialize(
        &mut self,
        cache_type: CacheType,
        it: &mut PickleIterator<'_>,
        app_cache_has_trailer_prefetch_size: bool,
    ) -> bool {
        let Some(time_or_prefetch_size) = it.read_i64() else {
            return false;
        };
        let Some(tmp_entry_size) = it.read_u64() else {
            return false;
        };
        // The entry size must fit within 38 bits.
        if tmp_entry_size >> 38 != 0 {
            return false;
        }

        if cache_type == CacheType::AppCache {
            if app_cache_has_trailer_prefetch_size {
                // A value that does not fit in 32 bits is ignored.
                if let Ok(trailer_prefetch_size) = u32::try_from(time_or_prefetch_size) {
                    self.set_trailer_prefetch_size(trailer_prefetch_size);
                }
            }
        } else {
            self.set_last_used_time(Time::from_origin(TimeDelta::from_micros(
                time_or_prefetch_size,
            )));
        }

        // The size was checked to fit in 38 bits, so the 30-bit field gets the
        // whole value.
        self.entry_size_256b_chunks = (tmp_entry_size >> 8) as u32;
        self.set_in_memory_data((tmp_entry_size & 0x03) as u8);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::{Clock, TestClock};

    /// `EntryMetadataTest`-like checks of the setters, from `simple_index.cc`.
    #[test]
    fn last_used_time_round_trip_and_nullity() {
        let mut metadata = EntryMetadata::default();
        assert!(metadata.get_last_used_time().is_null());
        let now = TestClock::default().now();
        metadata.set_last_used_time(now);
        assert_eq!(now.to_time_t(), metadata.get_last_used_time().to_time_t());
        metadata.set_last_used_time(Time::default());
        assert!(metadata.get_last_used_time().is_null());
    }

    /// `SetLastUsedTime` stores 1 for a time that rounds to 0 seconds after the
    /// epoch, so that the time is not null.
    #[test]
    fn last_used_time_at_epoch_is_not_null() {
        let mut metadata = EntryMetadata::default();
        metadata.set_last_used_time(Time::UNIX_EPOCH);
        assert_eq!(1, metadata.raw_time_for_sorting());
        assert!(!metadata.get_last_used_time().is_null());
    }

    /// A time before the Unix epoch saturates to 0, then becomes 1.
    #[test]
    fn last_used_time_before_epoch_saturates() {
        let mut metadata = EntryMetadata::default();
        metadata.set_last_used_time(Time::UNIX_EPOCH - TimeDelta::from_secs(100));
        assert_eq!(1, metadata.raw_time_for_sorting());
    }

    /// A time after 2106 saturates to `u32::MAX`.
    #[test]
    fn last_used_time_saturates_high() {
        let mut metadata = EntryMetadata::default();
        metadata.set_last_used_time(Time::UNIX_EPOCH + TimeDelta::from_secs(i64::MAX / 4));
        assert_eq!(u32::MAX, metadata.raw_time_for_sorting());
    }

    #[test]
    fn trailer_prefetch_size_zero_is_ignored() {
        let mut metadata = EntryMetadata::default();
        metadata.set_trailer_prefetch_size(123);
        metadata.set_trailer_prefetch_size(0);
        assert_eq!(123, metadata.get_trailer_prefetch_size());
    }

    /// The entry size is rounded up to 256 bytes, and must fit in 30 bits.
    #[test]
    fn entry_size_rounds_up_and_has_a_limit() {
        let mut metadata = EntryMetadata::default();
        assert!(metadata.set_entry_size(1));
        assert_eq!(256, metadata.get_entry_size());
        assert!(metadata.set_entry_size(256));
        assert_eq!(256, metadata.get_entry_size());
        assert!(metadata.set_entry_size(257));
        assert_eq!(512, metadata.get_entry_size());
        // The largest size is 30 bits of 256-byte blocks.
        assert!(metadata.set_entry_size((1 << 38) - 256));
        assert_eq!((1 << 38) - 256, metadata.get_entry_size());
        assert!(!metadata.set_entry_size(1 << 38));
        // The failed set keeps the last value.
        assert_eq!((1 << 38) - 256, metadata.get_entry_size());
    }

    /// The rounding wraps as the unsigned C++ addition does: a size near
    /// `u64::MAX` gets the size 0, and is accepted.
    #[test]
    fn entry_size_rounding_wraps_like_cpp() {
        let mut metadata = EntryMetadata::default();
        assert!(metadata.set_entry_size(u64::MAX));
        assert_eq!(0, metadata.get_entry_size());
    }

    #[test]
    fn in_memory_data_round_trip() {
        let mut metadata = EntryMetadata::default();
        for val in 0..=3 {
            metadata.set_in_memory_data(val);
            assert_eq!(val, metadata.get_in_memory_data());
        }
    }

    #[test]
    #[should_panic(expected = "in-memory data has 2 bits")]
    fn in_memory_data_over_three_panics() {
        EntryMetadata::default().set_in_memory_data(4);
    }

    #[test]
    fn insert_in_entry_set_keeps_the_first_value() {
        let mut set = EntrySet::new();
        assert!(insert_in_entry_set(
            11,
            EntryMetadata::with_trailer_prefetch_size(5, 0),
            &mut set
        ));
        assert!(!insert_in_entry_set(
            11,
            EntryMetadata::with_trailer_prefetch_size(9, 0),
            &mut set
        ));
        assert_eq!(5, set[&11].get_trailer_prefetch_size());
        assert_eq!(1, set.len());
    }

    /// `Serialize` and `Deserialize` of a non-APP_CACHE entry, with the time and
    /// the memory data.
    #[test]
    fn serialize_round_trip_disk_cache() {
        let now = TestClock::default().now();
        let mut metadata = EntryMetadata::with_last_used_time(now, 5000);
        metadata.set_in_memory_data(2);
        let mut pickle = Pickle::new();
        metadata.serialize(CacheType::DiskCache, &mut pickle);
        assert_eq!(16, pickle.payload_size());
        let mut restored = EntryMetadata::default();
        let mut it = pickle.iter();
        assert!(restored.deserialize(CacheType::DiskCache, &mut it, true));
        assert!(it.reached_end());
        assert_eq!(metadata, restored);
        assert_eq!(5120, restored.get_entry_size());
    }

    /// For APP_CACHE the trailer prefetch size is stored instead of the time.
    #[test]
    fn serialize_round_trip_app_cache() {
        let mut metadata = EntryMetadata::with_trailer_prefetch_size(123, 4096);
        metadata.set_in_memory_data(1);
        let mut pickle = Pickle::new();
        metadata.serialize(CacheType::AppCache, &mut pickle);
        let mut restored = EntryMetadata::default();
        assert!(restored.deserialize(CacheType::AppCache, &mut pickle.iter(), true));
        assert_eq!(metadata, restored);
        assert_eq!(123, restored.get_trailer_prefetch_size());
    }

    /// Without the trailer prefetch size in the format, the value is not read.
    #[test]
    fn app_cache_without_trailer_prefetch_size_keeps_zero() {
        let metadata = EntryMetadata::with_trailer_prefetch_size(123, 4096);
        let mut pickle = Pickle::new();
        metadata.serialize(CacheType::AppCache, &mut pickle);
        let mut restored = EntryMetadata::default();
        assert!(restored.deserialize(CacheType::AppCache, &mut pickle.iter(), false));
        assert_eq!(0, restored.get_trailer_prefetch_size());
        assert_eq!(4096, restored.get_entry_size());
    }

    /// A trailer prefetch size that does not fit in 32 bits is ignored.
    #[test]
    fn app_cache_oversized_trailer_prefetch_size_is_ignored() {
        let mut pickle = Pickle::new();
        pickle.write_i64(i64::MAX);
        pickle.write_u64(0);
        let mut restored = EntryMetadata::default();
        assert!(restored.deserialize(CacheType::AppCache, &mut pickle.iter(), true));
        assert_eq!(0, restored.get_trailer_prefetch_size());
    }

    /// An entry size of 2^38 or more is rejected, and so is a short read.
    #[test]
    fn deserialize_rejects_big_sizes_and_short_data() {
        let mut pickle = Pickle::new();
        pickle.write_i64(1);
        pickle.write_u64(1 << 38);
        let mut restored = EntryMetadata::default();
        assert!(!restored.deserialize(CacheType::DiskCache, &mut pickle.iter(), true));

        let mut short = Pickle::new();
        short.write_i64(1);
        assert!(!EntryMetadata::default().deserialize(
            CacheType::DiskCache,
            &mut short.iter(),
            true
        ));
    }

    #[test]
    fn reason_from_raw() {
        assert_eq!(
            IndexWriteToDiskReason::Shutdown,
            IndexWriteToDiskReason::from_raw(0)
        );
        assert_eq!(
            IndexWriteToDiskReason::AndroidStopped,
            IndexWriteToDiskReason::from_raw(3)
        );
        assert_eq!(
            IndexWriteToDiskReason::Max,
            IndexWriteToDiskReason::from_raw(4)
        );
        assert_eq!(
            IndexWriteToDiskReason::Max,
            IndexWriteToDiskReason::from_raw(u32::MAX)
        );
    }
}
