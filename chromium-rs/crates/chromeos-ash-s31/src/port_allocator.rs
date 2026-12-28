// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/port_allocator.{h,cc}`.
//!
//! The C++ classes derive from `webrtc::BasicPortAllocator` and
//! `webrtc::BasicPortAllocatorSession`, which are not available here. This port
//! keeps the parts that the remoting code defines:
//!
//! - [`PortAllocator::apply_network_settings`] computes the port-allocator flags
//!   from the NAT traversal settings and keeps the port range. The base class
//!   `Initialize()` and `SetPortRange()` calls belong to webrtc and are not made.
//! - [`PortAllocator::create_session`] creates a [`PortAllocatorSession`]. It
//!   returns `None` when the network settings have not been applied, where the
//!   C++ `CHECK` aborts.
//! - [`PortAllocatorSession::get_port_configurations`] fetches the ICE config and
//!   builds the [`PortConfiguration`] that the C++ `ConfigReady()` receives. The
//!   config is passed to the callback given to `create_session`.
//!
//! The ICE config comes from a [`IceConfigSource`]. The `TransportContext` of
//! `remoting-host-s12` implements it. The flags are the values of this module, not
//! the webrtc `PORTALLOCATOR_*` values.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use remoting_base_s1::port_range::PortRange;
use remoting_base_s2::protocol::network_settings::NetworkSettings;
use remoting_host_s12::transport_context::TransportContext;
use remoting_protocol_s1::ice_config::{IceConfig, RelayServerConfig, SocketAddress};

/// The port allocator must not use TCP ports. `PORTALLOCATOR_DISABLE_TCP`.
pub const PORTALLOCATOR_DISABLE_TCP: u32 = 1 << 0;
/// The port allocator must not use IPv6. `PORTALLOCATOR_ENABLE_IPV6` is not set.
pub const PORTALLOCATOR_ENABLE_IPV6: u32 = 1 << 1;
/// IPv6 is enabled on Wi-Fi networks too. `PORTALLOCATOR_ENABLE_IPV6_ON_WIFI`.
pub const PORTALLOCATOR_ENABLE_IPV6_ON_WIFI: u32 = 1 << 2;
/// STUN servers are not used. `PORTALLOCATOR_DISABLE_STUN`.
pub const PORTALLOCATOR_DISABLE_STUN: u32 = 1 << 3;
/// Relay servers are not used. `PORTALLOCATOR_DISABLE_RELAY`.
pub const PORTALLOCATOR_DISABLE_RELAY: u32 = 1 << 4;

/// The source of the ICE config, `TransportContext::GetIceConfig()`.
pub trait IceConfigSource {
    /// Calls `callback` with the ICE config, when it is available.
    fn get_ice_config(self: Rc<Self>, callback: Box<dyn FnOnce(&IceConfig)>);
}

impl<F: 'static, A: 'static> IceConfigSource for TransportContext<F, A> {
    fn get_ice_config(self: Rc<Self>, callback: Box<dyn FnOnce(&IceConfig)>) {
        TransportContext::get_ice_config(&self, callback);
    }
}

/// The configuration of the ports of a session, `webrtc::PortConfiguration`: the
/// STUN and relay servers, and the ICE credentials.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortConfiguration {
    /// The STUN servers. Each address is listed once.
    pub stun_servers: Vec<SocketAddress>,
    pub username: String,
    pub password: String,
    /// The relay (TURN) servers, `AddRelay()`.
    pub relays: Vec<RelayServerConfig>,
}

/// `PortAllocator`: the port allocator of remoting sessions.
///
/// The allocator is always held in an `Rc`, so that [`PortAllocator::get_weak_ptr`]
/// can give a `Weak` to it, as `base::WeakPtr` does in C++.
pub struct PortAllocator {
    /// The weak pointer to this object, set when the `Rc` is created.
    weak_self: Weak<PortAllocator>,
    transport_context: Rc<dyn IceConfigSource>,
    // The settings are changed through `&self`, as the object is shared in an `Rc`.
    flags: Cell<u32>,
    port_range: Cell<PortRange>,
    network_settings_applied: Cell<bool>,
}

