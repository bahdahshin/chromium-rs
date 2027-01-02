// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/network/shared_dictionary_util`: the maximum size of the
//! shared dictionary cache, which is 1% of the physical memory (in memory) or of
//! the free disk space (on disk), within a fixed range.
//!
//! The C++ computes the size on a thread pool and replies on the sequence of the
//! caller, where it sets the size of the network context of the storage
//! partition. Here the size is computed on a background thread, and the reply is
//! posted to the caller's queue. The reply runs on the thread that runs that
//! queue, which must be the thread that called
//! [`calculate_and_set_shared_dictionary_cache_max_size`].

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Weak;
use std::sync::Arc;

use chromium_base::task::TaskQueue;
use chromium_mojom::mojo::public::mojom::base::byte_size::ByteSize;
use content_public_s5::storage_partition::StoragePartition;

/// `base::MiB(n)`.
const fn mib(n: u64) -> u64 {
    n * 1024 * 1024
}

/// The default cache size in memory.
const DEFAULT_CACHE_MAX_SIZE_FOR_IN_MEMORY: u64 = mib(20);
/// The largest cache size in memory.
const MAX_CACHE_MAX_SIZE_FOR_IN_MEMORY: u64 = mib(400);
/// The default cache size on disk.
const DEFAULT_CACHE_MAX_SIZE_FOR_ON_DISK: u64 = mib(300);
/// The largest cache size on disk.
const MAX_CACHE_MAX_SIZE_FOR_ON_DISK: u64 = mib(400);

/// The system information that the size depends on: `base::SysInfo`. It is
/// called on a background thread, so it must be `Send` and `Sync`.
pub trait SysInfo: Send + Sync {
    /// `base::SysInfo::AmountOfTotalPhysicalMemory()`, in bytes. Zero when it is
    /// not known.
    fn amount_of_total_physical_memory(&self) -> u64;

    /// The `available` bytes of `base::SysInfo::AmountOfDiskSpace(path)`, or `None`
    /// when the disk space of `path` cannot be read.
    fn amount_of_disk_space_available(&self, path: &Path) -> Option<u64>;
}

/// `CaliculateCacheMaxSizeForInMemory()`, with the physical memory given.
/// One percent of the memory, at most 400 MB. The default when the memory is
/// not known.
pub fn caliculate_cache_max_size_for_in_memory(total_memory: u64) -> u64 {
    if total_memory == 0 {
        return DEFAULT_CACHE_MAX_SIZE_FOR_IN_MEMORY;
    }
    // One percent of the memory, reaching the limit with more than 40 GB of RAM.
    (total_memory / 100).min(MAX_CACHE_MAX_SIZE_FOR_IN_MEMORY)
}

/// `CaliculateCacheMaxSizeForOnDisk(path)`, with the available disk space given
/// as `None` when it is not known. One percent of the available space, at most
/// 400 MB. The default when the space is not known.
pub fn caliculate_cache_max_size_for_on_disk(available: Option<u64>) -> u64 {
    match available {
        None => DEFAULT_CACHE_MAX_SIZE_FOR_ON_DISK,
        // One percent of the space, reaching the limit with more than 40 GB free.
        Some(available) => (available / 100).min(MAX_CACHE_MAX_SIZE_FOR_ON_DISK),
    }
}

/// The size for `path`: in memory when `path` is empty, otherwise on disk. This
/// is the function that the C++ runs on the thread pool.
pub fn calculate_cache_max_size(sys: &dyn SysInfo, path: &Path) -> u64 {
    if path.as_os_str().is_empty() {
        caliculate_cache_max_size_for_in_memory(sys.amount_of_total_physical_memory())
    } else {
        caliculate_cache_max_size_for_on_disk(sys.amount_of_disk_space_available(path))
    }
}

/// A reply that waits for its size, on the thread of the caller.
type PendingReply = Box<dyn FnOnce(u64)>;

