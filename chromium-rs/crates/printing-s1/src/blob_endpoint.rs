// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/indexed_db/instance/blob_endpoint.h`.
//!
//! The C++ class implements three Mojo interfaces. Here they are supertraits,
//! and the implementation is the caller's.

use chromium_mojom::bindings::PendingReceiver;
use chromium_mojom::components::services::storage::public::mojom::blob_storage_context::{
    BlobDataItemReader, BlobStorageContext,
};
use chromium_mojom::services::network::public::mojom::data_pipe_getter::DataPipeGetter;
use chromium_mojom::third_party::blink::public::mojom::blob::blob::Blob;

/// `content::indexed_db::BlobEndpoint`.
pub trait BlobEndpoint: Blob + DataPipeGetter + BlobDataItemReader {
    /// `AddReceiver`: like `blink::mojom::Blob::Clone()`, but called by the
    /// owner of `self`.
    fn add_receiver(
        &mut self,
        receiver: PendingReceiver<dyn Blob>,
        blob_registry: &dyn BlobStorageContext,
    );

    /// `ReleaseDatabaseResources`: releases temporary database resources, if
    /// any, to unblock database operations. Implementations may override it.
    fn release_database_resources(&mut self) {}
}
