// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/common/shared_file_util.h` and `.cc`.
//!
//! The file descriptors come from `base::GlobalDescriptors` and go to
//! `base::FileDescriptorStore`. Neither has a crate here, so they are the
//! `SharedFileDescriptors` trait. The command line is a parameter.

use chromium_base::command_line::CommandLine;
use chromium_base::strings::string_to_int;
use content_public_s6::content_switches::SHARED_FILES;
use std::collections::BTreeMap;

/// `base::GlobalDescriptors::kBaseDescriptor`: the first descriptor number
/// after the standard streams.
pub const BASE_DESCRIPTOR: i32 = 3;

/// The descriptor operations that the populate functions need.
pub trait SharedFileDescriptors {
    /// `base::ScopedFD`.
    type Fd;
    /// `base::MemoryMappedFile::Region`.
    type Region;

    /// `base::MemoryMappedFile::Region::kWholeFile`.
    fn whole_file(&self) -> Self::Region;

    /// `base::GlobalDescriptors::MaybeGet(id)`: the descriptor, or -1 when
    /// there is none.
    fn maybe_get(&self, descriptor_id: i32) -> i32;

    /// `base::GlobalDescriptors::TakeFD(id, &region)`.
    fn take_fd(&mut self, descriptor_id: i32) -> (Self::Fd, Self::Region);

    /// A descriptor with the number `fd_number` in the descriptor table.
    /// This is `fd.reset(...)` in the C++.
    fn fd_from_table(&self, fd_number: i32) -> Self::Fd;

    /// `base::FileDescriptorStore::GetInstance().Set(key, fd, region)`.
    fn store_set(&mut self, key: &str, fd: Self::Fd, region: Self::Region);
}

/// The common code of `PopulateFileDescriptorStoreFromGlobalDescriptors` and
/// `PopulateFileDescriptorStoreFromFdTable`.
fn populate_fds_from_command_line<D: SharedFileDescriptors>(
    command_line: &CommandLine,
    use_global_descriptors: bool,
    descriptors: &mut D,
) {
    // `GetSwitchValueASCII()`: a value that is not ASCII is read as empty.
    let shared_file_param = command_line.switch_value(SHARED_FILES);
    if shared_file_param.is_empty() || !shared_file_param.is_ascii() {
        return;
    }
    let Some(shared_file_descriptors) = parse_shared_file_switch_value(shared_file_param) else {
        return;
    };
    for (descriptor_id, key) in shared_file_descriptors {
        let (fd, region) = if use_global_descriptors {
            descriptors.take_fd(descriptor_id)
        } else {
            debug_assert_eq!(descriptors.maybe_get(descriptor_id), -1);
            // The C++ adds the base descriptor to the id. An id that overflows
            // cannot name a descriptor, so that entry is skipped.
            let Some(fd_number) = descriptor_id.checked_add(BASE_DESCRIPTOR) else {
                continue;
            };
            (
                descriptors.fd_from_table(fd_number),
                descriptors.whole_file(),
            )
        };
        descriptors.store_set(&key, fd, region);
    }
}

/// `PopulateFileDescriptorStoreFromGlobalDescriptors()`.
pub fn populate_file_descriptor_store_from_global_descriptors<D: SharedFileDescriptors>(
    command_line: &CommandLine,
    descriptors: &mut D,
) {
    populate_fds_from_command_line(command_line, true, descriptors);
}

/// `PopulateFileDescriptorStoreFromFdTable()`.
pub fn populate_file_descriptor_store_from_fd_table<D: SharedFileDescriptors>(
    command_line: &CommandLine,
    descriptors: &mut D,
) {
    populate_fds_from_command_line(command_line, false, descriptors);
}

/// `SharedFileSwitchValueBuilder`: builds the value of the shared files switch.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SharedFileSwitchValueBuilder {
    switch_value: String,
}

impl SharedFileSwitchValueBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `key_str:key_id`, separated from the entries before by a comma.
    pub fn add_entry(&mut self, key_str: &str, key_id: i32) {
        if !self.switch_value.is_empty() {
            self.switch_value.push(',');
        }
        self.switch_value.push_str(key_str);
        self.switch_value.push(':');
        self.switch_value.push_str(&key_id.to_string());
    }

    pub fn switch_value(&self) -> &str {
        &self.switch_value
    }
}

