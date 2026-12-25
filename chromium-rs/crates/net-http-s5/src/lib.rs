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
//! This crate has not been accepted. Nobody has compared it with the C++, three
//! `ActiveEntry` functions are missing, and only a few of the C++ tests are
//! ported.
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
//! The tests of `http_cache_unittest.cc` (21,000 lines) are not ported in
//! full. Most of them drive the transaction through a mock network layer, and
//! those are left out. The tests here cover the cache itself: the cache keys,
//! the URL of a key, the invalidation filters, the dooming and the creation of
//! the backend, with a fake transaction.
//!
//! ## Differences from the C++
//!
//! - All state is in one `CacheState` behind an `Rc<RefCell<_>>`. Work that
//!   arrives while the state is busy waits and runs when the state is free.
//! - Transaction callbacks and posted tasks run after the cache has finished
//!   its current operation, not in the middle of it. The transaction's other
//!   methods are called in place. They must not call into the cache.
//! - `ActiveEntry` and the `PendingOp`s are `Rc`s. The cache keeps weak
//!   references to the active entries, so an entry goes away when its last
//!   reference goes, as in C++.
//! - Keys are `Vec<u8>`, not `std::string`, and the SHA-256 digest of a key
//!   comes from the [`Sha256`] trait.
//! - The process globals of C++ (`g_init_cache`, `g_enable_split_cache`) are
//!   per thread. The feature state is a `FeatureList` value that the cache
//!   owns, and the static functions take it as a parameter.
//! - `FeatureList` has no "is overridden" query, so
//!   `SplitCacheFeatureEnableByDefault` treats a feature as overridden when its
//!   state differs from its default.
//! - `CHECK`s are not enforced: the code continues with the same behaviour
//!   as when the check passes.
//! - `HttpCache` does not implement `HttpTransactionFactory`. Its transactions
//!   are shared `Rc`s, so `create_transaction` returns a `TransactionRef`.
//! - `DefaultBackend::HasExistingFileToLoad` runs on the calling thread, not
//!   on a thread-pool task.
//! - Callbacks and tasks are called with `TaskRunner` implementations that the
//!   caller provides.
//! - `GetBackend`, `GetSession` and `network_layer()` return shared handles or
//!   run a closure, because the cache cannot hand out borrows of its state.
//!
//! The `ActiveEntry` queues, dooming, pending operations and cache key
//! generation are ported. The three `ActiveEntry` deactivation functions are
//! not, because the drop of the last `Rc` does their work. The writers contract
//! is documented on the [`Writers`] trait.

pub mod does_url_match_filter;
pub mod http_cache;
pub mod http_network_layer;

pub use does_url_match_filter::{does_url_match_filter, UrlFilterType};
pub use http_cache::*;
pub use http_network_layer::{HttpNetworkLayer, NetworkTransactionFactory};
