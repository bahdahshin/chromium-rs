// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/port_allocator_factory.{h,cc}`.
//!
//! `Allocator` is the `webrtc::PortAllocator` of the C++ interface, which is not
//! ported. `TransportContext` is the `TransportContext` class, which is not in
//! this slice.

use std::rc::{Rc, Weak};

use remoting_base_s2::protocol::network_settings::NetworkSettings;

use crate::session_options_provider::SessionOptionsProvider;

/// Applies the network settings to the allocator that was created with it.
pub type ApplyNetworkSettingsCallback = Box<dyn FnOnce(&NetworkSettings)>;

/// The result of [`PortAllocatorFactory::create_port_allocator`].
pub struct CreatePortAllocatorResult<Allocator: ?Sized> {
    /// The allocator. It is `None` when the factory does not make one.
    pub allocator: Option<Box<Allocator>>,
    /// Applies new network settings to the allocator.
    pub apply_network_settings: Option<ApplyNetworkSettingsCallback>,
}

impl<Allocator: ?Sized> Default for CreatePortAllocatorResult<Allocator> {
    fn default() -> Self {
        Self {
            allocator: None,
            apply_network_settings: None,
        }
    }
}

/// Creates the port allocator of a connection.
pub trait PortAllocatorFactory<TransportContext: ?Sized> {
    type Allocator: ?Sized;

    /// Creates a port allocator for the transport context and the session
    /// options.
    fn create_port_allocator(
        &mut self,
        transport_context: Rc<TransportContext>,
        session_options_provider: Weak<dyn SessionOptionsProvider>,
    ) -> CreatePortAllocatorResult<Self::Allocator>;
}
