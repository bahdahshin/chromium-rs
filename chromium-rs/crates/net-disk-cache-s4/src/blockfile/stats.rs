// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/blockfile/stats.{h,cc}`: the usage counters and the
//! size histogram of a blockfile cache, and their on-disk form.
//!
//! The on-disk form is the C++ `OnDiskStats` struct, written in little-endian
//! byte order: a signature, the size of the struct, the 28 size buckets, and
//! the counters as 64-bit integers.

use std::cell::Cell;

use net_disk_cache_s1::blockfile::addr::Addr;

/// `kDiskSignature`.
const DISK_SIGNATURE: i32 = 0xF014_27E0_u32 as i32;

/// `sizeof(OnDiskStats)` with the 28 buckets and the counters of this build.
const ON_DISK_STATS_SIZE: usize = 4 + 4 + 4 * Stats::DATA_SIZES_LENGTH + 8 * Counters::MAX_COUNTER;

/// `OnDiskStats::signature`, the first field of the on-disk struct.
const OFFSET_SIGNATURE: usize = 0;
/// `OnDiskStats::size`.
const OFFSET_SIZE: usize = 4;
/// `OnDiskStats::data_sizes`.
const OFFSET_DATA_SIZES: usize = 8;
/// `OnDiskStats::counters`.
const OFFSET_COUNTERS: usize = OFFSET_DATA_SIZES + 4 * Stats::DATA_SIZES_LENGTH;

/// The names of the counters, as written by `GetItems`. The order is the order
/// of `Stats::Counters`.
///
/// WARNING: Add new stats only at the end, or change LoadStats().
const COUNTER_NAMES: [&str; Counters::MAX_COUNTER] = [
    "Open miss",
    "Open hit",
    "Create miss",
    "Create hit",
    "Resurrect hit",
    "Create error",
    "Trim entry",
    "Doom entry",
    "Doom cache",
    "Invalid entry",
    "Open entries",
    "Max entries",
    "Timer",
    "Read data",
    "Write data",
    "Open rankings",
    "Get rankings",
    "Fatal error",
    "Last report",
    "Last report timer",
    "Doom recent entries",
    "unused",
];

thread_local! {
    /// `InitSizeHistogram`'s `static bool first_time`. It is per thread here, so
    /// that tests that run on several threads do not share it.
    static FIRST_TIME: Cell<bool> = const { Cell::new(true) };
}

/// The counters of the cache. `Stats::Counters` in C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Counters {
    /// `MIN_COUNTER`, which is `OPEN_MISS`.
    OpenMiss = 0,
    OpenHit,
    CreateMiss,
    CreateHit,
    ResurrectHit,
    CreateError,
    TrimEntry,
    DoomEntry,
    DoomCache,
    InvalidEntry,
    /// Average number of open entries.
    OpenEntries,
    /// Maximum number of open entries.
    MaxEntries,
    Timer,
    ReadData,
    WriteData,
    /// An entry has to be read just to modify rankings.
    OpenRankings,
    /// We got the ranking info without reading the whole entry.
    GetRankings,
    FatalError,
    /// Time of the last time we sent a report.
    LastReport,
    /// Timer count of the last time we sent a report.
    LastReportTimer,
    /// The cache was partially cleared.
    DoomRecent,
    /// Was: ga.js was evicted from the cache.
    Unused,
}

impl Counters {
    /// `MIN_COUNTER`.
    pub const MIN_COUNTER: Counters = Counters::OpenMiss;
    /// `MAX_COUNTER`: the number of counters.
    pub const MAX_COUNTER: usize = 22;

    /// The index of the counter, as the C++ enumerator value.
    pub const fn index(self) -> usize {
        self as usize
    }
}

const _: () = assert!(Counters::Unused as usize + 1 == Counters::MAX_COUNTER);

/// `StatsItems`, which is `base::StringPairs`.
pub type StatsItems = Vec<(String, String)>;

