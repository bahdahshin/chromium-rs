// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's net/disk_cache/sql and of three small
//! files of other directories that the SQL disk cache uses.
//!
//! ## State
//!
//! This crate has not been accepted, because about 70 C++ tests of the SQL
//! store are not ported, and the store has not been compared with the C++.
//!
//! ## Files covered
//!
//! - `net/disk_cache/sql/shared_cache_client_remote.h`:
//!   [`shared_cache_client_remote`].
//! - `net/disk_cache/sql/sql_shared_cache_handle.h` and `.cc`:
//!   [`sql_shared_cache_handle`].
//! - `net/disk_cache/sql/sql_persistent_store.h` and `.cc`:
//!   [`sql_persistent_store`]. The class and its nested types are ported. 98 of
//!   the 199 tests of `sql_persistent_store_unittest.cc` are ported (see
//!   "Tests not ported").
//! - `net/proxy_resolution/proxy_resolve_dns_operation.h`:
//!   [`proxy_resolve_dns_operation`].
//! - `content/public/common/content_descriptors.h`: [`content_descriptors`].
//!
//! ## Not ported
//!
//! - `BackendShard` (`sql_persistent_store_backend_shard.h` and `.cc`) has no
//!   crate, and its `.cc` is in no slice. The store takes the methods it calls
//!   as the trait [`sql_persistent_store::BackendShard`]. The constructor of
//!   `BackendShard` is not ported: [`sql_persistent_store::SqlPersistentStore::create_backend_shards`]
//!   takes it as a closure.
//! - `SqlSharedCacheManager` (`sql_shared_cache_manager.h` and `.cc`) has no
//!   crate. The store takes the three methods it calls as the trait
//!   [`sql_persistent_store::SqlSharedCacheManager`].
//! - `SqlAsyncTaskManager` (`sql_async_task_manager.h` and `.cc`) has no
//!   crate. The class calls none of its methods, so the store holds it as the
//!   marker trait [`sql_persistent_store::SqlAsyncTaskManager`].
//! - The `sqlite_vfs::PendingFileSet` type of the shared-cache client is in no
//!   crate yet. [`shared_cache_client_remote::SharedCacheClientRemote`] takes
//!   it as an associated type.
//! - The `Android` entries of `content_descriptors.h`
//!   (`kAndroidPropertyDescriptor` and `kAndroidICUDataDescriptor`).
//!
//! ## Tests not ported
//!
//! `net/disk_cache/sql/sql_persistent_store_unittest.cc` has 199 tests. They
//! are ported in C++ file order, in `sql_persistent_store_unittest.rs`, with
//! the C++ names in snake case. The fixture runs the store with a fake shard,
//! `MemoryShard`, which keeps the entries in memory and answers the store's
//! calls as `BackendShard` does. Its table is `MemoryDb`.
//!
//! 98 of the 199 tests are ported under their C++ names. Ten of them are the
//! tests of `SqlPersistentStoreWriteEntryTest`, which have the names
//! `write_entry_data_and_metadata_*` in Rust.
//!
//! The following 101 tests are not ported yet. Each group says what the
//! fake lacks:
//!
//! - Init from a path (6 tests): `InitRazedTooNew`,
//!   `InitFailsWithCreationDirectoryFailure`, `InitFailsWithUnwritableFile`,
//!   `SharedCacheEnabledMismatch`, `SharedCacheEnabledAbsentInOldDatabase`,
//!   `InitWithCorruptDatabase`. They change the database file, its
//!   permissions or its directory, and the store here takes no path.
//! - Corruption checks (19 tests): `GetEntryAndSize`,
//!   `GetEntryAndSizeWithInvalidMetadata`, `DoomEntryWithCorruptSizeRecovers`,
//!   `DeleteLiveEntryWithCorruptSizeRecovers`, `ChangeEntryCountOverflowRecovers`,
//!   `ChangeTotalSizeOverflowRecovers`, `StaticResourceSizeEstimation`,
//!   `DeleteLiveEntriesBetweenWithCorruptSize`,
//!   `WriteEntryDataAndMetadataBytesUsageMismatchCorruptionDetectedAndRolledBack`,
//!   `OpenEntryCheckSumError`, `BlobCheckSum`, `ReadEntryDataInvalidDataSizeMismatch`,
//!   `ReadEntryDataCheckSumError`, `ReadEntryDataInvalidDataRangeOverflow`,
//!   `TrimOverlappingBlobsInvalidDataSizeMismatch`, `TrimOverlappingBlobsCheckSumError`,
//!   `TrimOverlappingBlobsInvalidDataRangeOverflow`,
//!   `TruncateExistingBlobsInvalidDataSizeMismatch`,
//!   `TruncateExistingBlobsInvalidDataRangeOverflow`. The fake keeps no
//!   checksums, no blob sizes apart from the data, and no meta table, so it
//!   cannot hold the damaged rows these tests write.
//! - Callbacks that are not run after the store is destroyed (17 tests):
//!   `InitializeCallbackNotRunOnStoreDestruction`,
//!   `CreateEntryCallbackNotRunOnStoreDestruction`,
//!   `OpenEntryCallbackNotRunOnStoreDestruction`,
//!   `OpenOrCreateEntryCallbackNotRunOnStoreDestruction`,
//!   `DoomEntryCallbackNotRunOnStoreDestruction`,
//!   `DeleteDoomedEntryCallbackNotRunOnStoreDestruction`,
//!   `DeleteLiveEntryCallbackNotRunOnStoreDestruction`,
//!   `DeleteAllEntriesCallbackNotRunOnStoreDestruction`,
//!   `OpenNextEntryCallbackNotRunOnStoreDestruction`,
//!   `DeleteLiveEntriesBetweenCallbackNotRunOnStoreDestruction`,
//!   `UpdateEntryLastUsedByKeyCallbackNotRunOnStoreDestruction`,
//!   `UpdateLastUsedByResIdCallbackNotRunOnStoreDestruction`,
//!   `UpdateEntryHeaderAndLastUsedCallbackNotRunOnStoreDestruction`,
//!   `WriteDataCallbackNotRunOnStoreDestruction`,
//!   `ReadDataCallbackNotRunOnStoreDestruction`,
//!   `GetEntryAvailableRangeCallbackNotRunOnStoreDestruction` and
//!   `CalculateSizeOfEntriesBetweenCallbackNotRunOnStoreDestruction`. The fake
//!   calls each callback before its method returns, so there is no queued
//!   callback to drop. The fake needs a queue of pending callbacks.
//! - Eviction (32 tests): `ShouldStartEvictionReturnsTrueWhenSizeExceedsHighWatermark`,
//!   `StartEvictionReducesSizeToLowWatermark`,
//!   `StartEvictionWithConsolidatedInMemoryIndexDoesNotCorruptSize`,
//!   `StartEvictionExcludesGivenKeys`, `ShouldStartEvictionReturnsFalseWhileInProgress`,
//!   `IdleTimeEviction`, `IdleTimeEvictionAbortsDuringEviction`,
//!   `EvictionPausesOnAbortFlagSet`, `ResumeEvictionCanBePaused`,
//!   `ResumeEvictionRespectsExcludedResIds`, `ResumeEvictionHandlesModifiedEntrySize`,
//!   `ResumeEvictionDatabaseError`, `ResumePendingEvictionInternalNotFound`,
//!   `ResumePendingEvictionDoomedEntry`,
//!   `ResumeEvictionWithMultipleShardsBiasedToShardZero`,
//!   `ResumeEvictionWithMultipleShards`, `IdleTimeResumeEvictionAbortsDuringEviction`,
//!   `ResumeEvictionSyncFinishOnAbortFlagSet`, `InMemoryIndexDuringResumePendingEviction`,
//!   `DoomEntryDbFailureEvictionRace`, `DoomedEntryDuringEvictionRemovedFromIndexAfterReturn`,
//!   `StartEvictionEvictsLargerEntriesFirst`,
//!   `StartEvictionEvictsOlderEntriesFirstSizeAndPriorityAwareEviction`,
//!   `StartEvictionEvictsOlderEntriesFirstLeastRecentlyUsedEviction`,
//!   `StartEvictionPrioritizesHighPriorityEntries`,
//!   `StartEvictionPrioritizesHighPriorityEntriesWithConsolidatedIndex`,
//!   `EvictionCollectsMetadata`, `SecondEvictionUsesInMemoryIndex`,
//!   `InMemoryEvictionRespectsPriority`, `InMemoryEvictionRespectsExcludedResIds`,
//!   `DetectAndFixEntryCountMetadataInconsistency` and
//!   `DetectAndFixTotalSizeMetadataInconsistency`. The fake has no eviction:
//!   `StartEviction` and `ResumePendingEviction` stop with a panic, except
//!   when the database is failed or closed. The tests need the candidate
//!   aggregator, the abort flag, the in-memory index and the eviction order.
//! - Index while it loads, and in-memory hints (5 tests): `DoomEntryWhileIndexLoading`,
//!   `DoomedEntryBeforeIndexLoadNotIncorrectlyCleanedUp`,
//!   `DoomEntryRecoversIndexOnDbFailure`, `DoomEntryRecoversIndexOnNotFound`,
//!   `SetAndGetEntryInMemoryData`. The fake loads the index at once and does
//!   not keep the hints.
//! - WAL checkpoints (4 tests): `WalCheckpoint`, `WalCheckpointSerial`,
//!   `WalCheckpointMultipleShards`, `WalCheckpointSerialMultipleShards`. They
//!   read the SQLite WAL file, which the fake does not have.
//! - Incremental vacuum (5 tests): `EnableIncrementalVacuum`,
//!   `RunIncrementalVacuum`, `DoNotRunIncrementalVacuumWhenActive`,
//!   `AbortIncrementalVacuum`, `RunIncrementalVacuumPreservesRemainingEntries`.
//!   They read the free pages and the file size of SQLite.
//! - Shared cache (13 tests): `MoveBlobsToSharedCache`,
//!   `DeleteDoomedEntryDeletesSharedCacheResource`,
//!   `MaybeRunCleanupDoomedEntriesDeletesSharedCacheResource`,
//!   `DeleteLiveEntryDeletesSharedCacheResource`,
//!   `DeleteLiveEntriesBetweenDeletesSharedCacheResource`,
//!   `EvictionDeletesSharedCacheResource`,
//!   `ResumePendingEvictionDeletesSharedCacheResource`,
//!   `OpenEntryPopulatesSharedCacheHandles`,
//!   `OpenOrCreateEntryPopulatesSharedCacheHandles`,
//!   `OpenEntryDeletesEntryAndReturnsNotFoundOnSharedCacheFailure`,
//!   `OpenOrCreateEntryRecreatesEntryOnSharedCacheFailure`,
//!   `OpenEntryGetCacheByDbIdFailure` and `OpenOrCreateEntryGetCacheByDbIdFailure`.
//!   They need `SqlSharedCacheManager`, which has no crate, and the fake has
//!   no shared-cache resources.
//!

