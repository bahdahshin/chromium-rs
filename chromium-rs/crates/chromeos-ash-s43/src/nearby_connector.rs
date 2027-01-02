// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/public/cpp/client/nearby_connector.h`.
//!
//! The C++ class implements `mojom::NearbyConnector` and keeps a `ReceiverSet`.
//! Here the implementation is passed to [`NearbyConnector::generate_pending_remote`]
//! as an `Rc`, and the set holds it.

use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, PendingRemote, ReceiverSet};
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::nearby_connector::NearbyConnector as MojomNearbyConnector;

/// The receiver set of the Nearby connector.
#[derive(Default)]
pub struct NearbyConnector {
    receiver_set: ReceiverSet<dyn MojomNearbyConnector>,
}

impl NearbyConnector {
    /// Creates a connector with no receivers.
    pub fn new() -> Self {
        Self::default()
    }

    /// `GeneratePendingRemote()`: binds a new pipe whose receiver calls
    /// `implementation`, and returns the remote end.
    pub fn generate_pending_remote(
        &self,
        queue: &TaskQueue,
        implementation: Rc<dyn MojomNearbyConnector>,
    ) -> PendingRemote<dyn MojomNearbyConnector> {
        let (remote, receiver) = pipe::<dyn MojomNearbyConnector>(queue);
        self.receiver_set.add(implementation, receiver);
        remote
    }
}
