// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the shared HTTP headers in Chromium's `net/http/` and
//! `net/disk_cache/`, with their `.cc` files.
//!
//! ## C++ files covered
//!
//! - `net/http/http_vary_data.{h,cc}`
//! - `net/http/http_request_info.{h,cc}`
//! - `net/http/http_raw_request_headers.{h,cc}`
//! - `net/http/http_response_info.{h,cc}`
//! - `net/http/http_transaction.{h,cc}`
//! - `net/http/http_transaction_factory.h`
//! - `net/http/alternate_protocol_usage.h`
//! - `net/ssl/ssl_connection_status_flags.h`
//! - `net/disk_cache/disk_cache.{h,cc}` (interfaces, result types,
//!   `CacheCreator`, `TrivialFileOperations`, `CreateCacheBackend`)
//! - `net/disk_cache/backend_cleanup_tracker.{h,cc}`
//! - `net/disk_cache/cache_file.h`
//! - `net/disk_cache/cache_encryption_delegate.h`
//! - `net/disk_cache/trivial_cache_entry_hasher.{h,cc}`
//!
//! ## Not ported
//!
//! - The cache backends: `BackendImpl` (blockfile), `SimpleBackendImpl`,
//!   `SqlBackendImpl` and `MemBackendImpl`. `CacheCreator` gets them through
//!   `BackendCreator`, and the SQL and shared-cache paths are not ported.
//! - `BasicCacheFile` and the `base::File` / `base::SimpleFileEnumerator`
//!   code. The file system is the `FileSystem` trait.
//! - `simple_util`, `cache_util` (`CleanupDirectory`) and the
//!   `SharedCacheClientRemote` interface.
//! - `ApplicationStatusListenerGetter` (Android only).
//! - The X509 certificate, signed certificate timestamp and SSL private key
//!   pickle code. They are behind traits in `http_response_info.rs` and
//!   `external.rs`.
//! - The `BoringSSL` cipher lookup and the `TransportInfo` and
//!   `WebSocketHandshakeStreamCreateHelper` implementations (traits only).
//! - `DCHECK`s and the sequence checks of `TrivialFileOperations`.
//!
//! ## Tests not ported
//!
//! - The `disk_cache` unit tests that need a real backend or the file system.
//!   `CacheCreator` is tested with a fake backend.
//!
//! The tests of `http_response_info_unittest.cc` use a stand-in certificate,
//! and those of `http_vary_data_unittest.cc` a stand-in digest.
//!
//! ## Differences from the C++
//!
//! - Strings and keys are `Vec<u8>` or `&[u8]`, not `std::string`.
//! - `CacheCreator` is shared with `Rc<RefCell<_>>`. It is freed when the
//!   last callback is dropped, not by `delete this`.
//! - Raw pointers and `scoped_refptr` are `Box`, `Rc` and `Arc`. `EntryResult`
//!   closes its entry in `Drop`.
//! - `BackendCleanupTracker` keeps its registry in a `thread_local`. Callbacks
//!   run on the thread that created them. The C++ registry is process-wide, so
//!   unlike there, a directory must be used on one thread only.
//! - `base::ByteSize` values are `i64` byte counts.
//! - Pickles are read through `PickleIterator`, and a damaged pickle returns
//!   an error and never panics. A pickled proxy chain string must be UTF-8.
//! - A null headers pointer persists as an empty raw header block, where C++
//!   dereferences it.
//! - `DCHECK`s are not checked. The `CHECK` that a disk cache has no
//!   post-cleanup callback becomes an error return.

pub mod alternate_protocol_usage;
pub mod backend_cleanup_tracker;
pub mod cache_encryption_delegate;
pub mod cache_file;
pub mod disk_cache;
pub mod external;
pub mod http_raw_request_headers;
pub mod http_request_info;
pub mod http_response_info;
pub mod http_transaction;
pub mod http_transaction_factory;
pub mod http_vary_data;
pub mod ssl_connection_status_flags;
pub mod trivial_cache_entry_hasher;
