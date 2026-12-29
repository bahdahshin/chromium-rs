// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/indexed_db/indexed_db_external_object.{h,cc}`.
//!
//! The C++ class holds `mojo::SharedRemote`s of blob and File System Access
//! token interfaces. The Rust class is generic over the remote types `B` and
//! `T`. A copy of the class shares them, as the C++ copy does, so `B` and `T`
//! are cloned on copy. The C++ `std::u16string` fields are `Vec<u16>`, which
//! can hold unpaired surrogates.
//!
//! The `ConvertToMojo` output is [`MojoExternalObject`]. The mojo type
//! `IDBBlobInfo` needs a `PendingRemote`, which the C++ leaves null here, and
//! the crate cannot make a null one. The caller converts the value.

use std::path::PathBuf;
use std::rc::Rc;

use chromium_base::time::Time;

/// `DatabaseMetaDataKey::kInvalidBlobNumber`, from
/// `content/browser/indexed_db/indexed_db_leveldb_coding.cc`. That header is
/// not in the crates, so the constant is written here.
pub const INVALID_BLOB_NUMBER: i64 = -1;

/// `IndexedDBExternalObject::kUnknownSize`. Used for files with unknown size.
pub const UNKNOWN_SIZE: i64 = -1;

/// `IndexedDBExternalObject::ObjectType`. These values are serialized to disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ObjectType {
    Blob = 0,
    File = 1,
    FileSystemAccessHandle = 2,
}

impl ObjectType {
    /// `kMaxValue`, which equals `kFileSystemAccessHandle`.
    pub const MAX_VALUE: Self = Self::FileSystemAccessHandle;
}

/// The mojo value that `ConvertToMojo` makes. See the module documentation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MojoExternalObject {
    /// `IDBExternalObject::NewBlobOrFile`, with the `IDBBlobInfo` fields
    /// other than the blob remote. `file` is set for a File.
    BlobOrFile {
        mime_type: Vec<u16>,
        size: i64,
        file: Option<MojoFileInfo>,
    },
    /// `IDBExternalObject::NewFileSystemAccessToken` with a null remote. The
    /// contents are filled in later.
    FileSystemAccessToken,
}

/// `IDBFileInfo`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MojoFileInfo {
    pub name: Vec<u16>,
    pub last_modified: Time,
}

/// A blob or file, or a File System Access handle, held by an IndexedDB
/// value. The fields that are used only by one kind are empty for the other.
pub struct IndexedDBExternalObject<B = (), T = ()> {
    object_type: ObjectType,
    /// Always for Blob; sometimes for File.
    blob_remote: Option<B>,
    /// Mime type.
    type_: Vec<u16>,
    /// The path of the file that was copied into the IndexedDB system. Only
    /// populated when reading from the database.
    indexed_db_file_path: PathBuf,
    /// -1 if unknown for File.
    size: i64,
    /// Only for File.
    file_name: Vec<u16>,
    /// Only for File; valid only if size is.
    last_modified: Time,
    /// Only for File System Access handle: the token, used across mojo calls.
    token_remote: Option<T>,
    /// The representation of a handle that is stored in the database.
    serialized_file_system_access_handle: Vec<u8>,
    /// Valid only when this comes out of the database. Only for Blob and File.
    blob_number: i64,
    mark_used_callback: Option<Rc<dyn Fn()>>,
    release_callback: Option<Rc<dyn Fn()>>,
}

impl<B: Clone, T: Clone> Clone for IndexedDBExternalObject<B, T> {
    /// The copy constructor. The remotes and the callbacks are shared.
    fn clone(&self) -> Self {
        Self {
            object_type: self.object_type,
            blob_remote: self.blob_remote.clone(),
            type_: self.type_.clone(),
            indexed_db_file_path: self.indexed_db_file_path.clone(),
            size: self.size,
            file_name: self.file_name.clone(),
            last_modified: self.last_modified,
            token_remote: self.token_remote.clone(),
            serialized_file_system_access_handle: self.serialized_file_system_access_handle.clone(),
            blob_number: self.blob_number,
            mark_used_callback: self.mark_used_callback.clone(),
            release_callback: self.release_callback.clone(),
        }
    }
}

