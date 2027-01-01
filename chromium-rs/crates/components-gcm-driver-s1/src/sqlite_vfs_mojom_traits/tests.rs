// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `sqlite_vfs_mojom_traits`. The C++ tests serialize through a Mojo
//! pipe. Here the handles are numbers in a table that [`FakeHandles`] keeps, and
//! a handle moves the file or region out of the table, as a Mojo handle does.

use std::collections::HashMap;
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};

use std::cell::{Cell, RefCell};

use chromium_base::shared_memory::UnsafeSharedMemoryRegion;
use chromium_base::token::Token;
use chromium_mojom::bindings::Handle;

use components_download_s1::pending_file_set::{File, PendingFileSet};

use super::{
    read_pending_read_only_file_set, read_pending_read_write_file_set,
    write_pending_read_only_file_set, write_pending_read_write_file_set, FileHandles,
};

/// The test variants of the C++ `TestVariant`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TestVariant {
    RollbackMultipleConnections,
    WalMultipleConnections,
    RollbackSingleConnection,
    WalSingleConnection,
}

impl TestVariant {
    fn is_wal(self) -> bool {
        matches!(
            self,
            Self::WalMultipleConnections | Self::WalSingleConnection
        )
    }
}

/// The handles of one test: the files and regions that are wrapped, by number.
#[derive(Default)]
struct FakeHandles {
    next: Cell<u64>,
    files: RefCell<HashMap<u64, File>>,
    regions: RefCell<HashMap<u64, UnsafeSharedMemoryRegion>>,
}

impl FakeHandles {
    fn next_handle(&self) -> u64 {
        let id = self.next.get() + 1;
        self.next.set(id);
        id
    }
}

impl FileHandles for FakeHandles {
    fn wrap_file(&self, file: File) -> Handle {
        let id = self.next_handle();
        self.files.borrow_mut().insert(id, file);
        Handle(id)
    }

    fn unwrap_file(&self, handle: Handle) -> Option<File> {
        self.files.borrow_mut().remove(&handle.0)
    }

    fn wrap_shared_memory(&self, region: UnsafeSharedMemoryRegion) -> Handle {
        let id = self.next_handle();
        self.regions.borrow_mut().insert(id, region);
        Handle(id)
    }

    fn unwrap_shared_memory(&self, handle: Handle) -> Option<UnsafeSharedMemoryRegion> {
        self.regions.borrow_mut().remove(&handle.0)
    }
}

/// A directory for the files of one test, removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "sqlite_vfs_mojom_traits_{}_{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("create temp dir");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Creates a file of `length` bytes, which the test can tell apart by length.
/// Returns it read-only, or read-write.
fn create_file(dir: &Path, name: &str, length: u64, read_write: bool) -> File {
    let path = dir.join(name);
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(&path)
        .expect("create file");
    file.set_len(length).expect("set length");
    if read_write {
        File::new(file, true)
    } else {
        drop(file);
        File::new(std::fs::File::open(&path).expect("open read-only"), true)
    }
}

/// Opens a file that already exists, read-only.
fn open_existing_read_only(dir: &Path, name: &str) -> File {
    File::new(
        std::fs::File::open(dir.join(name)).expect("open read-only"),
        false,
    )
}

/// A shared memory region of 4 bytes, with a GUID that the test checks.
fn create_shared_lock(dir: &Path, name: &str) -> UnsafeSharedMemoryRegion {
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(dir.join(name))
        .expect("create region file");
    file.set_len(4).expect("set length");
    UnsafeSharedMemoryRegion::new(OwnedFd::from(file), 4, Token { high: 1, low: 2 })
}

fn read_only_round_trip(variant: TestVariant) {
    let dir = TempDir::new(&format!("read_only_{variant:?}"));
    let handles = FakeHandles::default();

    // Create an instance with a pair of read-only file handles and lock memory.
    let db_file = create_file(dir.path(), "one", 1, false);
    assert!(db_file.is_valid());
    let journal_file = create_file(dir.path(), "two", 2, false);
    assert!(journal_file.is_valid());
    let mut source = PendingFileSet {
        db_file,
        journal_file,
        ..Default::default()
    };

    if variant == TestVariant::WalMultipleConnections {
        source.wal_file = create_file(dir.path(), "three", 3, false);
        assert!(source.wal_file.is_valid());
        source.wal_index_file = create_file(dir.path(), "four", 4, false);
        assert!(source.wal_index_file.is_valid());
    }

    // Read-only connections always have multiple connections enabled.
    source.shared_lock = create_shared_lock(dir.path(), "lock");
    assert!(source.shared_lock.is_valid());
    source.read_write = false;
    let lock_guid = source.shared_lock.guid().copied();

    // Serialize and deserialize the pending backend.
    let data = write_pending_read_only_file_set(&handles, &mut source);
    let result = read_pending_read_only_file_set(&handles, data)
        .expect("deserialize the read-only file set");

    // The files and memory should have been taken away from `source`.
    assert!(!source.db_file.is_valid());
    assert!(!source.journal_file.is_valid());
    assert!(!source.wal_file.is_valid());
    assert!(!source.wal_index_file.is_valid());
    assert!(!source.shared_lock.is_valid());

    // The result should be populated.
    assert!(result.db_file.is_valid());
    assert!(result.journal_file.is_valid());
    assert_eq!(
        result.wal_file.is_valid(),
        variant == TestVariant::WalMultipleConnections
    );
    assert_eq!(
        result.wal_index_file.is_valid(),
        variant == TestVariant::WalMultipleConnections
    );
    assert!(result.shared_lock.is_valid());
    assert!(!result.read_write);

    // And the handles should match: each file is the one with its length.
    assert_eq!(result.db_file.get_length(), 1);
    assert_eq!(result.journal_file.get_length(), 2);
    if variant == TestVariant::WalMultipleConnections {
        assert_eq!(result.wal_file.get_length(), 3);
        assert_eq!(result.wal_index_file.get_length(), 4);
    }
    assert_eq!(result.shared_lock.guid().copied(), lock_guid);
    assert_eq!(result.shared_lock.size(), 4);
}

