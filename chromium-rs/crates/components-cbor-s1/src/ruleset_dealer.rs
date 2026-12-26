// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/subresource_filter/core/common/ruleset_dealer.h` and
//! `.cc`: memory maps the subresource filtering ruleset file once, and hands
//! the same mapping to every caller in the process while one is alive.
//!
//! The C++ class checks that it is used on one sequence. This port has no
//! sequence checker. `get_ruleset` takes `&mut self`, so the borrow checker
//! allows only one caller at a time to change the cached mapping.

use std::fs::File;
use std::io::{Seek, SeekFrom};
use std::sync::{Arc, Weak};

use components_trusted_vault_s2::memory_mapped_ruleset::MemoryMappedRuleset;

/// A duplicate of `file` that reads from its start. `try_clone` shares the file
/// offset with `file`, and the mapping reads from the current offset. The C++
/// `mmap` maps the whole file, whatever the offset, so the offset is set to 0
/// first. This also covers a file that was read before by an earlier mapping.
fn duplicate_from_start(file: &File) -> Option<File> {
    let mut duplicate = file.try_clone().ok()?;
    duplicate.seek(SeekFrom::Start(0)).ok()?;
    Some(duplicate)
}

/// `RulesetDealer`.
#[derive(Debug, Default)]
pub struct RulesetDealer {
    ruleset_file: Option<File>,
    weak_cached_ruleset: Weak<MemoryMappedRuleset>,
}

impl RulesetDealer {
    /// `RulesetDealer()`: no ruleset file yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// `SetRulesetFile`: sets the file to memory map and distribute from now
    /// on. The cached mapping of the old file is forgotten. A `File` is always
    /// valid, so the C++ `CHECK(ruleset_file.IsValid())` is the type.
    pub fn set_ruleset_file(&mut self, ruleset_file: File) {
        self.ruleset_file = Some(ruleset_file);
        self.weak_cached_ruleset = Weak::new();
    }

    /// `IsRulesetFileAvailable`: whether there is a ruleset file to read from.
    /// Does not touch the file system.
    pub fn is_ruleset_file_available(&self) -> bool {
        self.ruleset_file.is_some()
    }

    /// `GetRuleset`: the mapped ruleset. The same mapping is used by all
    /// callers while one of them holds it, and it is unmapped when the last
    /// one drops it. `None` if there is no file, or if mapping it fails.
    pub fn get_ruleset(&mut self) -> Option<Arc<MemoryMappedRuleset>> {
        let ruleset_file = self.ruleset_file.as_ref()?;

        if let Some(strong_ruleset_ref) = self.weak_cached_ruleset.upgrade() {
            return Some(strong_ruleset_ref);
        }

        let ruleset = duplicate_from_start(ruleset_file)
            .and_then(MemoryMappedRuleset::create_and_initialize)?;
        self.weak_cached_ruleset = Arc::downgrade(&ruleset);
        Some(ruleset)
    }

    /// `has_cached_ruleset`, for testing only: whether a mapping is alive.
    pub fn has_cached_ruleset(&self) -> bool {
        self.weak_cached_ruleset.upgrade().is_some()
    }

    /// `DuplicateRulesetFile`: a duplicate of the file, to pass to another
    /// thread. `None` if there is no file or the duplicate fails, which is
    /// the invalid `base::File` of C++.
    pub fn duplicate_ruleset_file(&self) -> Option<File> {
        duplicate_from_start(self.ruleset_file.as_ref()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp_ruleset(contents: &[u8], name: &str) -> File {
        let path =
            std::env::temp_dir().join(format!("components-cbor-s1-{}-{name}", std::process::id()));
        let mut file = File::create(&path).expect("create");
        file.write_all(contents).expect("write");
        drop(file);
        let file = File::open(&path).expect("open");
        // The open handle keeps the data; the name is not needed again.
        let _ = std::fs::remove_file(&path);
        file
    }

    #[test]
    fn no_file_means_no_ruleset() {
        let mut dealer = RulesetDealer::new();
        assert!(!dealer.is_ruleset_file_available());
        assert!(dealer.get_ruleset().is_none());
        assert!(dealer.duplicate_ruleset_file().is_none());
        assert!(!dealer.has_cached_ruleset());
    }

    #[test]
    fn callers_share_one_mapping_while_it_is_alive() {
        let mut dealer = RulesetDealer::new();
        dealer.set_ruleset_file(temp_ruleset(b"abc", "shared"));
        assert!(dealer.is_ruleset_file_available());

        let first = dealer.get_ruleset().expect("ruleset");
        assert!(dealer.has_cached_ruleset());
        let second = dealer.get_ruleset().expect("ruleset");
        assert!(Arc::ptr_eq(&first, &second));
        assert_eq!(first.data(), b"abc");

        drop(first);
        drop(second);
        assert!(!dealer.has_cached_ruleset());
    }

    #[test]
    fn setting_a_new_file_forgets_the_cached_mapping() {
        let mut dealer = RulesetDealer::new();
        dealer.set_ruleset_file(temp_ruleset(b"one", "first"));
        let old = dealer.get_ruleset().expect("ruleset");
        dealer.set_ruleset_file(temp_ruleset(b"two", "second"));
        let new = dealer.get_ruleset().expect("ruleset");
        assert!(!Arc::ptr_eq(&old, &new));
        assert_eq!(new.data(), b"two");
    }

    #[test]
    fn duplicate_reads_the_same_file() {
        let mut dealer = RulesetDealer::new();
        dealer.set_ruleset_file(temp_ruleset(b"xyz", "dup"));
        assert!(dealer.duplicate_ruleset_file().is_some());
    }
}
