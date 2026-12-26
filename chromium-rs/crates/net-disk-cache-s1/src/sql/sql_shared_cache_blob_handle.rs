// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/sql/sql_shared_cache_blob_handle.h`.
//!
//! `SqlSharedCacheBlobHandle` is a reference-counted handle that keeps a blob
//! of the shared cache open. It has no members of its own: the SQLite blob
//! handle is owned by the database. In Rust, the handle is an implementation of
//! this trait, held in an `Rc` or `Arc`. The C++ destructor closes the blob, so
//! the implementation's `Drop` does that.

/// `SqlSharedCacheBlobHandle`: an open blob of the shared cache.
pub trait SqlSharedCacheBlobHandle {}
