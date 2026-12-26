// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/cache_entry_hasher.h`.
//!
//! `CacheEntryHasher` maps a key to the 64-bit hash that locates the entry on
//! disk. The trait is defined in `net-http-s4`, where the trivial hasher is
//! ported, and it is re-exported here.

pub use net_http_s4::trivial_cache_entry_hasher::CacheEntryHasher;