/// `Stats`: cache-specific usage information, for tuning purposes.
#[derive(Debug)]
pub struct Stats {
    storage_addr: Addr,
    data_sizes: [i32; Stats::DATA_SIZES_LENGTH],
    counters: [i64; Counters::MAX_COUNTER],
}

impl Default for Stats {
    /// `Stats()`. The arrays are not initialized in C++; here they are zero.
    fn default() -> Self {
        Self::new()
    }
}

impl Stats {
    /// `kDataSizesLength`.
    pub const DATA_SIZES_LENGTH: usize = 28;

    /// `Stats()`.
    pub fn new() -> Self {
        Self {
            storage_addr: Addr::new(),
            data_sizes: [0; Stats::DATA_SIZES_LENGTH],
            counters: [0; Counters::MAX_COUNTER],
        }
    }

    /// `Init(data, address)`: initializes this object with `data` from disk.
    /// The data may be modified in case of some recoverable errors or format
    /// changes, so it is passed mutably.
    pub fn init(&mut self, data: &mut [u8], address: Addr) -> bool {
        let mut local = [0u8; ON_DISK_STATS_SIZE];
        let stats: [u8; ON_DISK_STATS_SIZE];
        if data.is_empty() {
            // Brand new cache: the stats start from zero.
            put_i32(&mut local, OFFSET_SIGNATURE, DISK_SIGNATURE);
            put_u32(&mut local, OFFSET_SIZE, ON_DISK_STATS_SIZE as u32);
            stats = local;
        } else if data.len() >= ON_DISK_STATS_SIZE {
            if !verify_stats(&mut data[..ON_DISK_STATS_SIZE]) {
                // The storage is empty when every byte is zero, which means
                // that SerializeStats() was never called on the last run.
                // Re-initialize everything.
                if data[..ON_DISK_STATS_SIZE].iter().all(|&byte| byte == 0) {
                    put_i32(&mut local, OFFSET_SIGNATURE, DISK_SIGNATURE);
                    put_u32(&mut local, OFFSET_SIZE, ON_DISK_STATS_SIZE as u32);
                    stats = local;
                } else {
                    return false;
                }
            } else {
                let mut copy = [0u8; ON_DISK_STATS_SIZE];
                copy.copy_from_slice(&data[..ON_DISK_STATS_SIZE]);
                stats = copy;
            }
        } else {
            // Too few bytes.
            return false;
        }

        self.storage_addr = address;

        for (i, value) in self.data_sizes.iter_mut().enumerate() {
            *value = get_i32(&stats, OFFSET_DATA_SIZES + 4 * i);
        }
        for (i, value) in self.counters.iter_mut().enumerate() {
            *value = get_i64(&stats, OFFSET_COUNTERS + 8 * i);
        }

        // Clean up old value.
        self.set_counter(Counters::Unused, 0);
        true
    }

    /// `InitSizeHistogram()`: the first time it is called on a thread, the
    /// negative buckets are reset to zero.
    pub fn init_size_histogram(&mut self) {
        // Only generate this histogram for the main cache.
        let first_time = FIRST_TIME.with(|flag| flag.replace(false));
        if !first_time {
            return;
        }
        for data_size in self.data_sizes.iter_mut() {
            // This is a good time to fix any inconsistent data. The count should
            // be always positive, but if it's not, reset the value now.
            if *data_size < 0 {
                *data_size = 0;
            }
        }
    }

    /// `StorageSize()`: the number of bytes needed to store the stats on disk.
    pub fn storage_size(&self) -> i32 {
        // If we have more than 512 bytes of counters, change kDiskSignature so
        // we don't overwrite something else (LoadStats must fail).
        const _: () = assert!(ON_DISK_STATS_SIZE <= 256 * 2, "use more blocks");
        256 * 2
    }