impl PortAllocator {
    /// The constructor. The webrtc environment, the network manager and the socket
    /// factory of the C++ constructor are not used by this port.
    pub fn new(transport_context: Rc<dyn IceConfigSource>) -> Rc<Self> {
        Rc::new_cyclic(|weak_self| Self {
            weak_self: weak_self.clone(),
            transport_context,
            flags: Cell::new(0),
            port_range: Cell::new(PortRange::default()),
            network_settings_applied: Cell::new(false),
        })
    }

    /// `GetWeakPtr()`. The weak pointer does not keep the allocator alive, and
    /// upgrading it gives `None` once the last `Rc` is dropped.
    pub fn get_weak_ptr(&self) -> Weak<PortAllocator> {
        self.weak_self.clone()
    }

    /// `transport_context()`.
    pub fn transport_context(&self) -> Rc<dyn IceConfigSource> {
        self.transport_context.clone()
    }

    /// `ApplyNetworkSettings()`. It is always PseudoTcp that gives the reliable
    /// channel, so TCP ports are disabled. The IPv6 flags are set as before.
    /// A STUN or relay flag is set when the corresponding NAT traversal bit is not.
    ///
    /// The C++ `DCHECK` that the settings are applied once is not checked, so that
    /// a second call applies the settings again, as a release build does.
    pub fn apply_network_settings(&self, network_settings: &NetworkSettings) {
        let mut flags = PORTALLOCATOR_DISABLE_TCP
            | PORTALLOCATOR_ENABLE_IPV6
            | PORTALLOCATOR_ENABLE_IPV6_ON_WIFI;

        if network_settings.flags & NetworkSettings::NAT_TRAVERSAL_STUN == 0 {
            flags |= PORTALLOCATOR_DISABLE_STUN;
        }
        if network_settings.flags & NetworkSettings::NAT_TRAVERSAL_RELAY == 0 {
            flags |= PORTALLOCATOR_DISABLE_RELAY;
        }

        self.flags.set(flags);
        self.port_range.set(network_settings.port_range);
        self.network_settings_applied.set(true);
    }

    /// The flags that `apply_network_settings` set.
    pub fn flags(&self) -> u32 {
        self.flags.get()
    }

    /// The port range that `apply_network_settings` set.
    pub fn port_range(&self) -> PortRange {
        self.port_range.get()
    }

    /// `CreateSessionInternal()`. Returns `None` when the network settings have not
    /// been applied, where the C++ `CHECK` aborts. `config_ready` is called with the
    /// port configuration of the session, `ConfigReady()` in the C++ base class.
    pub fn create_session(
        &self,
        content_name: &str,
        component: i32,
        ice_ufrag: &str,
        ice_pwd: &str,
        config_ready: Box<dyn Fn(PortConfiguration)>,
    ) -> Option<Rc<PortAllocatorSession>> {
        if !self.network_settings_applied.get() {
            // CHECK: the network settings have not been applied.
            return None;
        }
        Some(Rc::new(PortAllocatorSession {
            transport_context: self.transport_context.clone(),
            flags: self.flags.get(),
            content_name: content_name.to_owned(),
            component,
            username: ice_ufrag.to_owned(),
            password: ice_pwd.to_owned(),
            ice_config: RefCell::new(IceConfig::default()),
            config_ready,
        }))
    }
}

/// `PortAllocatorSession`: the session of one ICE component.
pub struct PortAllocatorSession {
    transport_context: Rc<dyn IceConfigSource>,
    // The flags of the allocator, which the base class session reads with `flags()`.
    flags: u32,
    content_name: String,
    component: i32,
    username: String,
    password: String,
    ice_config: RefCell<IceConfig>,
    config_ready: Box<dyn Fn(PortConfiguration)>,
}

impl PortAllocatorSession {
    /// `relay_enabled()`.
    fn relay_enabled(&self) -> bool {
        self.flags & PORTALLOCATOR_DISABLE_RELAY == 0
    }

    /// The name of the content that this session is for.
    pub fn content_name(&self) -> &str {
        &self.content_name
    }

    /// The ICE component of this session.
    pub fn component(&self) -> i32 {
        self.component
    }

