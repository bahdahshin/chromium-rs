// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_cache.{h,cc}`, `net/base/does_url_match_filter.{h,cc}`
//! and `net/http/http_network_layer.{h,cc}`.
//!
//! ## C++ files covered
//!
//! - `net/http/http_cache.{h,cc}`
//! - `net/base/does_url_match_filter.{h,cc}`
//! - `net/http/http_network_layer.{h,cc}`
//!
//! ## State
//!
//! Every function was compared with the C++. The parts that need the cache
//! transaction, the writers or the Android code are not ported (see below), so
//! most of the C++ tests are not either.
//!
//! ## Not ported
//!
//! - `HttpCache::Transaction` (`net/http/http_cache_transaction.{h,cc}`). The
//!   cache calls it through the [`CacheTransaction`] trait, and the caller
//!   supplies the transaction type through [`CacheTransactionFactory`].
//! - `HttpCache::Writers` (`net/http/http_cache_writers.{h,cc}`), through the
//!   [`Writers`] and [`WritersFactory`] traits.
//! - `net::NoVarySearchCache` and `NoVarySearchCacheStorage`, through the
//!   [`NoVarySearchCache`], [`NoVarySearchCacheStorage`] and
//!   [`NoVarySearchCacheFactory`] traits. The file operations are
//!   [`NoVarySearchCacheStorageFileOperations`].
//! - `HttpNetworkSession` and `HttpNetworkTransaction`. The session is a
//!   type parameter of [`HttpNetworkLayer`], and the transactions come from
//!   [`NetworkTransactionFactory`].
//! - The Android status listener of the disk cache backend.
//! - The tracing (`TRACE_EVENT`) and the `DCHECK`s.
//! - `HttpCache::kSingleKeyPrefix` and `kSingleKeySeparator`. They are
//!   declared in the header but never defined or used.
//! - `QuicServerInfoFactoryAdaptor`, which the header only forward-declares.
//!
//! ## Tests not ported
//!
//! 425 of the 458 tests of `http_cache_unittest.cc` (about 21,000 lines) are
//! not ported. Almost all of them run real transactions through the mock
//! network and `MockHttpCache`, so they need `http_cache_transaction.cc`.
//! Counts by fixture, with the reason:
//!
//! - Transaction and network behaviour, needing `HttpCache::Transaction`
//!   and the mock network: `HttpCacheTest` (160 of its 174), `HttpCacheRangeGetTest`
//!   (81), `HttpCacheSimpleGetTest` (72), `HttpCacheGetTest` (27),
//!   `HttpCacheETagGetTest` (4), `HttpCacheUnknownRangeGetTest` (6),
//!   `HttpCacheTypicalHeadTest` (2), `HttpCacheTestWithMockTime` (4),
//!   `HttpCacheCredentialsTest` (7), `HttpCacheHugeResourceTest` (1).
//! - Writers and parallel writing or validation, needing `Writers`:
//!   part of `HttpCacheSimpleGetTest` and `HttpCacheRangeGetTest` above.
//! - POST, PUT, DELETE, PATCH and HEAD invalidation, needing the transaction:
//!   `HttpCacheSimplePostTest` (11), `HttpCacheSimpleHeadTest` (7),
//!   `HttpCacheSimplePutTest` (4), `HttpCacheSimpleDeleteTest` (5),
//!   `HttpCacheSimplePatchTest` (3).
//! - Stale-while-revalidate, zstd compression and encryption, which need the
//!   transaction and its filters: part of `HttpCacheTest`.
//! - `NoVarySearch`, needing `NoVarySearchCache` and its file operations:
//!   `HttpCacheNoVarySearchTest` (10),
//!   `HttpCacheNoVarySearchStaleEntryTest` (2),
//!   `HttpCacheNoVarySearchMockFileOperationsTest` (5).
//! - The early start of the backend, which needs real cache files on disk:
//!   `HttpCacheEarlyInitTest` (4), `HttpCacheEarlyInitTestCheckDiskTrue` (1),
//!   `HttpCacheEarlyInitTestCheckDiskFalse` (1). A new test covers the decision
//!   with a fake factory.
//! - Split cache keys with the real request path:
//!   `HttpCacheTestSplitCacheFeature` (3) and
//!   `HttpCacheTestSplitCacheFeatureEnabled` (5).
//!
//! Ported from `http_cache_unittest.cc`: all of `HttpCacheIOCallbackTest` (15),
//! `HttpCacheGenerateCacheKeyTest` (3) and `HttpSplitCacheKeyTest` (1), and 14
//! tests of `HttpCacheTest`: `CreateThenDestroy`, `SplitCacheEnabledByDefault`,
//! `SplitCacheEnabledByDefaultButOverridden`, `GetResourceURLFromHttpCacheKey`,
//! `GenerateCacheKeyUploadDataIdentifier`, `InvalidationFilterCap` and the eight
//! `SetMaxBytes` tests. The other Rust tests are new.
//!
//! ## Differences from the C++
//!
//! - All state is in one `CacheState` behind an `Rc<RefCell<_>>`. Work that
//!   arrives while the state is busy waits and runs when the state is free.
//! - Transaction callbacks and posted tasks run after the current cache
//!   function, not in the middle of it. They run in the C++ order, and what one
//!   does to the cache ends before the next one starts. The transaction's other
//!   methods are called in place. They must not call into the cache.
//! - `ActiveEntry` and the `PendingOp`s are `Rc`s. The active and doomed maps
//!   are in a registry that the cache and each entry share. An entry removes
//!   itself from the maps when its last `Rc` goes, as its C++ destructor does.
//!   If the registry is busy at that moment, the entry leaves a dead weak
//!   pointer, and the lookups skip it.
//! - A cache may be dropped in a callback. Work that still waits for it is
//!   then dropped too, as with the C++ weak pointers.
//! - Keys are `Vec<u8>`, not `std::string`, and the SHA-256 digest of a key
//!   comes from the `Sha256` trait.
//! - The process globals of C++ (`g_init_cache`, `g_enable_split_cache`) are
//!   per thread. The feature state is a `FeatureList` value that the cache
//!   owns, and the static functions take it as a parameter.
//! - `CHECK`s are asserts with a `# Panics` note, as C++ would crash. They
//!   are not enforced where the type already enforces them (a disk entry is
//!   never null) or where the cache is the owner (`CHECK(cache_)`).
//! - `HttpCache` does not implement `HttpTransactionFactory`. Its transactions
//!   are shared `Rc`s, so `create_transaction` returns a `TransactionRef`.
//! - `DefaultBackend::HasExistingFileToLoad` runs on the calling thread, not
//!   on a thread-pool task.
//! - Callbacks and tasks are called with `TaskRunner` implementations that the
//!   caller provides.
//! - `GetBackend`, `GetSession` and `network_layer()` return shared handles or
//!   run a closure, because the cache cannot hand out borrows of its state.
//! - The `LOG(WARNING)` in `SetMaxBytes`, for a backend that could not be
//!   found, is not ported. The other `LOG`s and the `DCHECK` messages are not
//!   ported either.
//!
//! The `ActiveEntry` queues, dooming, pending operations and cache key
//! generation are ported, and so are the three `ActiveEntry` functions that
//! remove an entry from the maps: `ActiveEntry::finalize_doomed`,
//! `ActiveEntry::deactivate` and `ActiveEntry::slow_deactivate`. The
//! writers contract is documented on the [`Writers`] trait.

pub mod does_url_match_filter;
pub mod http_cache;
pub mod http_network_layer;

pub use does_url_match_filter::{does_url_match_filter, UrlFilterType};
pub use http_cache::*;
pub use http_network_layer::{HttpNetworkLayer, NetworkTransactionFactory};
