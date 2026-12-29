// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/service/shared_image/shared_image_pool_service.h` and
//! `.cc`.
//!
//! The C++ class keeps a `SharedImageFactory*` that outlives it. It is not
//! stored here: `SharedImageFactory` is not ported, and nothing in this file
//! uses the pointer.

use chromium_mojom::bindings::{PendingRemote, Remote};
use chromium_mojom::gpu::ipc::common::shared_image_pool_client_interface::SharedImagePoolClientInterface;
use gpu_command_buffer_s3::shared_image_pool_id::SharedImagePoolId;

/// `gpu::SharedImagePoolService`: tells the client of a pool when the pool is
/// cleared.
pub struct SharedImagePoolService {
    /// The unguessable ID that identifies this pool.
    pool_id: SharedImagePoolId,
    /// The Mojo connection to the `SharedImagePool` in the client process.
    client_remote: Remote<dyn SharedImagePoolClientInterface>,
}

impl SharedImagePoolService {
    /// `SharedImagePoolService(pool_id, client_remote, factory)`.
    pub fn new(
        pool_id: SharedImagePoolId,
        client_remote: PendingRemote<dyn SharedImagePoolClientInterface>,
    ) -> Self {
        Self {
            pool_id,
            client_remote: client_remote.bind(),
        }
    }

    /// `NotifyClearPool()`: calls `OnClearPool` on the client. Does nothing if
    /// the remote is not bound. The call is dropped when the client is gone, as
    /// in Mojo.
    pub fn notify_clear_pool(&self) {
        self.client_remote.call(|client| client.on_clear_pool());
    }

    /// `GetPoolId()`.
    pub fn get_pool_id(&self) -> SharedImagePoolId {
        self.pool_id
    }
}