    /// `GetPortConfigurations()`. The ICE config is not requested when both STUN
    /// and relay are disabled. The config is then the empty one.
    pub fn get_port_configurations(self: &Rc<Self>) {
        // Don't need to make ICE config request if both STUN and Relay are disabled.
        if self.flags & PORTALLOCATOR_DISABLE_STUN != 0
            && self.flags & PORTALLOCATOR_DISABLE_RELAY != 0
        {
            // HOST_LOG: skipping the ICE config request.
            self.on_ice_config(&IceConfig::default());
        } else {
            // The callback does nothing once the session is destroyed, as the
            // C++ `WeakPtr` does.
            let weak = Rc::downgrade(self);
            self.transport_context
                .clone()
                .get_ice_config(Box::new(move |ice_config| {
                    if let Some(session) = weak.upgrade() {
                        session.on_ice_config(ice_config);
                    }
                }));
        }
    }

    /// `OnIceConfig()`. Stores the config and passes the port configuration on.
    pub fn on_ice_config(&self, ice_config: &IceConfig) {
        *self.ice_config.borrow_mut() = ice_config.clone();
        (self.config_ready)(self.get_port_configuration());
    }

    /// `GetPortConfiguration()`. The STUN servers come from the stored ICE config,
    /// and the relay servers only when relay is enabled.
    pub fn get_port_configuration(&self) -> PortConfiguration {
        let ice_config = self.ice_config.borrow();

        let mut stun_servers: Vec<SocketAddress> = Vec::new();
        for host in &ice_config.stun_servers {
            // webrtc::ServerAddresses is a set: an address is added once.
            if !stun_servers.contains(host) {
                stun_servers.push(host.clone());
            }
        }

        let mut relays = Vec::new();
        if self.relay_enabled() {
            relays.extend(ice_config.turn_servers.iter().cloned());
        }

        PortConfiguration {
            stun_servers,
            username: self.username.clone(),
            password: self.password.clone(),
            relays,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An ICE config source that answers at once with the config it holds.
    struct FakeIceConfigSource {
        config: IceConfig,
    }

    impl IceConfigSource for FakeIceConfigSource {
        fn get_ice_config(self: Rc<Self>, callback: Box<dyn FnOnce(&IceConfig)>) {
            callback(&self.config);
        }
    }

    fn source() -> Rc<dyn IceConfigSource> {
        Rc::new(FakeIceConfigSource {
            config: IceConfig::default(),
        })
    }

    #[test]
    fn get_weak_ptr_upgrades_while_allocator_is_alive() {
        let allocator = PortAllocator::new(source());
        let weak = allocator.get_weak_ptr();
        let upgraded = weak.upgrade().expect("the allocator is alive");
        assert!(Rc::ptr_eq(&upgraded, &allocator));
    }

    #[test]
    fn get_weak_ptr_is_empty_after_allocator_is_dropped() {
        let allocator = PortAllocator::new(source());
        let weak = allocator.get_weak_ptr();
        drop(allocator);
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn get_weak_ptr_is_the_same_for_every_call() {
        let allocator = PortAllocator::new(source());
        assert!(Weak::ptr_eq(
            &allocator.get_weak_ptr(),
            &allocator.get_weak_ptr()
        ));
    }

    #[test]
    fn create_session_fails_before_network_settings_are_applied() {
        let allocator = PortAllocator::new(source());
        let session = allocator.create_session("content", 1, "ufrag", "pwd", Box::new(|_| {}));
        assert!(session.is_none());
    }

    #[test]
    fn apply_network_settings_disables_stun_and_relay_without_nat_traversal() {
        let allocator = PortAllocator::new(source());
        allocator.apply_network_settings(&NetworkSettings::with_flags(0));
        assert_eq!(
            allocator.flags(),
            PORTALLOCATOR_DISABLE_TCP
                | PORTALLOCATOR_ENABLE_IPV6
                | PORTALLOCATOR_ENABLE_IPV6_ON_WIFI
                | PORTALLOCATOR_DISABLE_STUN
                | PORTALLOCATOR_DISABLE_RELAY
        );
        assert!(allocator
            .create_session("content", 1, "ufrag", "pwd", Box::new(|_| {}))
            .is_some());
    }
}