    /// `ModifyStorageStats(old_size, new_size)`: tracks changes to the storage
    /// space used by an entry.
    pub fn modify_storage_stats(&mut self, old_size: i32, new_size: i32) {
        // We keep a counter of the data block size on an array where each entry
        // is the adjusted log base 2 of the size. The first entry counts blocks
        // of 256 bytes, the second blocks up to 512 bytes, etc. With 20 entries,
        // the last one stores entries of more than 64 MB.
        let new_index = self.get_stats_bucket(new_size);
        let old_index = self.get_stats_bucket(old_size);

        if new_size != 0 {
            self.data_sizes[new_index] = self.data_sizes[new_index].wrapping_add(1);
        }
        if old_size != 0 {
            self.data_sizes[old_index] = self.data_sizes[old_index].wrapping_sub(1);
        }
    }

    /// `OnEvent(event)`: tracks general events.
    pub fn on_event(&mut self, an_event: Counters) {
        self.counters[an_event.index()] = self.counters[an_event.index()].wrapping_add(1);
    }

    /// `SetCounter(counter, value)`.
    pub fn set_counter(&mut self, counter: Counters, value: i64) {
        self.counters[counter.index()] = value;
    }

    /// `GetCounter(counter)`.
    pub fn get_counter(&self, counter: Counters) -> i64 {
        self.counters[counter.index()]
    }

    /// `GetItems(items)`: appends the name and the text value of each bucket and
    /// counter.
    pub fn get_items(&self, items: &mut StatsItems) {
        for (i, value) in self.data_sizes.iter().enumerate() {
            let first = format!("Size{i:02}");
            // The C++ prints the int as unsigned hex.
            let second = format!("0x{:08x}", *value as u32);
            items.push((first, second));
        }

        for (i, name) in COUNTER_NAMES.iter().enumerate() {
            // The C++ prints the int64 with PRIx64, which is unsigned hex.
            let second = format!("0x{:x}", self.counters[i] as u64);
            items.push(((*name).to_string(), second));
        }
    }

    /// `ResetRatios()`.
    pub fn reset_ratios(&mut self) {
        self.set_counter(Counters::OpenHit, 0);
        self.set_counter(Counters::OpenMiss, 0);
        self.set_counter(Counters::ResurrectHit, 0);
        self.set_counter(Counters::CreateHit, 0);
    }

    /// `GetLargeEntriesSize()`: the lower bound of the space used by entries
    /// bigger than 512 KB.
    pub fn get_large_entries_size(&self) -> i32 {
        let mut total: i32 = 0;
        // data_sizes_[20] stores values between 512 KB and 1 MB (see the comment
        // before GetStatsBucket()).
        for bucket in 20..Stats::DATA_SIZES_LENGTH {
            total = total
                .wrapping_add(self.data_sizes[bucket].wrapping_mul(self.get_bucket_range(bucket)));
        }
        total
    }

    /// `SerializeStats(data, address)`: writes the stats into `data`, to be
    /// stored at the given cache address. Returns the number of bytes copied, or
    /// 0 if `data` is too short.
    pub fn serialize_stats(&self, data: &mut [u8], address: &mut Addr) -> i32 {
        if data.len() < ON_DISK_STATS_SIZE {
            return 0;
        }
        put_i32(data, OFFSET_SIGNATURE, DISK_SIGNATURE);
        put_u32(data, OFFSET_SIZE, ON_DISK_STATS_SIZE as u32);
        for (i, value) in self.data_sizes.iter().enumerate() {
            put_i32(data, OFFSET_DATA_SIZES + 4 * i, *value);
        }
        for (i, value) in self.counters.iter().enumerate() {
            put_i64(data, OFFSET_COUNTERS + 8 * i, *value);
        }

        *address = self.storage_addr;
        ON_DISK_STATS_SIZE as i32
    }

    /// `GetBucketRange(i)`: the lower bound of the size bucket `i`.
    fn get_bucket_range(&self, i: usize) -> i32 {
        assert!(
            i <= Stats::DATA_SIZES_LENGTH,
            "CHECK_LE(i, kDataSizesLength)"
        );
        if i < 2 {
            return (1024 * i) as i32;
        }

        if i < 12 {
            return (2048 * (i - 1)) as i32;
        }

        if i < 17 {
            return (4096 * (i - 11) + 20 * 1024) as i32;
        }

        let mut n: i64 = 64 * 1024;
        let shift = i - 17;
        n <<= shift;
        n as i32
    }

