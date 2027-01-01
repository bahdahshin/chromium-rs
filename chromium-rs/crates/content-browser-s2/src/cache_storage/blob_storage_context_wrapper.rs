// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/cache_storage/blob_storage_context_wrapper.{h,cc}`.

use std::rc::Rc;

use chromium_mojom::bindings::{PendingRemote, Remote};
use chromium_mojom::components::services::storage::public::mojom::blob_storage_context::BlobStorageContext;

/// `content::BlobStorageContextWrapper`: a shared wrapper for the
/// `BlobStorageContext` remote.
///
/// Everything in this wrapper must be used from the same sequence. The
/// sequence checker of the C++ is not ported: the wrapper is used from one
/// thread, and the remote is bound where it is created.
pub struct BlobStorageContextWrapper {
    context: Remote<dyn BlobStorageContext>,
}

impl BlobStorageContextWrapper {
    /// `BlobStorageContextWrapper(context)`: binds the remote. Returns the
    /// shared wrapper (`base::RefCounted`).
    pub fn new(context: PendingRemote<dyn BlobStorageContext>) -> Rc<Self> {
        Rc::new(Self {
            context: context.bind(),
        })
    }

    /// `context()`: the bound remote.
    pub fn context(&self) -> &Remote<dyn BlobStorageContext> {
        &self.context
    }
}
