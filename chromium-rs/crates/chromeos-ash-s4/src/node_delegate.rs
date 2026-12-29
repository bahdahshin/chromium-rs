// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/core/ports/node_delegate.h`.

use chromeos_ash_s1::ports_name::NodeName;

use crate::event::ScopedEvent;
use crate::port_ref::PortRef;

/// `mojo_legacy::core::ports::NodeDelegate`: what a node does with the events
/// and port changes that the ports produce.
pub trait NodeDelegate {
    /// Forwards an event, possibly asynchronously, to `node`.
    fn forward_event(&mut self, node: NodeName, event: ScopedEvent);

    /// Broadcasts an event to all nodes.
    fn broadcast_event(&mut self, event: ScopedEvent);

    /// Says that the status of the port has changed recently. The node is asked
    /// for the latest status of the port. The notification can be spurious if
    /// another thread changes the port at the same time.
    fn port_status_changed(&mut self, port_ref: &PortRef);
}
