// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/storage/public/cpp/constants.h` and `.cc`.
//!
//! The C++ constants are `base::FilePath::CharType` arrays. On Linux that is
//! `char`, so they are `&str` here, relative to a storage partition's root.

/// The base path where StorageBuckets data is persisted.
pub const WEB_STORAGE_DIRECTORY: &str = "WebStorage";

/// The path where service worker and cache storage data is persisted.
pub const SERVICE_WORKER_DIRECTORY: &str = "Service Worker";

/// The path where media license data is persisted, relative to the path of a
/// storage bucket. The value is the one that
/// `storage/browser/quota/quota_manager_impl.cc` gives to the same name. This
/// header declares the name, but the source tree does not define it here.
pub const MEDIA_LICENSE_DIRECTORY: &str = "Media Licenses";

/// The path where File System data is persisted for partitioned storage.
pub const FILE_SYSTEM_DIRECTORY: &str = "FileSystem";

/// The path where IndexedDB data is persisted for partitioned storage.
pub const INDEXED_DB_DIRECTORY: &str = "IndexedDB";

/// The path where BackgroundFetch data is persisted for partitioned storage.
pub const BACKGROUND_FETCH_DIRECTORY: &str = "BackgroundFetch";

/// The path where CacheStorage data is persisted for partitioned storage.
pub const CACHE_STORAGE_DIRECTORY: &str = "CacheStorage";

/// The path where ServiceWorker script data is persisted for partitioned
/// storage.
pub const SCRIPT_CACHE_DIRECTORY: &str = "ScriptCache";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_the_cpp_strings() {
        assert_eq!(WEB_STORAGE_DIRECTORY, "WebStorage");
        assert_eq!(SERVICE_WORKER_DIRECTORY, "Service Worker");
        assert_eq!(MEDIA_LICENSE_DIRECTORY, "Media Licenses");
        assert_eq!(FILE_SYSTEM_DIRECTORY, "FileSystem");
        assert_eq!(INDEXED_DB_DIRECTORY, "IndexedDB");
        assert_eq!(BACKGROUND_FETCH_DIRECTORY, "BackgroundFetch");
        assert_eq!(CACHE_STORAGE_DIRECTORY, "CacheStorage");
        assert_eq!(SCRIPT_CACHE_DIRECTORY, "ScriptCache");
    }
}
