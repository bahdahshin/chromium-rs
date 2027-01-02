// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/media_galleries/mtp_device_object_enumerator.{h,cc}`.
//!
//! The C++ class is `MTPDeviceObjectEnumerator`. Here it is
//! [`MtpDeviceObjectEnumerator`], to follow Rust naming.

use std::path::PathBuf;

use chromium_base::time::Time;
use chromium_mojom::services::device::public::mojom::mtp_file_entry::{
    MtpFileEntry, MtpFileEntry_FileType,
};

/// Walks a list of directory file entries, with the same sequence of calls as
/// the C++ class. Call [`next`](Self::next) to move to an entry, then read its
/// size, type, time or id. Before the first call, and after the last entry, the
/// accessors give their empty values.
#[derive(Debug)]
pub struct MtpDeviceObjectEnumerator {
    /// List of directory file entries information.
    file_entries: Vec<MtpFileEntry>,
    /// Index into `file_entries`. Should only be used when `is_index_ready` is
    /// true.
    index: usize,
    /// Initially false. Set to true after `next` has been called.
    is_index_ready: bool,
}

impl MtpDeviceObjectEnumerator {
    /// `MTPDeviceObjectEnumerator(entries)`.
    pub fn new(entries: Vec<MtpFileEntry>) -> Self {
        Self {
            file_entries: entries,
            index: 0,
            is_index_ready: false,
        }
    }

    /// `Next()`: moves to the next entry and returns its file name. Returns an
    /// empty path if there are no more entries.
    pub fn next_entry(&mut self) -> PathBuf {
        if self.is_index_ready_and_in_range() {
            self.index += 1; // Normal traversal.
        } else if !self.is_index_ready {
            self.is_index_ready = true; // First time calling next().
        }
        if !self.has_more_entries() {
            return PathBuf::new();
        }
        PathBuf::from(&self.file_entries[self.index].file_name)
    }

    /// `Size()`: the size of the current entry, or 0 if there is no current
    /// entry.
    pub fn size(&self) -> i64 {
        if !self.is_index_ready_and_in_range() {
            return 0;
        }
        // The C++ field is int64_t, and the mojom field is u64 with the same bits.
        self.file_entries[self.index].file_size as i64
    }

    /// `IsDirectory()`: true if the current entry is a folder.
    pub fn is_directory(&self) -> bool {
        if !self.is_index_ready_and_in_range() {
            return false;
        }
        self.file_entries[self.index].file_type == MtpFileEntry_FileType::FILE_TYPE_FOLDER
    }

    /// `LastModifiedTime()`: the modification time of the current entry, or a null
    /// time if there is no current entry.
    pub fn last_modified_time(&self) -> Time {
        if !self.is_index_ready_and_in_range() {
            return Time::default();
        }
        Time::from_time_t(self.file_entries[self.index].modification_time)
    }

    /// `GetEntryId()`: the identifier of the current entry. Returns `None` if
    /// there is no current entry. The C++ version returns a bool and fills an
    /// out-parameter, and the `CHECK` on that pointer is not needed here.
    pub fn entry_id(&self) -> Option<u32> {
        if !self.is_index_ready_and_in_range() {
            return None;
        }
        Some(self.file_entries[self.index].item_id)
    }

    /// `HasMoreEntries()`: true if the enumerator has more entries to traverse.
    fn has_more_entries(&self) -> bool {
        self.index < self.file_entries.len()
    }

    /// `IsIndexReadyAndInRange()`: true if `next` has been called at least once,
    /// and the enumerator has more entries to traverse.
    fn is_index_ready_and_in_range(&self) -> bool {
        self.is_index_ready && self.has_more_entries()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MtpFileEntryData {
        name: &'static str,
        size: i64,
        is_directory: bool,
        modification_time: i64,
    }

    const TEST_CASES: [MtpFileEntryData; 3] = [
        MtpFileEntryData {
            name: "Foo",
            size: 123,
            is_directory: false,
            modification_time: 321,
        },
        MtpFileEntryData {
            name: "Bar",
            size: 234,
            is_directory: true,
            modification_time: 432,
        },
        MtpFileEntryData {
            name: "Baaz",
            size: 345,
            is_directory: false,
            modification_time: 543,
        },
    ];

    fn test_enumerator_is_empty(enumerator: &MtpDeviceObjectEnumerator) {
        assert_eq!(0, enumerator.size());
        assert!(!enumerator.is_directory());
        assert!(enumerator.last_modified_time().is_null());
    }

    fn test_next_entry_is_empty(enumerator: &mut MtpDeviceObjectEnumerator) {
        assert!(enumerator.next_entry().as_os_str().is_empty());
    }

    #[test]
    fn empty() {
        let mut enumerator = MtpDeviceObjectEnumerator::new(Vec::new());
        test_enumerator_is_empty(&enumerator);
        test_next_entry_is_empty(&mut enumerator);
        test_next_entry_is_empty(&mut enumerator);
        test_enumerator_is_empty(&enumerator);
    }

    #[test]
    fn traversal() {
        let entries: Vec<MtpFileEntry> = TEST_CASES
            .iter()
            .enumerate()
            .map(|(index, test_case)| MtpFileEntry {
                item_id: index as u32 + 1,
                file_name: test_case.name.to_string(),
                file_size: test_case.size as u64,
                file_type: if test_case.is_directory {
                    MtpFileEntry_FileType::FILE_TYPE_FOLDER
                } else {
                    MtpFileEntry_FileType::FILE_TYPE_OTHER
                },
                modification_time: test_case.modification_time,
                ..Default::default()
            })
            .collect();
        let mut enumerator = MtpDeviceObjectEnumerator::new(entries);
        test_enumerator_is_empty(&enumerator);
        test_enumerator_is_empty(&enumerator);
        for (index, test_case) in TEST_CASES.iter().enumerate() {
            assert_eq!(PathBuf::from(test_case.name), enumerator.next_entry());
            assert_eq!(test_case.size, enumerator.size());
            assert_eq!(test_case.is_directory, enumerator.is_directory());
            assert_eq!(
                test_case.modification_time,
                enumerator.last_modified_time().to_time_t()
            );
            assert_eq!(Some(index as u32 + 1), enumerator.entry_id());
        }
        test_next_entry_is_empty(&mut enumerator);
        test_next_entry_is_empty(&mut enumerator);
        test_enumerator_is_empty(&enumerator);
        assert_eq!(None, enumerator.entry_id());
        test_next_entry_is_empty(&mut enumerator);
        test_enumerator_is_empty(&enumerator);
    }
}
