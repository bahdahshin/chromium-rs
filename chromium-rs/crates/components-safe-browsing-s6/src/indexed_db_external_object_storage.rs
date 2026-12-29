// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The external objects of the IndexedDB storage: the change record and the
//! callback types.
//!
//! Port of `content/browser/indexed_db/indexed_db_external_object_storage.{h,cc}`.
//!
//! The Mojo types of the callbacks are generic parameters: the token and the
//! pending receiver of the File System Access handle are supplied by the caller.

use std::rc::Rc;

use components_safe_browsing_s3::indexed_db_external_object::IndexedDBExternalObject;

/// `SerializeFsaCallback`: serializes a File System Access token, and passes
/// the serialized bytes to the callback. `T` is the token type.
pub type SerializeFsaCallback<T> = Rc<dyn Fn(&mut T, Box<dyn FnOnce(&[u8])>)>;

/// `DeserializeFsaCallback`: rehydrates a serialized token into the receiver
/// `R`. `R` is the pending receiver of the token.
pub type DeserializeFsaCallback<R> = Rc<dyn Fn(&[u8], R)>;

/// `BlobFilesCleanedCallback`: the journals are processed and the blob files
/// are deleted.
pub type BlobFilesCleanedCallback = Rc<dyn Fn()>;

/// `ReportOutstandingBlobsCallback`: reports whether there are active blobs.
pub type ReportOutstandingBlobsCallback = Rc<dyn Fn(bool)>;

/// `IndexedDBExternalObjectChangeRecord`: a change that adds or removes the
/// external objects of one object store entry. If `external_objects` is empty,
/// the objects are deleted. Otherwise they are written, and any existing ones
/// are deleted.
pub struct IndexedDBExternalObjectChangeRecord<B = (), T = ()> {
    object_store_data_key: String,
    external_objects: Vec<IndexedDBExternalObject<B, T>>,
}

impl<B, T> IndexedDBExternalObjectChangeRecord<B, T> {
    /// Creates a record for `object_store_data_key`, with no objects.
    pub fn new(object_store_data_key: &str) -> Self {
        Self {
            object_store_data_key: object_store_data_key.to_owned(),
            external_objects: Vec::new(),
        }
    }

    /// The key of the object store entry.
    pub fn object_store_data_key(&self) -> &str {
        &self.object_store_data_key
    }

    /// `SetExternalObjects`: replaces the objects with `external_objects`,
    /// which are taken from it. A `None` clears the objects.
    pub fn set_external_objects(
        &mut self,
        external_objects: Option<&mut Vec<IndexedDBExternalObject<B, T>>>,
    ) {
        self.external_objects.clear();
        if let Some(external_objects) = external_objects {
            std::mem::swap(&mut self.external_objects, external_objects);
        }
    }

    /// The objects, for writing.
    pub fn mutable_external_objects(&mut self) -> &mut Vec<IndexedDBExternalObject<B, T>> {
        &mut self.external_objects
    }

    /// The objects.
    pub fn external_objects(&self) -> &[IndexedDBExternalObject<B, T>] {
        &self.external_objects
    }
}

impl<B: Clone, T: Clone> IndexedDBExternalObjectChangeRecord<B, T> {
    /// `Clone()`: a copy of the record. The objects share the remotes and the
    /// callbacks of the original.
    pub fn clone_record(&self) -> Box<Self> {
        Box::new(Self {
            object_store_data_key: self.object_store_data_key.clone(),
            external_objects: self.external_objects.clone(),
        })
    }
}
