// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/chromium_port_allocator_factory.{h,cc}`.
//!
//! The C++ builds a `PortAllocator` from the webrtc environment, a
//! `webrtc::BasicNetworkManager` on the socket factory of the transport context,
//! and a [`crate::chromium_socket_factory::ChromiumPacketSocketFactory`]. The
//! Rust `PortAllocator` of `chromeos-ash-s31` takes only the transport context:
//! its constructor does not keep the network manager or the packet socket
//! factory. So this factory builds the allocator from the transport context
//! alone, and the session options are not used.

use std::rc::{Rc, Weak};

use chromeos_ash_s31::port_allocator::{IceConfigSource, PortAllocator};
use remoting_base_s2::protocol::network_settings::NetworkSettings;
use remoting_protocol_s1::port_allocator_factory::{
    CreatePortAllocatorResult, PortAllocatorFactory,
};
use remoting_protocol_s1::session_options_provider::SessionOptionsProvider;

/// `ChromiumPortAllocatorFactory`: makes the port allocators of the transport.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChromiumPortAllocatorFactory;

impl ChromiumPortAllocatorFactory {
    /// The constructor. The factory has no state.
    pub fn new() -> Self {
        Self
    }
}

impl<TransportContext: IceConfigSource + 'static> PortAllocatorFactory<TransportContext>
    for ChromiumPortAllocatorFactory
{
    /// The allocator is shared: the result keeps one reference, and the weak
    /// pointer of `apply_network_settings` uses the other.
    type Allocator = Rc<PortAllocator>;

    /// `CreatePortAllocator()`. The result's `apply_network_settings` calls the
    /// allocator while it is alive, and does nothing after that.
    fn create_port_allocator(
        &mut self,
        transport_context: Rc<TransportContext>,
        _session_options_provider: Weak<dyn SessionOptionsProvider>,
    ) -> CreatePortAllocatorResult<Self::Allocator> {
        let allocator = PortAllocator::new(transport_context);
        let weak_allocator = allocator.get_weak_ptr();
        CreatePortAllocatorResult {
            allocator: Some(Box::new(allocator)),
            apply_network_settings: Some(Box::new(move |network_settings: &NetworkSettings| {
                if let Some(allocator) = weak_allocator.upgrade() {
                    allocator.apply_network_settings(network_settings);
                }
            })),
        }
    }
}
