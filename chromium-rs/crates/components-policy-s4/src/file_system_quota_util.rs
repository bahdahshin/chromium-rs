// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `storage/browser/file_system/file_system_quota_util.h`.
//!
//! The header is an abstract interface: `FileSystemQuotaUtil` has only pure
//! virtual methods. The classes it names (`FileSystemContext`,
//! `QuotaManagerProxy`, `QuotaReservation`, `BucketLocator`, `blink::StorageKey`
//! and `base::File::Error`) are in no crate of this port, so the trait takes
//! them as associated types. The implementations supply them.

use std::rc::Rc;

use storage_browser_s1::file_system_types::FileSystemType;

/// An abstract interface that provides common quota-related utility functions
/// for the file system quota client.
///
/// All the methods are synchronous. Each one must be called on the thread that
/// its name implies (the file task runner, or the UI thread for
/// [`FileSystemQuotaUtil::delete_cached_default_bucket`]).
pub trait FileSystemQuotaUtil {
    /// `storage::FileSystemContext`.
    type FileSystemContext: ?Sized;
    /// `storage::QuotaManagerProxy`.
    type QuotaManagerProxy: ?Sized;
    /// `storage::QuotaReservation`, the object that `scoped_refptr` holds.
    type QuotaReservation;
    /// `storage::BucketLocator`.
    type BucketLocator;
    /// `blink::StorageKey`.
    type StorageKey;
    /// `base::File::Error`.
    type FileError;

    /// Deletes the cached default bucket for `storage_key`. Called when the
    /// default bucket is deleted from the Quota service.
    fn delete_cached_default_bucket(&self, storage_key: &Self::StorageKey);

    /// Deletes the data on the bucket and reports the amount of deleted data to
    /// the quota manager via `proxy`.
    fn delete_bucket_data_on_file_task_runner(
        &self,
        context: &Self::FileSystemContext,
        proxy: &Self::QuotaManagerProxy,
        bucket_locator: &Self::BucketLocator,
        file_type: FileSystemType,
    ) -> Self::FileError;

    /// Cleans up the storage of the file system type. The C++ method does not
    /// return a value.
    fn perform_storage_cleanup_on_file_task_runner(
        &self,
        context: &Self::FileSystemContext,
        proxy: &Self::QuotaManagerProxy,
        file_type: FileSystemType,
    );

    /// The storage keys that have a default bucket for `file_type`.
    fn get_default_storage_keys_on_file_task_runner(
        &self,
        file_type: FileSystemType,
    ) -> Vec<Self::StorageKey>;

    /// The amount of data used for `bucket_locator`, for usage tracking.
    fn get_bucket_usage_on_file_task_runner(
        &self,
        file_system_context: &Self::FileSystemContext,
        bucket_locator: &Self::BucketLocator,
        file_type: FileSystemType,
    ) -> i64;

    /// Creates a new reservation object for `storage_key` and `file_type`.
    fn create_quota_reservation_on_file_task_runner(
        &self,
        storage_key: &Self::StorageKey,
        file_type: FileSystemType,
    ) -> Rc<Self::QuotaReservation>;
}