    /// `GetStatsBucket(size)`: the bucket of a size. The array is filled this
    /// way:
    ///
    /// ```text
    ///  index      size
    ///    0       [0, 1024)
    ///    1    [1024, 2048)
    ///    2    [2048, 4096)
    ///    3      [4K, 6K)
    ///      ...
    ///   10     [18K, 20K)
    ///   11     [20K, 24K)
    ///   12     [24k, 28K)
    ///      ...
    ///   15     [36k, 40K)
    ///   16     [40k, 64K)
    ///   17     [64K, 128K)
    ///   18    [128K, 256K)
    ///      ...
    ///   23      [4M, 8M)
    ///   24      [8M, 16M)
    ///   25     [16M, 32M)
    ///   26     [32M, 64M)
    ///   27     [64M, ...)
    /// ```
    fn get_stats_bucket(&self, size: i32) -> usize {
        if size < 1024 {
            return 0;
        }

        // 10 slots more, until 20K.
        if size < 20 * 1024 {
            return (size / 2048 + 1) as usize;
        }

        // 5 slots more, from 20K to 40K.
        if size < 40 * 1024 {
            return ((size - 20 * 1024) / 4096 + 11) as usize;
        }

        // From this point on, use a logarithmic scale.
        // std::bit_width: the number of bits needed to store the value.
        let mut result = (32 - (size as u32).leading_zeros()) as usize;
        if result >= Stats::DATA_SIZES_LENGTH {
            result = Stats::DATA_SIZES_LENGTH - 1;
        }
        result
    }

    /// `GetRatio(hit, miss)`: the percentage of hits, or 0 when there are none.
    pub fn get_ratio(&self, hit: Counters, miss: Counters) -> i32 {
        let mut ratio = self.get_counter(hit).wrapping_mul(100);
        if ratio == 0 {
            return 0;
        }

        let total = self.get_counter(hit).wrapping_add(self.get_counter(miss));
        // The total is the divisor. When it is zero, the ratio is not divided,
        // and 0 is returned.
        if total == 0 {
            return 0;
        }
        ratio = ratio.wrapping_div(total);
        ratio as i32
    }
}

/// `VerifyStats(stats)`: checks the signature of the stored struct, and fixes
/// its size. The struct is `data`, changed in place. Returns false if the
/// signature is not the one of this format.
fn verify_stats(data: &mut [u8]) -> bool {
    if get_i32(data, OFFSET_SIGNATURE) != DISK_SIGNATURE {
        return false;
    }

    // We don't want to discard the whole cache every time we have one extra
    // counter; we keep old data if we can.
    let size = get_u32(data, OFFSET_SIZE) as usize;
    if size > ON_DISK_STATS_SIZE {
        data.fill(0);
        put_i32(data, OFFSET_SIGNATURE, DISK_SIGNATURE);
    } else if size < ON_DISK_STATS_SIZE {
        data[size..ON_DISK_STATS_SIZE].fill(0);
        put_u32(data, OFFSET_SIZE, ON_DISK_STATS_SIZE as u32);
    }

    true
}

fn get_i32(data: &[u8], offset: usize) -> i32 {
    i32::from_le_bytes(read_array(data, offset))
}

fn get_u32(data: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(read_array(data, offset))
}

fn get_i64(data: &[u8], offset: usize) -> i64 {
    i64::from_le_bytes(read_array(data, offset))
}

fn read_array<const N: usize>(data: &[u8], offset: usize) -> [u8; N] {
    let mut out = [0u8; N];
    // Callers check the length of `data` against `ON_DISK_STATS_SIZE` first.
    if let Some(bytes) = data.get(offset..offset + N) {
        out.copy_from_slice(bytes);
    }
    out
}

fn put_i32(data: &mut [u8], offset: usize, value: i32) {
    put_bytes(data, offset, &value.to_le_bytes());
}

