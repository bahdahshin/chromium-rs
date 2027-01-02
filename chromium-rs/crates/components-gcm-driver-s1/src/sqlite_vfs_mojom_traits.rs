// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sqlite_vfs/mojom/sqlite_vfs_mojom_traits.h` and `.cc`: converts a
//! [`PendingFileSet`] to and from the mojom `PendingReadOnlyFileSet` and
//! `PendingReadWriteFileSet`.
//!
//! The mojom types hold Mojo handles. Wrapping and unwrapping a file or a
//! shared memory region as a handle is the Mojo runtime's work, so it is the
//! trait [`FileHandles`], which the caller supplies.

use chromium_base::shared_memory::UnsafeSharedMemoryRegion;
use chromium_mojom::bindings::Handle;
use chromium_mojom::components::sqlite_vfs::mojom::sqlite_vfs::{
    PendingReadOnlyFileSet, PendingReadWriteFileSet,
};
use chromium_mojom::mojo::public::mojom::base::file::{File as MojomFile, ReadOnlyFile};
use chromium_mojom::mojo::public::mojom::base::shared_memory as mojom_shared_memory;

use components_download_s1::pending_file_set::{File, PendingFileSet};

/// The Mojo handle operations of a file and of a shared memory region.
pub trait FileHandles {
    /// Wraps an open file as a handle, and takes the file. The file is valid.
    fn wrap_file(&self, file: File) -> Handle;
    /// Unwraps a handle as a file. Returns `None` if the handle is not a file.
    fn unwrap_file(&self, handle: Handle) -> Option<File>;
    /// Wraps a shared memory region as a handle, and takes the region. The
    /// region is valid.
    fn wrap_shared_memory(&self, region: UnsafeSharedMemoryRegion) -> Handle;
    /// Unwraps a handle as a shared memory region. Returns `None` if the handle
    /// is not one.
    fn unwrap_shared_memory(&self, handle: Handle) -> Option<UnsafeSharedMemoryRegion>;
}

/// `mojo::StructTraits<PendingReadOnlyFileSetDataView, PendingFileSet>::Read`.
/// Returns `None` where the C++ returns false: a handle that is not what the
/// field needs. The `wal_mode` is read from `data`.
pub fn read_pending_read_only_file_set<H: FileHandles>(
    handles: &H,
    data: PendingReadOnlyFileSet,
) -> Option<PendingFileSet> {
    let db_file = handles.unwrap_file(data.db_file.fd)?;
    let journal_file = unwrap_optional_file(handles, data.journal_file.map(|f| f.fd))?;
    let wal_file = unwrap_optional_file(handles, data.wal_file.map(|f| f.fd))?;
    let wal_index_file = unwrap_optional_file(handles, data.wal_index_file.map(|f| f.fd))?;
    let shared_lock = handles.unwrap_shared_memory(data.shared_lock.buffer)?;
    Some(PendingFileSet {
        db_file,
        journal_file,
        wal_file,
        wal_index_file,
        wal_index_file_read_only: File::default(),
        shared_lock,
        read_write: false,
        wal_mode: data.wal_mode,
    })
}

/// `mojo::StructTraits<PendingReadWriteFileSetDataView, PendingFileSet>::Read`.
/// As [`read_pending_read_only_file_set`].
pub fn read_pending_read_write_file_set<H: FileHandles>(
    handles: &H,
    data: PendingReadWriteFileSet,
) -> Option<PendingFileSet> {
    let db_file = handles.unwrap_file(data.db_file.fd)?;
    let journal_file = unwrap_optional_file(handles, data.journal_file.map(|f| f.fd))?;
    let wal_file = unwrap_optional_file(handles, data.wal_file.map(|f| f.fd))?;
    let wal_index_file = unwrap_optional_file(handles, data.wal_index_file.map(|f| f.fd))?;
    let wal_index_file_read_only =
        unwrap_optional_file(handles, data.wal_index_file_read_only.map(|f| f.fd))?;
    let shared_lock = match data.shared_lock {
        Some(region) => handles.unwrap_shared_memory(region.buffer)?,
        None => UnsafeSharedMemoryRegion::default(),
    };
    Some(PendingFileSet {
        db_file,
        journal_file,
        wal_file,
        wal_index_file,
        wal_index_file_read_only,
        shared_lock,
        read_write: true,
        wal_mode: data.wal_mode,
    })
}

