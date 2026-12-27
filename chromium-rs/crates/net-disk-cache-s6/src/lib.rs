// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's net/disk_cache/sql and of three small
//! files of other directories that the SQL disk cache uses.
//!
//! ## State
//!
//! This crate has not been accepted, because its 199 C++ tests are not ported,
//! only 28 tests written for the port check it.
//!
//! ## Files covered
//!
//! - `net/disk_cache/sql/shared_cache_client_remote.h`:
//!   [`shared_cache_client_remote`].
//! - `net/disk_cache/sql/sql_shared_cache_handle.h` and `.cc`:
//!   [`sql_shared_cache_handle`].
//! - `net/disk_cache/sql/sql_persistent_store.h` and `.cc`:
//!   [`sql_persistent_store`]. The class and its nested types are ported. The
//!   `sql_persistent_store_unittest.cc` tests are not (see "Tests not ported").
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
//! `net/disk_cache/sql/sql_persistent_store_unittest.cc` has 199 tests. None
//! is ported. Every one of them runs the fixture `SqlPersistentStoreTestBase`,
//! which creates a real `SqlPersistentStore` on a real SQLite database file and
//! checks the rows and files that the shard writes. Those expected values come
//! from `BackendShard`, whose `.cc` is in no slice, so a fake shard cannot give
//! them. The two tests `DetectAndFixEntryCountMetadataInconsistency` and
//! `DetectAndFixTotalSizeMetadataInconsistency` are compiled only when
//! `DCHECK_IS_ON()` is set, and are left out for that reason. The tests,
//! by fixture:
//!
//! - `SqlPersistentStoreTest` (166): InitNew, InitWithZeroMaxBytes, InitExisting, ReduceUma, SerialInitialize, SerialInitializeShardFailure, InitRazedTooNew, InitFailsWithCreationDirectoryFailure, InitFailsWithUnwritableFile, SharedCacheEnabledMismatch, SharedCacheEnabledAbsentInOldDatabase, InitWithCorruptDatabase, MaxFileSizeCalculation, GetEntryAndSize, GetEntryAndSizeWithInvalidMetadata, CreateEntry, CreateEntryAlreadyExists, OpenEntrySuccess, OpenEntryNotFound, OpenOrCreateEntryCreatesNew, OpenOrCreateEntryOpensExisting, DoomEntrySuccess, DoomEntryFailsNotFound, DoomEntryFailsWrongResId, DoomEntryWithCorruptSizeRecovers, DeleteDoomedEntrySuccess, DeleteDoomedEntryDeletesBlobs, DeleteDoomedEntryFailsOnLiveEntry, DeleteLiveEntrySuccess, DeleteLiveEntryDeletesBlobs, DeleteLiveEntryFailsNotFound, DeleteLiveEntryFailsOnDoomedEntry, DeleteLiveEntryNonExistentWithIndex, DeleteLiveEntryWithCorruptSizeRecovers, DeleteAllEntriesNonEmpty, DeleteAllEntriesDeletesBlobs, DeleteAllEntriesEmpty, MaybeRunCleanupDoomedEntriesAfterLoadInMemoryIndex, MaybeRunCleanupDoomedEntriesWithLoadIndexOnInitFeature, MaybeRunCleanupDoomedEntriesMultipleShards, MaybeRunCleanupDoomedEntriesNoDeletion, ChangeEntryCountOverflowRecovers, ChangeTotalSizeOverflowRecovers, StaticResourceSizeEstimation, DeleteLiveEntriesBetweenOneEntry, DeleteLiveEntriesBetween, DeleteLiveEntriesBetweenDeletesBlobs, DeleteLiveEntriesBetweenEmptyCache, DeleteLiveEntriesBetweenNoMatchingEntries, DeleteLiveEntriesBetweenWithCorruptSize, UpdateEntryLastUsedByKeySuccess, UpdateEntryLastUsedByKeyOnNonExistentEntry, UpdateEntryLastUsedByKeyOnDoomedEntry, UpdateEntryLastUsedByKeyNonExistentWithIndex, OpenEntryCheckSumError, WriteAndReadData, BlobCheckSum, ReadEntryDataInvalidDataSizeMismatch, ReadEntryDataCheckSumError, ReadEntryDataInvalidDataRangeOverflow, TrimOverlappingBlobsInvalidDataSizeMismatch, TrimOverlappingBlobsCheckSumError, TrimOverlappingBlobsInvalidDataRangeOverflow, TruncateExistingBlobsInvalidDataSizeMismatch, TruncateExistingBlobsInvalidDataRangeOverflow, WriteEntryDataInvalidArgument, WriteEntryDataInvalidDataBodyEndMismatch, ReadEntryDataInvalidArgument, OverwriteEntryData, AppendEntryData, TruncateEntryData, TruncateWithNullBuffer, TruncateOverlappingMultipleBlobs, TruncateMultipleBlobsWithZeroLengthWrite, OverwriteMultipleBlobsWithoutTruncate, WriteToDoomedEntry, WriteEntryDataNotFound, WriteEntryDataNullBufferNoTruncate, WriteEntryDataZeroLengthBufferNoTruncate, TruncateWithNullBufferExtendingBody, ExtendWithNullBufferNoTruncate, WriteEntryDataComplexOverlap, WriteEntryDataWithMultipleBuffers, WriteEntryDataCreatesNew, WriteEntryDataCreatesNewDoomed, SparseRead, GetEntryAvailableRangeNoData, GetEntryAvailableRangeNoOverlap, GetEntryAvailableRangeFullOverlap, GetEntryAvailableRangeQueryEndsInData, GetEntryAvailableRangeQueryStartsInData, GetEntryAvailableRangeQueryContainsData, GetEntryAvailableRangeContained, GetEntryAvailableRangeContiguousBlobs, GetEntryAvailableRangeNonContiguousBlobs, GetEntryAvailableRangeMultipleBlobsStopsAtGap, OpenNextEntryEmptyCache, OpenNextEntrySingleEntry, OpenNextEntryMultipleEntries, OpenNextEntrySkipsDoomed, InitializeCallbackNotRunOnStoreDestruction, CreateEntryCallbackNotRunOnStoreDestruction, OpenEntryCallbackNotRunOnStoreDestruction, OpenOrCreateEntryCallbackNotRunOnStoreDestruction, DoomEntryCallbackNotRunOnStoreDestruction, DeleteDoomedEntryCallbackNotRunOnStoreDestruction, DeleteLiveEntryCallbackNotRunOnStoreDestruction, DeleteAllEntriesCallbackNotRunOnStoreDestruction, OpenNextEntryCallbackNotRunOnStoreDestruction, DeleteLiveEntriesBetweenCallbackNotRunOnStoreDestruction, UpdateEntryLastUsedByKeyCallbackNotRunOnStoreDestruction, UpdateLastUsedByResIdCallbackNotRunOnStoreDestruction, UpdateEntryHeaderAndLastUsedCallbackNotRunOnStoreDestruction, WriteDataCallbackNotRunOnStoreDestruction, ReadDataCallbackNotRunOnStoreDestruction, CalculateSizeOfEntriesBetween, CalculateSizeOfEntriesBetweenOverflow, CalculateSizeOfEntriesBetweenExcludesDoomed, GetEntryAvailableRangeCallbackNotRunOnStoreDestruction, CalculateSizeOfEntriesBetweenCallbackNotRunOnStoreDestruction, ShouldStartEvictionReturnsTrueWhenSizeExceedsHighWatermark, StartEvictionReducesSizeToLowWatermark, StartEvictionWithConsolidatedInMemoryIndexDoesNotCorruptSize, StartEvictionExcludesGivenKeys, ShouldStartEvictionReturnsFalseWhileInProgress, IndexState, IndexReloads, LoadIndexOnInitFeature, IndexLoadNotInitializedFailure, SimulateDbFailureInitializationFailure, SimulateDbFailure, AfterRazeAndPoisoned, ShouldStartEvictionReturnsFalseAfterRazeAndPoisoned, GetEvictionUrgency, IdleTimeEviction, IdleTimeEvictionAbortsDuringEviction, EvictionPausesOnAbortFlagSet, ResumeEvictionCanBePaused, ResumeEvictionRespectsExcludedResIds, ResumeEvictionHandlesModifiedEntrySize, ResumeEvictionDatabaseError, ResumePendingEvictionInternalNotFound, ResumePendingEvictionDoomedEntry, ResumeEvictionWithMultipleShardsBiasedToShardZero, ResumeEvictionWithMultipleShards, IdleTimeResumeEvictionAbortsDuringEviction, ResumeEvictionSyncFinishOnAbortFlagSet, DoomEntryWhileIndexLoading, DoomedEntryBeforeIndexLoadNotIncorrectlyCleanedUp, DoomEntryRecoversIndexOnDbFailure, DoomEntryRecoversIndexOnNotFound, DoomedEntryDuringEvictionRemovedFromIndexAfterReturn, InMemoryIndexDuringResumePendingEviction, DoomEntryDbFailureEvictionRace, SetAndGetEntryInMemoryData, StartEvictionEvictsLargerEntriesFirst, StartEvictionEvictsOlderEntriesFirstSizeAndPriorityAwareEviction, StartEvictionEvictsOlderEntriesFirstLeastRecentlyUsedEviction, StartEvictionPrioritizesHighPriorityEntries, StartEvictionPrioritizesHighPriorityEntriesWithConsolidatedIndex, EvictionCollectsMetadata, SecondEvictionUsesInMemoryIndex, InMemoryEvictionRespectsPriority, InMemoryEvictionRespectsExcludedResIds, DetectAndFixEntryCountMetadataInconsistency, DetectAndFixTotalSizeMetadataInconsistency.
//! - `SqlPersistentStoreWriteEntryTest` (11): Success, SuccessCreateNew, SuccessCreateNewDoomed, NonExistentEntry, DoomedEntry, HeaderReplace, HeaderGrow, HeaderShrink, BytesUsageMismatchCorruptionDetectedAndRolledBack, BodyEndMismatchCorruptionDetectedAndRolledBack, MultipleBuffers.
//! - `SqlPersistentStoreWalModeTest` (4): WalCheckpoint, WalCheckpointSerial, WalCheckpointMultipleShards, WalCheckpointSerialMultipleShards.
//! - `SqlPersistentStoreIncrementalVacuumTest` (5): EnableIncrementalVacuum, RunIncrementalVacuum, DoNotRunIncrementalVacuumWhenActive, AbortIncrementalVacuum, RunIncrementalVacuumPreservesRemainingEntries.
//! - `SqlPersistentStoreSharedCacheTest` (13): MoveBlobsToSharedCache, DeleteDoomedEntryDeletesSharedCacheResource, MaybeRunCleanupDoomedEntriesDeletesSharedCacheResource, DeleteLiveEntryDeletesSharedCacheResource, DeleteLiveEntriesBetweenDeletesSharedCacheResource, EvictionDeletesSharedCacheResource, ResumePendingEvictionDeletesSharedCacheResource, OpenEntryPopulatesSharedCacheHandles, OpenOrCreateEntryPopulatesSharedCacheHandles, OpenEntryDeletesEntryAndReturnsNotFoundOnSharedCacheFailure, OpenOrCreateEntryRecreatesEntryOnSharedCacheFailure, OpenEntryGetCacheByDbIdFailure, OpenOrCreateEntryGetCacheByDbIdFailure.
//!
//! The store's own logic is tested in `store_tests`, with a fake shard. Those
//! tests are not the C++ tests above.
//!
//! ## Differences from the C++
//!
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
