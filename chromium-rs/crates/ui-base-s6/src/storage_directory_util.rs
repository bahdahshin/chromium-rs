// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Paths of the WebStorage directories. Port of
//! `storage/browser/quota/storage_directory_util.{h,cc}`.

use std::path::{Path, PathBuf};

use components_services_s1::storage::buckets::bucket_locator::BucketLocator;
use components_services_s3::storage_constants::{
    BACKGROUND_FETCH_DIRECTORY, CACHE_STORAGE_DIRECTORY, FILE_SYSTEM_DIRECTORY,
    INDEXED_DB_DIRECTORY, SCRIPT_CACHE_DIRECTORY, WEB_STORAGE_DIRECTORY,
};
use sql_s1::quota_client_type::QuotaClientType;

/// Constructs the path where `bucket` data is persisted to disk for
/// partitioned storage, given a `profile_path`.
pub fn create_bucket_path(profile_path: &Path, bucket: &BucketLocator) -> PathBuf {
    profile_path
        .join(WEB_STORAGE_DIRECTORY)
        .join(bucket.id.get_unsafe_value().to_string())
}

/// Constructs the path where `client_type` data for a `bucket` is persisted to
/// disk for partitioned storage, given a `profile_path`.
pub fn create_client_bucket_path(
    profile_path: &Path,
    bucket: &BucketLocator,
    client_type: QuotaClientType,
) -> PathBuf {
    let bucket_directory = create_bucket_path(profile_path, bucket);
    let directory = match client_type {
        QuotaClientType::FileSystem => FILE_SYSTEM_DIRECTORY,
        QuotaClientType::IndexedDatabase => INDEXED_DB_DIRECTORY,
        QuotaClientType::BackgroundFetch => BACKGROUND_FETCH_DIRECTORY,
        QuotaClientType::ServiceWorkerCache => CACHE_STORAGE_DIRECTORY,
        QuotaClientType::ServiceWorker => SCRIPT_CACHE_DIRECTORY,
    };
    bucket_directory.join(directory)
}
