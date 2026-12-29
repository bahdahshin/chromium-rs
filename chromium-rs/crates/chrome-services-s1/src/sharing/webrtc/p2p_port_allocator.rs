// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/webrtc/p2p_port_allocator.{h,cc}`.
//!
//! Only `Config` is ported. `P2PPortAllocator` derives from
//! `webrtc::BasicPortAllocator`, whose header is not in the source tree. Its
//! constructor sets flags from the `PORTALLOCATOR_*` constants, and those
//! values cannot be compared with the header, so the constructor is not ported.

/// `sharing::P2PPortAllocator::Config`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    /// Enables non-proxied UDP-based transport. When false, all UDP traffic is
    /// off until a UDP-supporting proxy RETURN is available.
    pub enable_nonproxied_udp: bool,
    /// Requests binding to individual NICs. Whether multiple routes is allowed
    /// depends on the mic and camera permission check. When false, or when the
    /// permission is denied, a single local candidate is made from the default
    /// local address.
    pub enable_multiple_routes: bool,
    /// Exposes the default local address. Only in effect when
    /// `enable_multiple_routes` is false or the permission check is denied.
    pub enable_default_local_candidate: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enable_nonproxied_udp: true,
            enable_multiple_routes: true,
            enable_default_local_candidate: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_defaults_enable_everything() {
        let config = Config::default();
        assert!(config.enable_nonproxied_udp);
        assert!(config.enable_multiple_routes);
        assert!(config.enable_default_local_candidate);
    }
}