/// `ParseSharedFileSwitchValue()`: maps each descriptor id to its key.
///
/// Returns `None` when one entry is invalid. An entry is invalid if it has no
/// colon, or the colon is the first or last character, or the id is not an int.
/// A later entry with the same id replaces the earlier one.
pub fn parse_shared_file_switch_value(value: &str) -> Option<BTreeMap<i32, String>> {
    let mut values = BTreeMap::new();
    // base::SplitStringPiece with TRIM_WHITESPACE and SPLIT_WANT_NONEMPTY: each
    // piece is trimmed first, then empty pieces are dropped.
    for pair in value
        .split(',')
        .map(chromium_base::strings::trim_ascii_whitespace)
        .filter(|piece| !piece.is_empty())
    {
        let colon_position = pair.find(':')?;
        if colon_position == 0 || colon_position == pair.len() - 1 {
            return None;
        }
        let key = &pair[..colon_position];
        let number_string = &pair[colon_position + 1..];
        let key_int: i32 = string_to_int(number_string)?;
        values.insert(key_int, key.to_owned());
    }
    Some(values)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builder_joins_entries_with_commas() {
        let mut builder = SharedFileSwitchValueBuilder::new();
        assert_eq!(builder.switch_value(), "");
        builder.add_entry("first", 3);
        builder.add_entry("second", -4);
        assert_eq!(builder.switch_value(), "first:3,second:-4");
    }

    #[test]
    fn parses_entries_in_id_order() {
        let parsed =
            parse_shared_file_switch_value("b:5, a:2").map(|m| m.into_iter().collect::<Vec<_>>());
        assert_eq!(parsed, Some(vec![(2, "a".to_owned()), (5, "b".to_owned())]));
    }

    #[test]
    fn later_duplicate_id_wins() {
        let parsed = parse_shared_file_switch_value("a:1,b:1");
        assert_eq!(
            parsed.and_then(|m| m.get(&1).cloned()),
            Some("b".to_owned())
        );
    }

    #[test]
    fn empty_value_parses_to_empty_map() {
        assert_eq!(parse_shared_file_switch_value(""), Some(BTreeMap::new()));
        assert_eq!(
            parse_shared_file_switch_value(" , ,"),
            Some(BTreeMap::new())
        );
    }

    /// Records what the populate functions do, in place of the descriptor
    /// tables of the process.
    #[derive(Default)]
    struct FakeDescriptors {
        stored: Vec<(String, i32, bool)>,
    }

    impl SharedFileDescriptors for FakeDescriptors {
        type Fd = i32;
        type Region = bool;

        fn whole_file(&self) -> bool {
            true
        }

        fn maybe_get(&self, _descriptor_id: i32) -> i32 {
            -1
        }

        fn take_fd(&mut self, descriptor_id: i32) -> (i32, bool) {
            (descriptor_id + 100, false)
        }

        fn fd_from_table(&self, fd_number: i32) -> i32 {
            fd_number
        }

        fn store_set(&mut self, key: &str, fd: i32, region: bool) {
            self.stored.push((key.to_owned(), fd, region));
        }
    }

    #[test]
    fn populates_from_the_fd_table_with_the_base_descriptor() {
        let mut command_line = CommandLine::from_argv(std::iter::empty::<&str>());
        command_line.append_switch(SHARED_FILES, "a:1,b:2");
        let mut descriptors = FakeDescriptors::default();
        populate_file_descriptor_store_from_fd_table(&command_line, &mut descriptors);
        assert_eq!(
            descriptors.stored,
            vec![("a".to_owned(), 4, true), ("b".to_owned(), 5, true)]
        );
    }

    #[test]
    fn populates_from_global_descriptors() {
        let mut command_line = CommandLine::from_argv(std::iter::empty::<&str>());
        command_line.append_switch(SHARED_FILES, "a:1");
        let mut descriptors = FakeDescriptors::default();
        populate_file_descriptor_store_from_global_descriptors(&command_line, &mut descriptors);
        assert_eq!(descriptors.stored, vec![("a".to_owned(), 101, false)]);
    }

    #[test]
    fn non_ascii_switch_value_is_ignored() {
        let mut command_line = CommandLine::from_argv(std::iter::empty::<&str>());
        command_line.append_switch(SHARED_FILES, "a:1,\u{e9}:2");
        let mut descriptors = FakeDescriptors::default();
        populate_file_descriptor_store_from_fd_table(&command_line, &mut descriptors);
        assert!(descriptors.stored.is_empty());
    }

    #[test]
    fn rejects_invalid_entries() {
        assert_eq!(parse_shared_file_switch_value("nocolon"), None);
        assert_eq!(parse_shared_file_switch_value(":3"), None);
        assert_eq!(parse_shared_file_switch_value("key:"), None);
        assert_eq!(parse_shared_file_switch_value("key:x"), None);
        assert_eq!(parse_shared_file_switch_value("key: 3"), None);
        assert_eq!(parse_shared_file_switch_value("a:1,bad"), None);
    }
}