/// The getters of `StructTraits<PendingReadOnlyFileSetDataView, PendingFileSet>`.
/// They move the files and the region out of `pending_file_set`. The C++ CHECKs
/// are `assert!`s: the set must be read-only, and `db_file` and `shared_lock`
/// must be valid, since the mojom fields for them are not nullable.
pub fn write_pending_read_only_file_set<H: FileHandles>(
    handles: &H,
    pending_file_set: &mut PendingFileSet,
) -> PendingReadOnlyFileSet {
    assert!(
        !pending_file_set.read_write,
        "CHECK_EQ(read_write, false) failed"
    );
    assert!(
        pending_file_set.db_file.is_valid(),
        "CHECK(db_file.IsValid()) failed"
    );
    assert!(
        pending_file_set.shared_lock.is_valid(),
        "CHECK(shared_lock.IsValid()) failed"
    );
    let db_file = ReadOnlyFile {
        fd: handles.wrap_file(std::mem::take(&mut pending_file_set.db_file)),
        r#async: false,
    };
    let journal_file = take_optional_read_only(handles, &mut pending_file_set.journal_file);
    let wal_file = take_optional_read_only(handles, &mut pending_file_set.wal_file);
    let wal_index_file = take_optional_read_only(handles, &mut pending_file_set.wal_index_file);
    let shared_lock = mojom_shared_memory::UnsafeSharedMemoryRegion {
        buffer: handles.wrap_shared_memory(std::mem::take(&mut pending_file_set.shared_lock)),
    };
    PendingReadOnlyFileSet {
        db_file,
        journal_file,
        wal_file,
        wal_index_file,
        shared_lock,
        wal_mode: pending_file_set.wal_mode,
    }
}

/// The getters of `StructTraits<PendingReadWriteFileSetDataView, PendingFileSet>`.
/// As [`write_pending_read_only_file_set`], with `read_write` required to be
/// true. Here `shared_lock` is optional, so an invalid region is not written.
pub fn write_pending_read_write_file_set<H: FileHandles>(
    handles: &H,
    pending_file_set: &mut PendingFileSet,
) -> PendingReadWriteFileSet {
    assert!(
        pending_file_set.read_write,
        "CHECK_EQ(read_write, true) failed"
    );
    assert!(
        pending_file_set.db_file.is_valid(),
        "CHECK(db_file.IsValid()) failed"
    );
    let db_file = MojomFile {
        fd: handles.wrap_file(std::mem::take(&mut pending_file_set.db_file)),
        r#async: false,
    };
    let journal_file = take_optional_read_write(handles, &mut pending_file_set.journal_file);
    let wal_file = take_optional_read_write(handles, &mut pending_file_set.wal_file);
    let wal_index_file = take_optional_read_write(handles, &mut pending_file_set.wal_index_file);
    let wal_index_file_read_only =
        take_optional_read_only(handles, &mut pending_file_set.wal_index_file_read_only);
    let shared_lock = pending_file_set.shared_lock.is_valid().then(|| {
        mojom_shared_memory::UnsafeSharedMemoryRegion {
            buffer: handles.wrap_shared_memory(std::mem::take(&mut pending_file_set.shared_lock)),
        }
    });
    PendingReadWriteFileSet {
        db_file,
        journal_file,
        wal_file,
        wal_index_file,
        wal_index_file_read_only,
        shared_lock,
        wal_mode: pending_file_set.wal_mode,
    }
}

/// A nullable file field. A null field is an invalid file, and a handle that is
/// not a file fails the read (`None`). A non-nullable field uses
/// `FileHandles::unwrap_file` directly, so its failure fails the read too.
fn unwrap_optional_file<H: FileHandles>(handles: &H, handle: Option<Handle>) -> Option<File> {
    match handle {
        Some(handle) => handles.unwrap_file(handle),
        None => Some(File::default()),
    }
}

/// Moves an optional file out as a read-only mojom file. An invalid file is
/// null.
fn take_optional_read_only<H: FileHandles>(handles: &H, file: &mut File) -> Option<ReadOnlyFile> {
    file.is_valid().then(|| ReadOnlyFile {
        fd: handles.wrap_file(std::mem::take(file)),
        r#async: false,
    })
}

/// Moves an optional file out as a read-write mojom file. An invalid file is
/// null.
fn take_optional_read_write<H: FileHandles>(handles: &H, file: &mut File) -> Option<MojomFile> {
    file.is_valid().then(|| MojomFile {
        fd: handles.wrap_file(std::mem::take(file)),
        r#async: false,
    })
}

#[cfg(test)]
mod tests;