impl<B, T> Default for IndexedDBExternalObject<B, T> {
    fn default() -> Self {
        Self {
            object_type: ObjectType::Blob,
            blob_remote: None,
            type_: Vec::new(),
            indexed_db_file_path: PathBuf::new(),
            size: UNKNOWN_SIZE,
            file_name: Vec::new(),
            last_modified: Time::default(),
            token_remote: None,
            serialized_file_system_access_handle: Vec::new(),
            blob_number: INVALID_BLOB_NUMBER,
            mark_used_callback: None,
            release_callback: None,
        }
    }
}

impl<B, T> IndexedDBExternalObject<B, T> {
    /// A Blob with a remote. The C++ constructor with a `PendingRemote<Blob>`.
    #[must_use]
    pub fn new_blob(blob_remote: B, type_: Vec<u16>, size: i64) -> Self {
        Self {
            object_type: ObjectType::Blob,
            blob_remote: Some(blob_remote),
            type_,
            size,
            ..Self::default()
        }
    }

    /// A Blob that is known only by its number in the database.
    #[must_use]
    pub fn new_blob_number(type_: Vec<u16>, size: i64, blob_number: i64) -> Self {
        Self {
            object_type: ObjectType::Blob,
            type_,
            size,
            blob_number,
            ..Self::default()
        }
    }

    /// A File with a remote. `last_modified` is stored in the leveldb database
    /// and as the last-modified time of the file on disk. If they differ, the
    /// file was changed on disk and is corrupt.
    #[must_use]
    pub fn new_file(
        blob_remote: B,
        file_name: Vec<u16>,
        type_: Vec<u16>,
        last_modified: Time,
        size: i64,
    ) -> Self {
        Self {
            object_type: ObjectType::File,
            blob_remote: Some(blob_remote),
            type_,
            size,
            file_name,
            last_modified,
            ..Self::default()
        }
    }

    /// A File that is known only by its number in the database.
    #[must_use]
    pub fn new_file_blob_number(
        blob_number: i64,
        type_: Vec<u16>,
        file_name: Vec<u16>,
        last_modified: Time,
        size: i64,
    ) -> Self {
        Self {
            object_type: ObjectType::File,
            type_,
            size,
            file_name,
            last_modified,
            blob_number,
            ..Self::default()
        }
    }

    /// A File System Access handle with a token remote.
    #[must_use]
    pub fn new_file_system_access_token(token_remote: T) -> Self {
        Self {
            object_type: ObjectType::FileSystemAccessHandle,
            token_remote: Some(token_remote),
            ..Self::default()
        }
    }

