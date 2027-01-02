// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/browser/api/storage/storage_area_namespace.h` and `.cc`:
//! the storage areas of chrome.storage.

use crate::settings_namespace::Namespace;

/// `StorageAreaNamespace`: the storage areas of chrome.storage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorageAreaNamespace {
    /// "local", i.e. chrome.storage.local.
    Local,
    /// "sync", i.e. chrome.storage.sync.
    Sync,
    /// "managed", i.e. chrome.storage.managed.
    Managed,
    /// "session", i.e. chrome.storage.session.
    Session,
    /// Not a storage area.
    Invalid,
}

/// `StorageAreaToString`.
///
/// # Panics
///
/// Panics for [`StorageAreaNamespace::Invalid`], as the C++ `NOTREACHED()`
/// does.
pub fn storage_area_to_string(storage_area: StorageAreaNamespace) -> &'static str {
    match storage_area {
        StorageAreaNamespace::Local => "local",
        StorageAreaNamespace::Sync => "sync",
        StorageAreaNamespace::Managed => "managed",
        StorageAreaNamespace::Session => "session",
        StorageAreaNamespace::Invalid => unreachable!("NOTREACHED: invalid storage area"),
    }
}

/// `StorageAreaToSettingsNamespace`. The session area has no settings
/// namespace and gives [`Namespace::Invalid`].
///
/// # Panics
///
/// Panics for [`StorageAreaNamespace::Invalid`], as the C++ `NOTREACHED()`
/// does.
pub fn storage_area_to_settings_namespace(storage_area: StorageAreaNamespace) -> Namespace {
    match storage_area {
        StorageAreaNamespace::Local => Namespace::Local,
        StorageAreaNamespace::Sync => Namespace::Sync,
        StorageAreaNamespace::Managed => Namespace::Managed,
        StorageAreaNamespace::Session => Namespace::Invalid,
        StorageAreaNamespace::Invalid => unreachable!("NOTREACHED: invalid storage area"),
    }
}

/// `StorageAreaFromString`. Any other text gives [`StorageAreaNamespace::Invalid`].
/// The comparison is exact, byte for byte.
pub fn storage_area_from_string(storage_area_string: &[u8]) -> StorageAreaNamespace {
    match storage_area_string {
        b"local" => StorageAreaNamespace::Local,
        b"sync" => StorageAreaNamespace::Sync,
        b"managed" => StorageAreaNamespace::Managed,
        b"session" => StorageAreaNamespace::Session,
        _ => StorageAreaNamespace::Invalid,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_string_names() {
        assert_eq!(storage_area_to_string(StorageAreaNamespace::Local), "local");
        assert_eq!(storage_area_to_string(StorageAreaNamespace::Sync), "sync");
        assert_eq!(
            storage_area_to_string(StorageAreaNamespace::Managed),
            "managed"
        );
        assert_eq!(
            storage_area_to_string(StorageAreaNamespace::Session),
            "session"
        );
    }

    #[test]
    fn settings_namespace_mapping() {
        assert_eq!(
            storage_area_to_settings_namespace(StorageAreaNamespace::Local),
            Namespace::Local
        );
        assert_eq!(
            storage_area_to_settings_namespace(StorageAreaNamespace::Sync),
            Namespace::Sync
        );
        assert_eq!(
            storage_area_to_settings_namespace(StorageAreaNamespace::Managed),
            Namespace::Managed
        );
        assert_eq!(
            storage_area_to_settings_namespace(StorageAreaNamespace::Session),
            Namespace::Invalid
        );
    }

    #[test]
    fn from_string() {
        assert_eq!(
            storage_area_from_string(b"local"),
            StorageAreaNamespace::Local
        );
        assert_eq!(
            storage_area_from_string(b"sync"),
            StorageAreaNamespace::Sync
        );
        assert_eq!(
            storage_area_from_string(b"managed"),
            StorageAreaNamespace::Managed
        );
        assert_eq!(
            storage_area_from_string(b"session"),
            StorageAreaNamespace::Session
        );
        assert_eq!(
            storage_area_from_string(b"Local"),
            StorageAreaNamespace::Invalid
        );
        assert_eq!(storage_area_from_string(b""), StorageAreaNamespace::Invalid);
        assert_eq!(
            storage_area_from_string(b"sync\0"),
            StorageAreaNamespace::Invalid
        );
    }
}
