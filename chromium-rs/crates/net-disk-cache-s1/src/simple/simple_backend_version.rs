// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/simple/simple_backend_version.h`: the versions of
//! the simple cache's on-disk format.
//!
//! Rules for upgrades: every change of the on-disk format requires updating
//! `SIMPLE_VERSION`. Update `SIMPLE_INDEX_FILE_VERSION`,
//! `SIMPLE_SPARSE_ENTRY_VERSION` or `SIMPLE_ENTRY_VERSION_ON_DISK` for the
//! upgraded format. Upgrades run on backend start. If an upgrade is not
//! implemented from `SIMPLE_VERSION - 1`, the whole cache directory is cleared.

/// `kSimpleVersion`: the version for the fake index file.
pub const SIMPLE_VERSION: u32 = 9;

/// `kSimpleIndexFileVersion`: the version of the index file.
pub const SIMPLE_INDEX_FILE_VERSION: u32 = 9;

/// `kMinSimpleIndexFileVersionSupported`: the minimum index file version that
/// can be upgraded.
pub const MIN_SIMPLE_INDEX_FILE_VERSION_SUPPORTED: u32 = 8;

/// `kSimpleSparseEntryVersion`: the version of the sparse entry file.
pub const SIMPLE_SPARSE_ENTRY_VERSION: u32 = 9;

/// `kSimpleEntryVersionOnDisk`: the version of the entry files as written to
/// disk.
pub const SIMPLE_ENTRY_VERSION_ON_DISK: u32 = 5;
