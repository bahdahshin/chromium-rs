// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/dbus/shill/shill_third_party_vpn_observer.h`: the
//! base of the observers of the signals that the ThirdPartyVpnAdaptor in Shill sends.

/// `ash::ShillThirdPartyVpnObserver`. The C++ virtual destructor is the `Drop` of the
/// implementation.
pub trait ShillThirdPartyVpnObserver {
    /// Called with the packet data that Shill received.
    fn on_packet_received(&self, data: &[u8]);

    /// Called with a platform message from Shill.
    fn on_platform_message(&self, message: u32);
}
