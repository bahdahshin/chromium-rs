// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/cache_storage/cache_storage_scheduler_types.h`.
//!
//! The types that the Cache Storage scheduler uses for its operations.

/// `CacheStorageSchedulerId`, a 64-bit identifier.
pub type CacheStorageSchedulerId = i64;

/// `CacheStorageSchedulerClient`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CacheStorageSchedulerClient {
    Cache = 0,
    Storage = 1,
}

/// `CacheStorageSchedulerMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CacheStorageSchedulerMode {
    Exclusive = 0,
    Shared = 1,
}

/// `CacheStorageSchedulerOp`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CacheStorageSchedulerOp {
    Delete = 0,
    GetAllMatched = 1,
    Has = 2,
    Init = 3,
    Keys = 4,
    Match = 5,
    MatchAll = 6,
    Open = 7,
    Put = 8,
    Size = 9,
    Test = 10,
    WriteIndex = 11,
    WriteSideData = 12,
}

/// `CacheStorageSchedulerPriority`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CacheStorageSchedulerPriority {
    Normal = 0,
    High = 1,
}
