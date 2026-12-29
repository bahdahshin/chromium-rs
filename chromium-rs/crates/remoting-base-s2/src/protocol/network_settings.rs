// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The network settings of a session. Ports
//! `remoting/protocol/network_settings.{h,cc}`.

use chromium_base::time::TimeDelta;
use remoting_base_s1::port_range::PortRange;
use remoting_base_s1::session_policies::SessionPolicies;

/// The network settings of a session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetworkSettings {
    /// The NAT traversal flags: a combination of the `NAT_TRAVERSAL_*` values.
    pub flags: u32,
    /// The range of ports used by P2P sessions. A null range allows all ports.
    pub port_range: PortRange,
    /// The ICE timeout.
    pub ice_timeout: TimeDelta,
    /// The number of ICE reconnect attempts.
    pub ice_reconnect_attempts: i32,
}

impl NetworkSettings {
    /// When hosts are configured with NAT traversal disabled, they also limit
    /// their P2P ports to this range, so that sessions may be blocked or
    /// unblocked with firewall rules.
    pub const DEFAULT_MIN_PORT: u16 = 12400;
    pub const DEFAULT_MAX_PORT: u16 = 12409;

    /// Do not use STUN or relay servers. Accept incoming P2P connection
    /// attempts, but do not initiate any. This ensures that the peer is on the
    /// same network. The connection always fails if both ends use this mode.
    pub const NAT_TRAVERSAL_DISABLED: u32 = 0x0;
    /// Allow outgoing connections, even when STUN and RELAY are not enabled.
    pub const NAT_TRAVERSAL_OUTGOING: u32 = 0x1;
    /// Active NAT traversal using STUN.
    pub const NAT_TRAVERSAL_STUN: u32 = 0x2;
    /// Allow the use of relay servers when a direct connection is not available.
    pub const NAT_TRAVERSAL_RELAY: u32 = 0x4;
    /// Active NAT traversal using STUN and relay servers.
    pub const NAT_TRAVERSAL_FULL: u32 =
        Self::NAT_TRAVERSAL_STUN | Self::NAT_TRAVERSAL_RELAY | Self::NAT_TRAVERSAL_OUTGOING;

    /// Settings with `flags`, and the default port range, timeout and attempts.
    /// The C++ constructor is `explicit`, so this is a function here.
    pub fn with_flags(flags: u32) -> Self {
        Self {
            flags,
            ..Self::default()
        }
    }

    /// Settings from the session policies. `NetworkSettings(const SessionPolicies&)`.
    pub fn from_session_policies(policies: &SessionPolicies) -> Self {
        let mut settings = Self {
            port_range: policies.host_udp_port_range,
            ..Self::default()
        };
        if policies.allow_stun_connections.unwrap_or(true)
            || policies.allow_relayed_connections.unwrap_or(true)
        {
            settings.flags |= Self::NAT_TRAVERSAL_OUTGOING;
        } else if settings.port_range.is_null() {
            // For legacy reasons the port range is restricted to a set of default
            // values when NAT traversal is disabled, even if the policies do not
            // set a port range. The bounds are valid, so the range is always created.
            if let Some(range) = PortRange::create(Self::DEFAULT_MIN_PORT, Self::DEFAULT_MAX_PORT) {
                settings.port_range = range;
            }
        }
        if policies.allow_stun_connections.unwrap_or(true) {
            settings.flags |= Self::NAT_TRAVERSAL_STUN;
        }
        if policies.allow_relayed_connections.unwrap_or(true) {
            settings.flags |= Self::NAT_TRAVERSAL_RELAY;
        }
        settings
    }
}

impl Default for NetworkSettings {
    /// The C++ default constructor: no NAT traversal, no port range, a 15 second
    /// ICE timeout and 2 reconnect attempts.
    fn default() -> Self {
        Self {
            flags: Self::NAT_TRAVERSAL_DISABLED,
            port_range: PortRange::default(),
            ice_timeout: TimeDelta::from_secs(15),
            ice_reconnect_attempts: 2,
        }
    }
}

#[cfg(test)]
mod tests {
    use remoting_base_s1::port_range::PortRange;
    use remoting_base_s1::session_policies::SessionPolicies;

    use super::NetworkSettings;

    #[test]
    fn create_from_session_policies_implicit_no_restrictions() {
        let settings = NetworkSettings::from_session_policies(&SessionPolicies::default());
        assert_eq!(settings.flags, NetworkSettings::NAT_TRAVERSAL_FULL);
        assert!(settings.port_range.is_null());
    }

    #[test]
    fn create_from_session_policies_explicit_no_restrictions() {
        let session_policies = SessionPolicies {
            allow_stun_connections: Some(true),
            allow_relayed_connections: Some(true),
            ..SessionPolicies::default()
        };
        let settings = NetworkSettings::from_session_policies(&session_policies);
        assert_eq!(settings.flags, NetworkSettings::NAT_TRAVERSAL_FULL);
        assert!(settings.port_range.is_null());
    }

    #[test]
    fn create_from_session_policies_restricted_port_range() {
        let port_range = PortRange::create(100, 200).expect("100..=200 is a valid range");
        let session_policies = SessionPolicies {
            host_udp_port_range: port_range,
            ..SessionPolicies::default()
        };
        let settings = NetworkSettings::from_session_policies(&session_policies);
        assert_eq!(settings.flags, NetworkSettings::NAT_TRAVERSAL_FULL);
        assert_eq!(settings.port_range, port_range);
    }

    #[test]
    fn create_from_session_policies_relay_disabled() {
        let session_policies = SessionPolicies {
            allow_relayed_connections: Some(false),
            ..SessionPolicies::default()
        };
        let settings = NetworkSettings::from_session_policies(&session_policies);
        assert_eq!(
            settings.flags,
            NetworkSettings::NAT_TRAVERSAL_OUTGOING | NetworkSettings::NAT_TRAVERSAL_STUN
        );
        assert!(settings.port_range.is_null());
    }

    #[test]
    fn create_from_session_policies_stun_disabled() {
        let session_policies = SessionPolicies {
            allow_stun_connections: Some(false),
            ..SessionPolicies::default()
        };
        let settings = NetworkSettings::from_session_policies(&session_policies);
        assert_eq!(
            settings.flags,
            NetworkSettings::NAT_TRAVERSAL_OUTGOING | NetworkSettings::NAT_TRAVERSAL_RELAY
        );
        assert!(settings.port_range.is_null());
    }

    #[test]
    fn create_from_session_policies_nat_traversal_disabled_default_port_range() {
        let session_policies = SessionPolicies {
            allow_stun_connections: Some(false),
            allow_relayed_connections: Some(false),
            ..SessionPolicies::default()
        };
        let settings = NetworkSettings::from_session_policies(&session_policies);
        assert_eq!(settings.flags, NetworkSettings::NAT_TRAVERSAL_DISABLED);
        assert_eq!(
            settings.port_range.min_port(),
            NetworkSettings::DEFAULT_MIN_PORT
        );
        assert_eq!(
            settings.port_range.max_port(),
            NetworkSettings::DEFAULT_MAX_PORT
        );
    }
}
