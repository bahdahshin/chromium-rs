// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/data_type_connector.h`.

use components_sync_base_2::DataType;

/// Connects and disconnects the workers of the sync engine to the data types.
///
/// `DataTypeActivationResponse` is not ported by any crate of the tree, so it
/// is an associated type here. In production the response owns a processor
/// proxy that is safe to call from the sync sequence.
pub trait DataTypeConnector {
    /// `DataTypeActivationResponse`.
    type ActivationResponse;

    /// Connects a worker on the sync sequence and `data_type`'s processor on the
    /// model sequence.
    fn connect_data_type(
        &mut self,
        data_type: DataType,
        activation_response: Box<Self::ActivationResponse>,
    );

    /// Disconnects the worker from `data_type`'s processor, and stops syncing the
    /// type. This is the chance to clear the state of the type. It also stops the
    /// requests for updates, and aborts the commits in progress. Does nothing if
    /// the type is not connected.
    fn disconnect_data_type(&mut self, data_type: DataType);
}
