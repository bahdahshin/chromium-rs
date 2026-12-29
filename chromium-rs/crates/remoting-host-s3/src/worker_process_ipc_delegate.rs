// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/worker_process_ipc_delegate.h`.

use chromium_mojom::bindings::InterfaceEndpointHandle;

/// Receives the events of the IPC channel to a worker process.
pub trait WorkerProcessIpcDelegate {
    /// A client has been connected to the channel.
    fn on_channel_connected(&mut self, peer_pid: i32);

    /// A permanent error was encountered.
    fn on_permanent_error(&mut self, exit_code: i32);

    /// The worker process stopped, for any reason.
    fn on_worker_process_stopped(&mut self);

    /// The client sent a request for an associated interface.
    fn on_associated_interface_request(
        &mut self,
        interface_name: &str,
        handle: InterfaceEndpointHandle,
    );
}