//! ## Differences from the C++
//!
//! - The tests of `sql_persistent_store_unittest.cc` use `MemoryShard` in
//!   place of the SQLite database file. A test then checks the entries that the
//!   store returns and the table of `MemoryDb`, not the file.
//! - `CreateEntry` of the fixture uses the time 0 as `last_used`, where the C++
//!   fixture uses `Time::Now()`. The tests that compare times use the clock of
//!   the store (`create_entry_now`).
//! - `IndexState` cannot check the state during `Initialize`: the fake calls
//!   the callback before it returns, so the test checks the state only after
//!   the initialization.
//! - [`sql_persistent_store::SqlPersistentStore::new`] returns an `Rc`. The
//!   callbacks hold a `Weak`, where C++ holds a `WeakPtr`. The C++ constructor
//!   builds the read cache memory monitor, the shared cache manager and the
//!   shards from its arguments. Here the caller builds the shards, the shared
//!   cache manager and the task manager, and passes them in.
//! - The store reads the feature values from a copy of the `FeatureList` that
//!   it is given. C++ reads the global feature state at each call.
//! - Callbacks run on the thread that calls them. Shards call their callbacks on
//!   the store's thread, where C++ posts them to the task runner of the shard.
//!   The callbacks are not `Send`.
//! - `SqlSharedCacheManager::init` gives a `bool`: whether the index database
//!   opened. The store uses only that, as it uses `has_value()` in C++.
//! - `SqlSharedCacheManager::get_cache_by_db_id` gives the handle together with
//!   an object for its blob calls. C++ reaches the blob calls through
//!   `SqlSharedCacheHandle::operator->`.
//! - The eviction aggregator's shard ID is the local type
//!   [`sql_persistent_store::EvictionShardId`], so that it can implement the
//!   aggregator's `ShardId` trait.
//! - `GetShardForTesting(ShardId)` returns `None` for an index that is not a
//!   shard, where C++ indexes the vector. The overload that takes a hash is
//!   `get_shard_for_testing_by_hash`, and `GetShard(key)` is
//!   `get_shard_for_key`. `GetShard` takes the hash as a parameter.
//! - A hash is routed to a shard as C++ does: `int32_t % size_t` sign-extends
//!   the hash, and the remainder is taken as unsigned.
//! - `CHECK` is `assert!`, and the panics are listed in each function's
//!   `# Panics` note. The C++ `DCHECK`s are not ported.
//! - The sums of entry counts and sizes saturate at the limits of their type.
//!   The watermarks, which are `max_bytes` times a permille, saturate too.
//! - `GroupResIdPerShardId` drops duplicate IDs. An ID whose shard is out of
//!   range is ignored, where C++ indexes past the end of the vector.
//! - `SqlPersistentStore::Error::kMaxValue` is the associated constant
//!   `Error::MAX_VALUE`. Enum names are in Rust style (`Error::Ok`).
//! - `base::expected` is `Result`, and `base::OnceCallback` is `Box<dyn FnOnce>`.
//!   A `base::RepeatingCallback` that is used as a barrier is `Rc<dyn Fn>`.
//! - `SqlSharedCacheHandle` is created with [`sql_shared_cache_handle::SqlSharedCacheHandle::new`]
//!   by any caller, since there is no `base::PassKey`. Its `operator->` and
//!   `get()` return `Rc<dyn SqlSharedCacheHandleOwner>`. Unlike the C++ raw
//!   pointer, the `Rc` keeps the cache alive for as long as the caller holds
//!   it, and `get()` returns `None` only after the cache has been destroyed.
//! - `RecordEvictionHistograms` takes the histogram sink and the current time
//!   as parameters, where C++ uses the global UMA and `TimeTicks::Now()`.
//! - The `Histograms` stand-in stores each sample as is. It does not model
//!   the buckets of `UmaHistogramCounts1000`.
//! - `ProxyResolveDnsOperation` has no `Default`, as the C++ enum class has no
//!   default value.

pub mod content_descriptors;
pub mod proxy_resolve_dns_operation;
pub mod shared_cache_client_remote;
pub mod sql_persistent_store;
pub mod sql_shared_cache_handle;
