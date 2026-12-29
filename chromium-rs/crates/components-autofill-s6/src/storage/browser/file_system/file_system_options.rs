// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `storage/browser/file_system/file_system_options.h` and `.cc`.

/// `FileSystemOptions::ProfileMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProfileMode {
    /// `PROFILE_MODE_NORMAL`.
    #[default]
    Normal = 0,
    /// `PROFILE_MODE_INCOGNITO`.
    Incognito = 1,
}

/// `FileSystemOptions`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileSystemOptions {
    profile_mode: ProfileMode,
    force_in_memory: bool,
    additional_allowed_schemes: Vec<String>,
}

impl FileSystemOptions {
    /// `profile_mode` says if the profile is in incognito mode. A file system is
    /// created in memory when it is incognito, and it can be forced to be in
    /// memory with `force_in_memory`, which is only for testing.
    /// `additional_allowed_schemes` are schemes allowed to access the file system
    /// API in addition to "http" and "https".
    pub fn new(
        profile_mode: ProfileMode,
        force_in_memory: bool,
        additional_allowed_schemes: Vec<String>,
    ) -> Self {
        Self {
            profile_mode,
            force_in_memory,
            additional_allowed_schemes,
        }
    }

    /// Returns true if it is running in the incognito mode.
    pub fn is_incognito(&self) -> bool {
        self.profile_mode == ProfileMode::Incognito
    }

    /// Returns true if the file system is in memory.
    pub fn is_in_memory(&self) -> bool {
        self.force_in_memory || self.is_incognito()
    }

    /// Returns the schemes that are allowed to access the file system API in
    /// addition to "http" and "https".
    pub fn additional_allowed_schemes(&self) -> &[String] {
        &self.additional_allowed_schemes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_memory_when_incognito_or_forced() {
        let normal = FileSystemOptions::new(ProfileMode::Normal, false, vec![]);
        assert!(!normal.is_incognito());
        assert!(!normal.is_in_memory());
        let incognito = FileSystemOptions::new(ProfileMode::Incognito, false, vec![]);
        assert!(incognito.is_incognito());
        assert!(incognito.is_in_memory());
        let forced = FileSystemOptions::new(ProfileMode::Normal, true, vec![]);
        assert!(!forced.is_incognito());
        assert!(forced.is_in_memory());
    }

    #[test]
    fn keeps_additional_schemes() {
        let options = FileSystemOptions::new(ProfileMode::Normal, false, vec!["file".to_owned()]);
        assert_eq!(options.additional_allowed_schemes(), ["file".to_owned()]);
    }
}