fn put_u32(data: &mut [u8], offset: usize, value: u32) {
    put_bytes(data, offset, &value.to_le_bytes());
}

fn put_i64(data: &mut [u8], offset: usize, value: i64) {
    put_bytes(data, offset, &value.to_le_bytes());
}

fn put_bytes(data: &mut [u8], offset: usize, bytes: &[u8]) {
    if let Some(target) = data.get_mut(offset..offset + bytes.len()) {
        target.copy_from_slice(bytes);
    }
}

#[cfg(test)]
mod tests {
    use net_disk_cache_s1::blockfile::addr::Addr;

    use super::{Counters, Stats, ON_DISK_STATS_SIZE};

    #[test]
    fn init() {
        let mut stats = Stats::new();
        assert!(stats.init(&mut [], Addr::new()));
        assert_eq!(0, stats.get_counter(Counters::TrimEntry));
    }

    #[test]
    fn init_with_empty_buffer() {
        let mut stats = Stats::new();
        let required_len = stats.storage_size() as usize;
        let mut storage = vec![0u8; required_len];
        assert!(stats.init(&mut storage, Addr::new()));
        assert_eq!(0, stats.get_counter(Counters::TrimEntry));
    }

    #[test]
    fn fails_init() {
        let mut stats = Stats::new();
        let required_len = stats.storage_size() as usize;
        let mut storage = vec![0u8; required_len];
        // Try a small buffer.
        assert!(200 < required_len);
        let addr = Addr::new();
        assert!(!stats.init(&mut storage[..200], addr));
        // Try a buffer with garbage.
        storage.fill(b'a');
        assert!(!stats.init(&mut storage, addr));
    }

    #[test]
    fn save_restore() {
        let mut stats = Box::new(Stats::new());
        let addr = Addr::from_cache_addr(5);
        assert!(stats.init(&mut [], addr));
        stats.set_counter(Counters::CreateError, 11);
        stats.set_counter(Counters::DoomEntry, 13);
        stats.on_event(Counters::MIN_COUNTER);
        stats.on_event(Counters::TrimEntry);
        stats.on_event(Counters::DoomRecent);
        let required_len = stats.storage_size() as usize;
        let mut storage = vec![0u8; required_len];
        let mut out_addr = Addr::new();
        let real_len = stats.serialize_stats(&mut storage, &mut out_addr);
        assert!(required_len as i32 >= real_len);
        assert_eq!(out_addr, addr);

        let mut stats = Box::new(Stats::new());
        assert!(stats.init(&mut storage[..real_len as usize], addr));
        assert_eq!(1, stats.get_counter(Counters::MIN_COUNTER));
        assert_eq!(1, stats.get_counter(Counters::TrimEntry));
        assert_eq!(1, stats.get_counter(Counters::DoomRecent));
        assert_eq!(0, stats.get_counter(Counters::OpenHit));
        assert_eq!(0, stats.get_counter(Counters::ReadData));
        assert_eq!(0, stats.get_counter(Counters::LastReportTimer));
        assert_eq!(11, stats.get_counter(Counters::CreateError));
        assert_eq!(13, stats.get_counter(Counters::DoomEntry));

        // Now pass the whole buffer. It should not matter that there is unused
        // space at the end.
        let mut stats = Box::new(Stats::new());
        assert!(stats.init(&mut storage, addr));
        assert_eq!(1, stats.get_counter(Counters::MIN_COUNTER));
        assert_eq!(1, stats.get_counter(Counters::TrimEntry));
        assert_eq!(1, stats.get_counter(Counters::DoomRecent));
        assert_eq!(0, stats.get_counter(Counters::OpenHit));
        assert_eq!(0, stats.get_counter(Counters::ReadData));
        assert_eq!(0, stats.get_counter(Counters::LastReportTimer));
        assert_eq!(11, stats.get_counter(Counters::CreateError));
        assert_eq!(13, stats.get_counter(Counters::DoomEntry));
        assert_eq!(ON_DISK_STATS_SIZE, 296);
    }
}