    /// A File System Access handle with its serialized form, from the database.
    #[must_use]
    pub fn new_serialized_file_system_access_handle(handle: Vec<u8>) -> Self {
        Self {
            object_type: ObjectType::FileSystemAccessHandle,
            serialized_file_system_access_handle: handle,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn object_type(&self) -> ObjectType {
        self.object_type
    }

    #[must_use]
    pub fn is_remote_valid(&self) -> bool {
        self.blob_remote.is_some()
    }

    /// `Clone(receiver)`: calls `clone` with the blob remote, which the C++
    /// uses to clone the Blob into `receiver`.
    ///
    /// # Panics
    ///
    /// Panics when there is no blob remote, as the C++ `CHECK` does.
    pub fn clone_blob<R>(&self, clone: impl FnOnce(&B) -> R) -> R {
        let Some(remote) = self.blob_remote.as_ref() else {
            panic!("IndexedDBExternalObject::Clone: no blob remote");
        };
        clone(remote)
    }

    /// `remote()`: the blob remote, if bound.
    #[must_use]
    pub fn remote(&self) -> Option<&B> {
        self.blob_remote.as_ref()
    }

    /// `type()`: the mime type, as UTF-16 code units.
    #[must_use]
    pub fn type_(&self) -> &[u16] {
        &self.type_
    }

    #[must_use]
    pub fn size(&self) -> i64 {
        self.size
    }

    /// `file_name()`, as UTF-16 code units.
    #[must_use]
    pub fn file_name(&self) -> &[u16] {
        &self.file_name
    }

    #[must_use]
    pub fn indexed_db_file_path(&self) -> &PathBuf {
        &self.indexed_db_file_path
    }

    #[must_use]
    pub fn blob_number(&self) -> i64 {
        self.blob_number
    }

    #[must_use]
    pub fn last_modified(&self) -> Time {
        self.last_modified
    }

    #[must_use]
    pub fn serialized_file_system_access_handle(&self) -> &[u8] {
        &self.serialized_file_system_access_handle
    }

    #[must_use]
    pub fn is_file_system_access_remote_valid(&self) -> bool {
        self.token_remote.is_some()
    }

    /// `file_system_access_token_remote()`: the token remote, if bound.
    #[must_use]
    pub fn file_system_access_token_remote(&self) -> Option<&T> {
        self.token_remote.as_ref()
    }

    /// `mark_used_callback()`, if set.
    #[must_use]
    pub fn mark_used_callback(&self) -> Option<&Rc<dyn Fn()>> {
        self.mark_used_callback.as_ref()
    }

    /// `release_callback()`, if set.
    #[must_use]
    pub fn release_callback(&self) -> Option<&Rc<dyn Fn()>> {
        self.release_callback.as_ref()
    }

    /// `set_size`.
    ///
    /// # Panics
    ///
    /// Panics unless the size is still [`UNKNOWN_SIZE`], as the C++ `CHECK_EQ`
    /// does.
    pub fn set_size(&mut self, size: i64) {
        assert_eq!(UNKNOWN_SIZE, self.size);
        self.size = size;
    }

    /// `set_indexed_db_file_path`.
    pub fn set_indexed_db_file_path(&mut self, file_path: PathBuf) {
        self.indexed_db_file_path = file_path;
    }

    /// `set_last_modified`.
    ///
    /// # Panics
    ///
    /// Panics unless the object is a File, as the C++ `CHECK_EQ` does. The
    /// C++ `CHECK(base::Time().is_null())` checks a constant, so it is not
    /// ported.
    pub fn set_last_modified(&mut self, time: Time) {
        assert_eq!(self.object_type, ObjectType::File);
        self.last_modified = time;
    }

    /// `set_serialized_file_system_access_handle`. Used only for the LevelDB
    /// store, to hold the serialized token until it is written.
    ///
    /// # Panics
    ///
    /// Panics unless the object is a File System Access handle.
    pub fn set_serialized_file_system_access_handle(&mut self, token: Vec<u8>) {
        assert_eq!(self.object_type, ObjectType::FileSystemAccessHandle);
        self.serialized_file_system_access_handle = token;
    }

    /// `set_blob_number`.
    pub fn set_blob_number(&mut self, blob_number: i64) {
        self.blob_number = blob_number;
    }

    /// `set_mark_used_callback`.
    ///
    /// # Panics
    ///
    /// Panics if a callback is already set, as the C++ `CHECK` does.
    pub fn set_mark_used_callback(&mut self, callback: Rc<dyn Fn()>) {
        assert!(self.mark_used_callback.is_none());
        self.mark_used_callback = Some(callback);
    }

    /// `set_release_callback`.
    ///
    /// # Panics
    ///
    /// Panics if a callback is already set, as the C++ `CHECK` does.
    pub fn set_release_callback(&mut self, callback: Rc<dyn Fn()>) {
        assert!(self.release_callback.is_none());
        self.release_callback = Some(callback);
    }
}

/// `IndexedDBExternalObject::ConvertToMojo`. Runs the `mark_used_callback` of
/// each object, in order, then converts it.
#[must_use]
pub fn convert_to_mojo<B, T>(objects: &[IndexedDBExternalObject<B, T>]) -> Vec<MojoExternalObject> {
    let mut mojo_objects = Vec::with_capacity(objects.len());
    for object in objects {
        if let Some(callback) = &object.mark_used_callback {
            callback();
        }
        match object.object_type {
            ObjectType::Blob | ObjectType::File => {
                let file = (object.object_type == ObjectType::File).then(|| MojoFileInfo {
                    name: object.file_name.clone(),
                    last_modified: object.last_modified,
                });
                mojo_objects.push(MojoExternalObject::BlobOrFile {
                    mime_type: object.type_.clone(),
                    size: object.size,
                    file,
                });
            }
            ObjectType::FileSystemAccessHandle => {
                // Contents of token will be filled in later by
                // BucketContext::CreateAllExternalObjects.
                mojo_objects.push(MojoExternalObject::FileSystemAccessToken);
            }
        }
    }
    mojo_objects
}
