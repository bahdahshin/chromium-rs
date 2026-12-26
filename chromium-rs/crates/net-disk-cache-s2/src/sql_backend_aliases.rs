// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/sql/sql_backend_aliases.h`.
//!
//! The C++ `base::StrongAlias<Tag, T>` types are newtypes here. Each has the
//! value in its field `0` and a `value()` getter.

/// Defines a newtype that stands for `base::StrongAlias<Tag, T>`.
macro_rules! strong_alias {
    ($(#[$meta:meta])* $name:ident, $inner:ty) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(pub $inner);

        impl $name {
            /// The wrapped value, `StrongAlias::value()`.
            pub const fn value(self) -> $inner {
                self.0
            }
        }
    };
}

strong_alias!(
    /// `SqlPersistentStoreResId`.
    SqlPersistentStoreResId,
    i64
);

strong_alias!(
    /// `SqlPersistentStoreShardId`.
    SqlPersistentStoreShardId,
    u8
);

strong_alias!(
    /// `SqlSharedCacheDbId`.
    SqlSharedCacheDbId,
    i64
);

strong_alias!(
    /// `SqlSharedCacheRowId`.
    SqlSharedCacheRowId,
    i64
);

/// `SqlSharedCacheResourceId`: the database and the row of a resource.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SqlSharedCacheResourceId {
    pub db_id: SqlSharedCacheDbId,
    pub row_id: SqlSharedCacheRowId,
}

strong_alias!(
    /// `SqlSharedCacheUrlHash`.
    SqlSharedCacheUrlHash,
    i32
);

strong_alias!(
    /// `CacheEntryKeyHash`.
    CacheEntryKeyHash,
    i32
);

strong_alias!(
    /// `MemoryEntryDataHints`.
    MemoryEntryDataHints,
    u8
);
