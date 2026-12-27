// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/data_type_connector_proxy.h` and `.cc`.
//!
//! The C++ posts each call to the sequence of the wrapped connector, through a
//! `SequencedTaskRunner` and a `WeakPtr`. Here the wrapped connector is shared
//! behind a `Mutex`, held through a `Weak`, and each call is posted to the
//! queue of another thread with a [`RemotePoster`]. The call does nothing when
//! the connector is gone by the time the task runs, as with the C++ `WeakPtr`.

use std::sync::{Mutex, Weak};

use chromium_base::task::RemotePoster;
use components_sync_base_2::DataType;
use components_sync_s1::engine::data_type_connector::DataTypeConnector;

/// `DataTypeConnectorProxy`: a [`DataTypeConnector`] that forwards each call to
/// the thread of the wrapped connector.
pub struct DataTypeConnectorProxy<C: DataTypeConnector> {
    /// `task_runner_`: posts to the thread where the connector lives.
    task_runner: RemotePoster,
    /// `data_type_connector_`: the connector this object is wrapping.
    data_type_connector: Weak<Mutex<C>>,
}

impl<C: DataTypeConnector> DataTypeConnectorProxy<C> {
    /// `DataTypeConnectorProxy(task_runner, data_type_connector)`.
    pub fn new(task_runner: RemotePoster, data_type_connector: Weak<Mutex<C>>) -> Self {
        Self {
            task_runner,
            data_type_connector,
        }
    }
}

impl<C> DataTypeConnector for DataTypeConnectorProxy<C>
where
    C: DataTypeConnector + Send + 'static,
    C::ActivationResponse: Send + 'static,
{
    type ActivationResponse = C::ActivationResponse;

    fn connect_data_type(
        &mut self,
        data_type: DataType,
        activation_response: Box<Self::ActivationResponse>,
    ) {
        let connector = self.data_type_connector.clone();
        self.task_runner.post(move || {
            if let Some(connector) = connector.upgrade() {
                if let Ok(mut connector) = connector.lock() {
                    connector.connect_data_type(data_type, activation_response);
                }
            }
        });
    }

    fn disconnect_data_type(&mut self, data_type: DataType) {
        let connector = self.data_type_connector.clone();
        self.task_runner.post(move || {
            if let Some(connector) = connector.upgrade() {
                if let Ok(mut connector) = connector.lock() {
                    connector.disconnect_data_type(data_type);
                }
            }
        });
    }
}
