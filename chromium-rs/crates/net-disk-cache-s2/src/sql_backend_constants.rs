// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/sql/sql_backend_constants.h`.
//!
//! The file names are `&str`, since the C++ `FilePath::CharType` is `char` on
//! Linux.

use chromium_base::time::TimeDelta;

/// `kSqlBackendMaxFileRatioDenominator`.
pub const SQL_BACKEND_MAX_FILE_RATIO_DENOMINATOR: i32 = 8;
/// `kSqlBackendMaxSparseDataRatioDenominator`.
pub const SQL_BACKEND_MAX_SPARSE_DATA_RATIO_DENOMINATOR: i32 = 10;
/// `kSqlBackendMinFileSizeLimit`.
pub const SQL_BACKEND_MIN_FILE_SIZE_LIMIT: i64 = 5 * 1024 * 1024;

/// `kSqlBackendMetaTableKeyEntryCount`.
pub const SQL_BACKEND_META_TABLE_KEY_ENTRY_COUNT: &str = "EntryCount";
/// `kSqlBackendMetaTableKeyTotalSize`.
pub const SQL_BACKEND_META_TABLE_KEY_TOTAL_SIZE: &str = "TotalSize";
/// `kSqlBackendMetaTableKeySharedCacheEnabled`.
pub const SQL_BACKEND_META_TABLE_KEY_SHARED_CACHE_ENABLED: &str = "SharedCacheEnabled";

/// `kSqlBackendDatabaseFileNamePrefix`.
pub const SQL_BACKEND_DATABASE_FILE_NAME_PREFIX: &str = "sqldb";
/// `kSqlBackendDatabaseShard0FileName`.
pub const SQL_BACKEND_DATABASE_SHARD0_FILE_NAME: &str = "sqldb0";
/// `kSqlBackendFakeIndexFileName`.
pub const SQL_BACKEND_FAKE_INDEX_FILE_NAME: &str = "index";
/// `kSqlBackendFakeIndexPrefix`.
pub const SQL_BACKEND_FAKE_INDEX_PREFIX: &str = "SQLCache";

/// `kSqlBackendLowestSupportedDatabaseVersion`.
pub const SQL_BACKEND_LOWEST_SUPPORTED_DATABASE_VERSION: i32 = 8;
/// `kSqlBackendCurrentDatabaseVersion`.
pub const SQL_BACKEND_CURRENT_DATABASE_VERSION: i32 = 8;
/// `kSqlBackendCompatibleDatabaseVersion`.
pub const SQL_BACKEND_COMPATIBLE_DATABASE_VERSION: i32 = 8;

/// `kSqlBackendStaticResourceSize`.
pub const SQL_BACKEND_STATIC_RESOURCE_SIZE: i32 = 300;
/// `kSqlBackendStreamCount`.
pub const SQL_BACKEND_STREAM_COUNT: i32 = 2;

/// `kSqlBackendEvictionHighWaterMarkPermille`.
pub const SQL_BACKEND_EVICTION_HIGH_WATER_MARK_PERMILLE: i32 = 950;
/// `kSqlBackendIdleTimeEvictionHighWaterMarkPermille`.
pub const SQL_BACKEND_IDLE_TIME_EVICTION_HIGH_WATER_MARK_PERMILLE: i32 = 925;
/// `kSqlBackendEvictionLowWaterMarkPermille`.
pub const SQL_BACKEND_EVICTION_LOW_WATER_MARK_PERMILLE: i32 = 900;

/// `kSqlBackendPostInitializationTasksDelay`: one minute.
pub const SQL_BACKEND_POST_INITIALIZATION_TASKS_DELAY: TimeDelta = TimeDelta::from_minutes(1);

/// `kSqlDiskCacheBackendHistogramPrefix`.
pub const SQL_DISK_CACHE_BACKEND_HISTOGRAM_PREFIX: &str = "Net.SqlDiskCache.Backend.";

/// `kSqlBackendSharedCacheIndexFileName`.
pub const SQL_BACKEND_SHARED_CACHE_INDEX_FILE_NAME: &str = "shared_index";
/// `kSqlBackendSharedCacheIsolatedFileNamePrefix`.
pub const SQL_BACKEND_SHARED_CACHE_ISOLATED_FILE_NAME_PREFIX: &str = "shared_";
/// `kSqlBackendSharedCacheIsolatedMetaTableKeyNik`.
pub const SQL_BACKEND_SHARED_CACHE_ISOLATED_META_TABLE_KEY_NIK: &str = "nik_string";
