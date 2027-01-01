// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `extensions/browser/api/file_system/saved_file_entry.{h,cc}`.

use std::path::PathBuf;

/// A file entry that a user has given an app permission to access. It is
/// serializable, so that it can be persisted to disk.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SavedFileEntry {
    /// The opaque id of this file entry.
    pub id: String,
    /// The path to a file entry that the app had permission to access.
    pub path: PathBuf,
    /// Whether or not the entry refers to a directory.
    pub is_directory: bool,
    /// The sequence number in the LRU of the file entry. The value 0 means
    /// that the entry is not in the LRU.
    pub sequence_number: i32,
}

impl SavedFileEntry {
    pub fn new(id: &str, path: PathBuf, is_directory: bool, sequence_number: i32) -> Self {
        Self {
            id: id.to_string(),
            path,
            is_directory,
            sequence_number,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_empty_and_not_in_the_lru() {
        let entry = SavedFileEntry::default();
        assert!(entry.id.is_empty());
        assert!(entry.path.as_os_str().is_empty());
        assert!(!entry.is_directory);
        assert_eq!(0, entry.sequence_number);
    }

    #[test]
    fn new_sets_every_field() {
        let entry = SavedFileEntry::new("id-1", PathBuf::from("/tmp/a.txt"), true, 7);
        assert_eq!("id-1", entry.id);
        assert_eq!(PathBuf::from("/tmp/a.txt"), entry.path);
        assert!(entry.is_directory);
        assert_eq!(7, entry.sequence_number);
    }
}
