// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/public/browser/session_storage_namespace_handle.{h,cc}`: a handle
//! to a session storage namespace, and the map from storage partitions to
//! handles.

use crate::storage_partition_config::StoragePartitionConfig;
use content_public_s2::browser_context::BrowserContext;
use std::collections::BTreeMap;
use std::rc::Rc;

/// `content::SessionStorageNamespaceHandle`, as the interface that the
/// embedder implements. Its methods are not `const` in C++, so they take
/// `&self` here, and the implementation uses interior mutability. The
/// destructor is the implementation's `Drop`.
pub trait SessionStorageNamespaceHandle {
    /// `id()`: the ID of the namespace.
    fn id(&self) -> &str;

    /// `SetShouldPersist(bool)`.
    fn set_should_persist(&self, should_persist: bool);

    /// `should_persist()`.
    fn should_persist(&self) -> bool;
}

/// `content::SessionStorageNamespaceHandleMap`. It is a `std::map` in C++,
/// ordered by the `<=>` of the keys, which is the order of `BTreeMap`.
pub type SessionStorageNamespaceHandleMap =
    BTreeMap<StoragePartitionConfig, Rc<dyn SessionStorageNamespaceHandle>>;

/// `CreateMapWithDefaultSessionStorageNamespace(BrowserContext*,
/// scoped_refptr<SessionStorageNamespaceHandle>)`: a map that holds only the
/// default partition of `browser_context`, with `session_storage_namespace`.
pub fn create_map_with_default_session_storage_namespace<B: BrowserContext + ?Sized>(
    browser_context: &B,
    session_storage_namespace: Rc<dyn SessionStorageNamespaceHandle>,
) -> SessionStorageNamespaceHandleMap {
    let mut session_storage_namespace_map = SessionStorageNamespaceHandleMap::new();
    session_storage_namespace_map.insert(
        StoragePartitionConfig::create_default(browser_context),
        session_storage_namespace,
    );
    session_storage_namespace_map
}
