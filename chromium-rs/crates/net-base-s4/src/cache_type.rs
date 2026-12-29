// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/cache_type.h`.

/// The kind of storage behind a cache.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CacheType {
    /// Disk is used as the backing storage.
    #[default]
    DiskCache,
    /// Data is stored only in memory.
    MemoryCache,
    /// No longer in use.
    RemovedMediaCache,
    /// Special case of `DiskCache`. Optimizes for cases where auto-eviction is
    /// not desired, such as cache_storage and the service worker script cache.
    AppCache,
    /// Backing store for the GL shader cache.
    ShaderCache,
    /// Backing store for renderer generated data like bytecode for JavaScript.
    GeneratedByteCodeCache,
    /// Backing store for renderer generated data like native code for WebAssembly.
    GeneratedNativeCodeCache,
    /// Backing store for renderer generated data like bytecode for WebUI pages.
    GeneratedWebuiByteCodeCache,
}

/// The implementation of a cache backend.
///
/// `ENABLE_DISK_CACHE_SQL_BACKEND` is off in this port, so the experimental
/// SQL backend is not listed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BackendType {
    /// Chooses the backend by default.
    #[default]
    CacheBackendDefault,
    /// The `BackendImpl`.
    CacheBackendBlockfile,
    /// The `SimpleBackendImpl`.
    CacheBackendSimple,
}
