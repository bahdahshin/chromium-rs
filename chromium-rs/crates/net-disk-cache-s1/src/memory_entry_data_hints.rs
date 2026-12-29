// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/memory_entry_data_hints.h`: the hint flags of a
//! disk cache entry. They are kept in a 2-bit field, so there are at most two
//! hints.

/// `HINT_UNUSABLE_PER_CACHING_HEADERS`: the caching headers say that the entry
/// cannot be used (unless the load flags ignore them). It is expired and has
/// nothing that permits validation.
pub const HINT_UNUSABLE_PER_CACHING_HEADERS: u8 = 1 << 0;

/// `HINT_HIGH_PRIORITY`: the entry is cached with priority, so the eviction
/// policy is less likely to evict it.
pub const HINT_HIGH_PRIORITY: u8 = 1 << 1;