thread_local! {
    /// The replies that wait for a size, by key. The queue runs them on the
    /// thread of the caller, so the replies can hold objects of that thread.
    static PENDING: RefCell<BTreeMap<u64, PendingReply>> = const { RefCell::new(BTreeMap::new()) };
    /// The key of the next reply.
    static NEXT_KEY: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Runs the reply `key` with `size`, if it is still waiting on this thread.
fn run_pending(key: u64, size: u64) {
    let reply = PENDING.with(|pending| pending.borrow_mut().remove(&key));
    // The reply runs after the borrow is released, since it may call back.
    if let Some(reply) = reply {
        reply(size);
    }
}

/// `CalculateAndSetSharedDictionaryCacheMaxSize`: computes the size for `path`
/// on a background thread, then sets it on the network context of
/// `storage_partition`. Nothing is set when the storage partition is gone.
///
/// The reply runs on the queue, and the caller must run that queue on the
/// thread that calls this function.
pub fn calculate_and_set_shared_dictionary_cache_max_size<
    P: StoragePartition + ?Sized + 'static,
>(
    queue: &TaskQueue,
    sys: Arc<dyn SysInfo>,
    storage_partition: Weak<P>,
    path: &Path,
) {
    let key = NEXT_KEY.with(|next| {
        let key = next.get();
        next.set(key.wrapping_add(1));
        key
    });
    PENDING.with(|pending| {
        pending.borrow_mut().insert(
            key,
            Box::new(move |size: u64| {
                let Some(storage_partition) = storage_partition.upgrade() else {
                    return;
                };
                storage_partition
                    .get_network_context()
                    .set_shared_dictionary_cache_max_size(Some(ByteSize { size }));
            }),
        );
    });
    let poster = queue.remote_poster();
    let path = path.to_path_buf();
    std::thread::spawn(move || {
        let size = calculate_cache_max_size(sys.as_ref(), &path);
        // The queue may be gone, in which case the reply is dropped.
        let _ = poster.post(move || run_pending(key, size));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_memory_size_is_one_percent_with_a_limit() {
        assert_eq!(mib(20), caliculate_cache_max_size_for_in_memory(0));
        assert_eq!(mib(10), caliculate_cache_max_size_for_in_memory(mib(1000)));
        assert_eq!(
            mib(400),
            caliculate_cache_max_size_for_in_memory(mib(40_000))
        );
        assert_eq!(mib(400), caliculate_cache_max_size_for_in_memory(u64::MAX));
    }

    #[test]
    fn on_disk_size_is_one_percent_of_free_space_with_a_limit() {
        assert_eq!(mib(300), caliculate_cache_max_size_for_on_disk(None));
        assert_eq!(
            mib(10),
            caliculate_cache_max_size_for_on_disk(Some(mib(1000)))
        );
        assert_eq!(
            mib(400),
            caliculate_cache_max_size_for_on_disk(Some(mib(40_000)))
        );
        assert_eq!(0, caliculate_cache_max_size_for_on_disk(Some(50)));
    }

    struct FakeSysInfo {
        memory: u64,
        disk: Option<u64>,
    }

    impl SysInfo for FakeSysInfo {
        fn amount_of_total_physical_memory(&self) -> u64 {
            self.memory
        }

        fn amount_of_disk_space_available(&self, _path: &Path) -> Option<u64> {
            self.disk
        }
    }

    #[test]
    fn empty_path_uses_memory_and_other_paths_use_disk() {
        let sys = FakeSysInfo {
            memory: mib(1000),
            disk: Some(mib(2000)),
        };
        assert_eq!(mib(10), calculate_cache_max_size(&sys, Path::new("")));
        assert_eq!(mib(20), calculate_cache_max_size(&sys, Path::new("/cache")));
    }

    #[test]
    fn unknown_disk_space_uses_the_default() {
        let sys = FakeSysInfo {
            memory: 0,
            disk: None,
        };
        assert_eq!(
            mib(300),
            calculate_cache_max_size(&sys, Path::new("/cache"))
        );
        assert_eq!(mib(20), calculate_cache_max_size(&sys, Path::new("")));
    }
}
