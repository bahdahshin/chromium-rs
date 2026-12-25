// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/cache_encryption_delegate.h`.

use std::rc::Rc;

use crate::disk_cache::BackendFileOperationsFactory;
use crate::trivial_cache_entry_hasher::CacheEntryHasher;

/// `net::CacheEncryptionDelegate`. An interface that supplies the encryption
/// of the cache. The implementation is not ported.
pub trait CacheEncryptionDelegate {
    /// `Init`: starts the encryption. `callback` gets the result, as an error
    /// code.
    fn init(&mut self, callback: Box<dyn FnOnce(i32)>);

    /// `GetEncryptionFileOperationsFactory`: the factory that encrypts the
    /// file operations, or `None` if there is none. C++ returns a pointer that
    /// the delegate owns, so the factory is shared here.
    fn get_encryption_file_operations_factory(
        &mut self,
        file_operations_factory: Option<Rc<dyn BackendFileOperationsFactory>>,
    ) -> Option<Rc<dyn BackendFileOperationsFactory>>;

    /// `GetCacheEntryHasher`. `None` if there is no hasher.
    fn get_cache_entry_hasher(&mut self) -> Option<Box<dyn CacheEntryHasher>>;
}