fn read_write_round_trip(variant: TestVariant) {
    let dir = TempDir::new(&format!("read_write_{variant:?}"));
    let handles = FakeHandles::default();

    // Create an instance with a pair of read-write file handles and lock memory.
    let db_file = create_file(dir.path(), "one", 1, true);
    assert!(db_file.is_valid());
    let journal_file = create_file(dir.path(), "two", 2, true);
    assert!(journal_file.is_valid());
    let mut source = PendingFileSet {
        db_file,
        journal_file,
        ..Default::default()
    };

    if variant.is_wal() {
        source.wal_file = create_file(dir.path(), "three", 3, true);
        assert!(source.wal_file.is_valid());
    }

    if variant == TestVariant::WalMultipleConnections {
        source.wal_index_file = create_file(dir.path(), "four", 4, true);
        assert!(source.wal_index_file.is_valid());
        // The same file, opened read-only, as the C++ opens it with FLAG_OPEN.
        source.wal_index_file_read_only = open_existing_read_only(dir.path(), "four");
        assert!(source.wal_index_file_read_only.is_valid());
    }

    if matches!(
        variant,
        TestVariant::RollbackMultipleConnections | TestVariant::WalMultipleConnections
    ) {
        source.shared_lock = create_shared_lock(dir.path(), "lock");
        assert!(source.shared_lock.is_valid());
    }
    source.read_write = true;
    let lock_guid = source.shared_lock.guid().copied();

    // Serialize and deserialize the pending file set.
    let data = write_pending_read_write_file_set(&handles, &mut source);
    let result = read_pending_read_write_file_set(&handles, data)
        .expect("deserialize the read-write file set");

    // The files should have been taken away from `source`.
    assert!(!source.db_file.is_valid());
    assert!(!source.journal_file.is_valid());
    assert!(!source.wal_file.is_valid());
    assert!(!source.wal_index_file.is_valid());
    assert!(!source.wal_index_file_read_only.is_valid());
    assert!(!source.shared_lock.is_valid());

    // The result should be populated.
    assert!(result.db_file.is_valid());
    assert!(result.journal_file.is_valid());
    assert_eq!(result.wal_file.is_valid(), variant.is_wal());
    assert_eq!(
        result.wal_index_file.is_valid(),
        variant == TestVariant::WalMultipleConnections
    );
    assert_eq!(
        result.wal_index_file_read_only.is_valid(),
        variant == TestVariant::WalMultipleConnections
    );
    assert!(result.read_write);
    assert_eq!(
        result.shared_lock.is_valid(),
        matches!(
            variant,
            TestVariant::RollbackMultipleConnections | TestVariant::WalMultipleConnections
        )
    );

    // And the handles should match.
    assert_eq!(result.db_file.get_length(), 1);
    assert_eq!(result.journal_file.get_length(), 2);
    if variant.is_wal() {
        assert_eq!(result.wal_file.get_length(), 3);
    }
    if variant == TestVariant::WalMultipleConnections {
        assert_eq!(result.wal_index_file.get_length(), 4);
        assert_eq!(result.wal_index_file_read_only.get_length(), 4);
    }
    if lock_guid.is_some() {
        assert_eq!(result.shared_lock.guid().copied(), lock_guid);
    }
}

#[test]
fn read_only_rollback_multiple_connections() {
    read_only_round_trip(TestVariant::RollbackMultipleConnections);
}

#[test]
fn read_only_wal_multiple_connections() {
    read_only_round_trip(TestVariant::WalMultipleConnections);
}

#[test]
fn read_write_rollback_multiple_connections() {
    read_write_round_trip(TestVariant::RollbackMultipleConnections);
}

#[test]
fn read_write_wal_multiple_connections() {
    read_write_round_trip(TestVariant::WalMultipleConnections);
}

#[test]
fn read_write_rollback_single_connection() {
    read_write_round_trip(TestVariant::RollbackSingleConnection);
}

#[test]
fn read_write_wal_single_connection() {
    read_write_round_trip(TestVariant::WalSingleConnection);
}
