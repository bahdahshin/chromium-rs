// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/device_signals/core/system_signals/platform_delegate.{h,cc}`.
//!
//! `base::FilePath` is [`FilePath`], which holds the bytes of the path. The
//! Linux comparator is the byte order of those bytes. The Windows and Apple
//! branches of the comparator are not ported.

use std::collections::{BTreeMap, BTreeSet};

/// `base::FilePath`, as the bytes of the path.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FilePath(pub Vec<u8>);

/// `device_signals::CustomFilePathComparator`, as used on Linux: the file system
/// is case sensitive, so the paths compare as bytes.
pub fn custom_file_path_less(a: &FilePath, b: &FilePath) -> bool {
    a < b
}

/// `device_signals::FilePathMap`.
pub type FilePathMap<T> = BTreeMap<FilePath, T>;

/// `device_signals::FilePathSet`.
pub type FilePathSet = BTreeSet<FilePath>;

/// `PlatformDelegate::ProductMetadata`. The strings are bytes, as a `std::string`
/// holds them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProductMetadata {
    /// `name`.
    pub name: Option<Vec<u8>>,
    /// `version`.
    pub version: Option<Vec<u8>>,
}

/// `PlatformDelegate::SigningCertificatesPublicKeys`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SigningCertificatesPublicKeys {
    /// `hashes`: the public key SHA256 hashes of the certificates.
    pub hashes: Vec<Vec<u8>>,
    /// `is_os_verified`: applies to the leaf certificate.
    pub is_os_verified: bool,
    /// `subject_name`: applies to the leaf certificate.
    pub subject_name: Option<Vec<u8>>,
}

/// `device_signals::PlatformDelegate`. The methods with a default body are
/// the ones that the C++ base class implements as `nullopt`.
pub trait PlatformDelegate {
    /// `PathIsReadable`.
    fn path_is_readable(&self, file_path: &FilePath) -> bool;

    /// `DirectoryExists`.
    fn directory_exists(&self, file_path: &FilePath) -> bool;

    /// `ResolveFilePath`: returns the absolute path, or `None` when no file system
    /// item is at the end of the path.
    fn resolve_file_path(&mut self, file_path: &FilePath) -> Option<FilePath>;

    /// `AreExecutablesRunning`: for each path, whether a running process was
    /// spawned from that file.
    fn are_executables_running(&mut self, file_paths: &FilePathSet) -> FilePathMap<bool>;

    /// `GetProductMetadata`: product metadata for `file_path`. The base class
    /// returns `nullopt`.
    fn get_product_metadata(&mut self, file_path: &FilePath) -> Option<ProductMetadata> {
        let _ = file_path;
        None
    }

    /// `GetSigningCertificatesPublicKeys`: the public key hashes of the
    /// certificates that signed the executable at `file_path`. The base class
    /// returns `nullopt`, which is unsupported on the platform.
    fn get_signing_certificates_public_keys(
        &mut self,
        file_path: &FilePath,
    ) -> Option<SigningCertificatesPublicKeys> {
        let _ = file_path;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake;

    impl PlatformDelegate for Fake {
        fn path_is_readable(&self, _file_path: &FilePath) -> bool {
            true
        }
        fn directory_exists(&self, _file_path: &FilePath) -> bool {
            false
        }
        fn resolve_file_path(&mut self, file_path: &FilePath) -> Option<FilePath> {
            Some(file_path.clone())
        }
        fn are_executables_running(&mut self, file_paths: &FilePathSet) -> FilePathMap<bool> {
            file_paths
                .iter()
                .map(|path| (path.clone(), false))
                .collect()
        }
    }

    #[test]
    fn comparator_is_case_sensitive_bytes() {
        let upper = FilePath(b"/A".to_vec());
        let lower = FilePath(b"/a".to_vec());
        assert!(custom_file_path_less(&upper, &lower));
        assert!(!custom_file_path_less(&lower, &upper));
        assert!(!custom_file_path_less(&lower, &lower));
    }

    #[test]
    fn comparator_uses_bytes_that_are_not_utf8() {
        let high = FilePath(vec![0xff]);
        let low = FilePath(vec![0x7f, 0x80]);
        assert!(custom_file_path_less(&low, &high));
    }

    #[test]
    fn default_metadata_and_keys_are_none() {
        let mut fake = Fake;
        let path = FilePath(b"/bin/sh".to_vec());
        assert_eq!(None, fake.get_product_metadata(&path));
        assert_eq!(None, fake.get_signing_certificates_public_keys(&path));
        assert_eq!(Some(path.clone()), fake.resolve_file_path(&path));
        assert!(fake.path_is_readable(&path));
        assert!(!fake.directory_exists(&path));
    }

    #[test]
    fn running_executables_map_each_path() {
        let mut fake = Fake;
        let set: FilePathSet = [FilePath(b"/x".to_vec())].into_iter().collect();
        let map = fake.are_executables_running(&set);
        assert_eq!(Some(&false), map.get(&FilePath(b"/x".to_vec())));
        assert_eq!(1, map.len());
    }
}
