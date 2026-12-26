// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/subresource_filter/core/common/memory_mapped_ruleset.h`
//! and `.cc`.
//!
//! Differences from the C++:
//! - `base::MemoryMappedFile` maps the file. This crate has no `unsafe` code,
//!   so the file is read into memory with `std::fs`. The bytes are the same,
//!   but they are not shared with the page cache.
//! - `scoped_refptr` is `Arc`, and `base::WeakPtr` is `std::sync::Weak`.
//! - The test failure switch `g_fail_memory_map_initialization_for_testing` is
//!   per thread, so tests do not affect each other.
//! - The behaviour of `base::MemoryMappedFile::Initialize` for an empty file is
//!   not in the source tree, so it is not checked here. This port accepts an
//!   empty file.

use std::cell::Cell;
use std::io::Read;
use std::sync::{Arc, Weak};

thread_local! {
    /// `g_fail_memory_map_initialization_for_testing`.
    static FAIL_MEMORY_MAP_INITIALIZATION_FOR_TESTING: Cell<bool> = const { Cell::new(false) };
}

/// `MemoryMappedRuleset`: the bytes of a ruleset file.
#[derive(Debug)]
pub struct MemoryMappedRuleset {
    ruleset: Vec<u8>,
}

impl MemoryMappedRuleset {
    /// `MemoryMappedRuleset::CreateAndInitialize`. `None` if the file cannot be
    /// read, or if the failures are set for testing.
    pub fn create_and_initialize(mut ruleset_file: std::fs::File) -> Option<Arc<Self>> {
        if FAIL_MEMORY_MAP_INITIALIZATION_FOR_TESTING.with(Cell::get) {
            return None;
        }
        let mut ruleset = Vec::new();
        ruleset_file.read_to_end(&mut ruleset).ok()?;
        Some(Arc::new(Self { ruleset }))
    }

    /// `SetMemoryMapFailuresForTesting`. Affects only the calling thread.
    pub fn set_memory_map_failures_for_testing(fail: bool) {
        FAIL_MEMORY_MAP_INITIALIZATION_FOR_TESTING.with(|flag| flag.set(fail));
    }

    /// `data()`: the bytes of the ruleset.
    pub fn data(&self) -> &[u8] {
        &self.ruleset
    }

    /// `AsWeakPtr()`.
    pub fn as_weak_ptr(self: &Arc<Self>) -> Weak<Self> {
        Arc::downgrade(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};

    static FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

    /// Writes `contents` to a new file in the temporary directory, and opens it
    /// for reading. The name is unique to this process and call.
    fn file_with(contents: &[u8]) -> std::fs::File {
        let name = format!(
            "memory_mapped_ruleset_test_{}_{}",
            std::process::id(),
            FILE_COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        let path = std::env::temp_dir().join(name);
        let Ok(mut writer) = std::fs::File::create(&path) else {
            panic!("cannot create a test file");
        };
        let Ok(()) = writer.write_all(contents) else {
            panic!("cannot write a test file");
        };
        drop(writer);
        let Ok(reader) = std::fs::File::open(&path) else {
            panic!("cannot reopen a test file");
        };
        let _ = std::fs::remove_file(&path);
        reader
    }

    #[test]
    fn create_and_initialize_reads_the_file() {
        let ruleset = MemoryMappedRuleset::create_and_initialize(file_with(b"ruleset bytes"));
        assert_eq!(
            ruleset.as_ref().map(|r| r.data()),
            Some(&b"ruleset bytes"[..])
        );
    }

    #[test]
    fn set_memory_map_failures_for_testing_fails_initialization() {
        MemoryMappedRuleset::set_memory_map_failures_for_testing(true);
        let ruleset = MemoryMappedRuleset::create_and_initialize(file_with(b"x"));
        MemoryMappedRuleset::set_memory_map_failures_for_testing(false);
        assert!(ruleset.is_none());
    }
}
