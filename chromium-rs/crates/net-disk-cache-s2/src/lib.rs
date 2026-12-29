// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these Chromium files:
//!
//! - `net/disk_cache/net_log_parameters.h` and `.cc`
//! - `net/disk_cache/simple/simple_entry_format.h` and `.cc`
//! - `net/disk_cache/simple/simple_histogram_enums.h`
//! - `net/disk_cache/sql/sql_backend_aliases.h`
//! - `net/disk_cache/sql/cache_entry_key.h` and `.cc`
//! - `net/disk_cache/sql/entry_write_buffer.h` and `.cc`
//! - `net/disk_cache/sql/sql_backend_constants.h`
//! - `net/disk_cache/sql/sql_read_cache_memory_monitor.h` and `.cc`
//! - `net/cookies/cookie_access_delegate.h` and `.cc`
//! - `net/cookies/cookie_partition_key_collection.h` and `.cc`
//! - `net/cookies/cookie_deletion_info.h` and `.cc`
//! - `net/cookies/cookie_store.h` and `.cc`
//! - `net/cookies/static_cookie_policy.h` and `.cc`
//!
//! ## Not ported
//!
//! - `CookieChangeDispatcher` is in `net/cookies/cookie_change_dispatcher.h`,
//!   which no crate has. `CookieStore::get_change_dispatcher` returns a
//!   `&mut dyn CookieChangeDispatcher`, and that trait has no methods here.
//! - `CookieStore::CookieStore()` reads `kCookieProcessBoundEncryptOnlyImportant`
//!   so that the experiment group is assigned at start-up. Nothing here reads it.
//! - `CookiePartitionKeyCollection`'s `PrivateTag` constructor is not a separate
//!   constructor. The struct literal sets the same state.
//! - Copy, move and destructor functions of the C++ classes are Rust's own
//!   (`Clone`, moves and `Drop`), so they have no function here.
//!
//! ## Tests not ported
//!
//! All the tests of the five C++ unit test files are ported:
//! `cache_entry_key_unittest.cc`, `entry_write_buffer_unittest.cc`,
//! `cookie_deletion_info_unittest.cc`, `cookie_partition_key_collection_unittest.cc`
//! and `static_cookie_policy_unittest.cc`. The `ResourceUrlAccess` test runs
//! once with the feature enabled and once disabled. The `BASE_EXPECT_DEATH`
//! checks are `#[should_panic]` tests.
//!
//! ## Differences from the C++
//!
//! - `CacheEntryKey::new` takes the feature list. The C++ reads the global
//!   feature state when the key is built. The `CHECK`s of `resource_url()` and
//!   `resource_url_hash()` use the state stored when the key was built.
//! - `base::PersistentHash` is the SuperFastHash of `base/third_party`. It is
//!   written in `cache_entry_key.rs`, since no crate has it.
//! - The net-log value of an entry's key is a `Value` string, which holds UTF-8.
//!   Key bytes that are not UTF-8 are replaced with U+FFFD.
//! - `CacheEntryKey` holds its key as a `String`, so a key must be UTF-8. The
//!   C++ key is a `std::string` that may hold any bytes. Keys made from URLs
//!   are ASCII.
//! - `MonitoredVectorIOBuffer` gives back at most `i32::MAX` bytes to the
//!   monitor, since `ReleaseBytes` takes an `int`.
//! - Moves of `EntryWriteBuffer` are Rust moves. The tests check the moved-from
//!   state with `std::mem::take`, which leaves the same default value.
//! - The `CookieStore` methods are trait methods. The state of the C++ base
//!   class is `CookieStoreBase`. The callbacks are boxed closures. The
//!   non-virtual methods are provided trait methods.
//! - `StaticCookiePolicy::can_access_cookies`, `CookieDeletionInfo::matches` and
//!   `CookieDeletionInfo::single_matching_registrable_domain` take a `CookieEnv`
//!   for the URL functions, the public suffix list and the feature list.
//! - `CookiePartitionKeyCollection` keeps its keys in a `BTreeSet`, which has
//!   the same ordering as `base::flat_set`.
//! - `operator<<` of `CookiePartitionKeyCollection` is the `Display` trait.
//! - The disk structs of `simple_entry_format` are `repr(C)` with no padding,
//!   and their sizes are checked at compile time.
//! - `DCHECK`s are `debug_assert!`s. `CHECK`s are `assert!`s, with a `# Panics`
//!   note.

pub mod cache_entry_key;
pub mod cookie_access_delegate;
pub mod cookie_deletion_info;
pub mod cookie_partition_key_collection;
pub mod cookie_store;
pub mod entry_write_buffer;
pub mod net_log_parameters;
pub mod simple_entry_format;
pub mod simple_histogram_enums;
pub mod sql_backend_aliases;
pub mod sql_backend_constants;
pub mod sql_read_cache_memory_monitor;
pub mod static_cookie_policy;

#[cfg(test)]
mod test_support;
