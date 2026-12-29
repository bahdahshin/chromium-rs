// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/enterprise/encryption/encrypted_backend_file_operations.{h,cc}`.
//!
//! The operations decorate the file operations of a disk cache backend. Every
//! file that is opened is wrapped in an [`EncryptedCacheFile`]. The other
//! operations are passed on as they are.

use std::path::Path;
use std::rc::Rc;

use crypto_s1::process_bound_string::ProcessBoundString;
use crypto_s2::aead::AeadLibrary;
use net_http_s4::cache_file::CacheFile;
use net_http_s4::disk_cache::{
    BackendFileOperations, DeleteFileMode, FileEnumerator, FileError, FileInfo,
    UnboundBackendFileOperations,
};
use net_http_s4::external::SequencedTaskRunner;

use super::encrypted_cache_file::{CryptoDeps, EncryptedCacheFile};

/// `UnboundEncryptedBackendFileOperations`.
pub struct UnboundEncryptedBackendFileOperations<L: AeadLibrary> {
    decorated_ops: Box<dyn UnboundBackendFileOperations>,
    primary_key: ProcessBoundString,
    deps: CryptoDeps<L>,
}

impl<L: AeadLibrary + 'static> UnboundEncryptedBackendFileOperations<L> {
    /// `UnboundEncryptedBackendFileOperations(decorated_ops, primary_key)`.
    pub fn new(
        decorated_ops: Box<dyn UnboundBackendFileOperations>,
        primary_key: &ProcessBoundString,
        deps: CryptoDeps<L>,
    ) -> Self {
        Self {
            decorated_ops,
            primary_key: primary_key.clone(),
            deps,
        }
    }
}

impl<L: AeadLibrary + 'static> UnboundBackendFileOperations
    for UnboundEncryptedBackendFileOperations<L>
{
    /// `Bind`.
    fn bind(&mut self, task_runner: Rc<dyn SequencedTaskRunner>) -> Box<dyn BackendFileOperations> {
        Box::new(EncryptedBackendFileOperations::new(
            self.decorated_ops.bind(task_runner),
            &self.primary_key,
            self.deps.clone(),
        ))
    }
}

/// `EncryptedBackendFileOperations`.
pub struct EncryptedBackendFileOperations<L: AeadLibrary> {
    decorated_backend: Box<dyn BackendFileOperations>,
    primary_key: ProcessBoundString,
    deps: CryptoDeps<L>,
}

impl<L: AeadLibrary + 'static> EncryptedBackendFileOperations<L> {
    /// `EncryptedBackendFileOperations(decorated_backend, primary_key)`.
    pub fn new(
        decorated_backend: Box<dyn BackendFileOperations>,
        primary_key: &ProcessBoundString,
        deps: CryptoDeps<L>,
    ) -> Self {
        Self {
            decorated_backend,
            primary_key: primary_key.clone(),
            deps,
        }
    }
}

impl<L: AeadLibrary + 'static> BackendFileOperations for EncryptedBackendFileOperations<L> {
    /// `CreateDirectory`.
    fn create_directory(&mut self, path: &Path) -> bool {
        self.decorated_backend.create_directory(path)
    }

    /// `PathExists`.
    fn path_exists(&mut self, path: &Path) -> bool {
        self.decorated_backend.path_exists(path)
    }

    /// `DirectoryExists`.
    fn directory_exists(&mut self, path: &Path) -> bool {
        self.decorated_backend.directory_exists(path)
    }

    /// `OpenFile`: the file is wrapped in an encryption layer.
    fn open_file(&mut self, path: &Path, flags: u32) -> Box<dyn CacheFile> {
        let file = self.decorated_backend.open_file(path, flags);
        Box::new(EncryptedCacheFile::new(
            file,
            &self.primary_key,
            self.deps.clone(),
        ))
    }

    /// `DeleteFile`.
    fn delete_file(&mut self, path: &Path, mode: DeleteFileMode) -> bool {
        self.decorated_backend.delete_file(path, mode)
    }

    /// `ReplaceFile`.
    fn replace_file(&mut self, from_path: &Path, to_path: &Path, error: &mut FileError) -> bool {
        self.decorated_backend
            .replace_file(from_path, to_path, error)
    }

    /// `GetFileInfo`.
    fn get_file_info(&mut self, path: &Path) -> Option<FileInfo> {
        self.decorated_backend.get_file_info(path)
    }

    /// `EnumerateFiles`.
    fn enumerate_files(&mut self, path: &Path) -> Box<dyn FileEnumerator> {
        self.decorated_backend.enumerate_files(path)
    }

    /// `CleanupDirectory`.
    fn cleanup_directory(&mut self, path: &Path, callback: Box<dyn FnOnce(bool)>) {
        self.decorated_backend.cleanup_directory(path, callback)
    }

    /// `Unbind`.
    fn unbind(&mut self) -> Box<dyn UnboundBackendFileOperations> {
        Box::new(UnboundEncryptedBackendFileOperations::new(
            self.decorated_backend.unbind(),
            &self.primary_key,
            self.deps.clone(),
        ))
    }

    /// `IsEncrypted`: always true.
    fn is_encrypted(&self) -> bool {
        true
    }
}
