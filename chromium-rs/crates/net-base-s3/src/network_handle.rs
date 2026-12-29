// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/network_handle.h` and `net/base/network_handle.cc`.

use std::sync::atomic::{AtomicBool, Ordering};

use net_base_s1::ip_address::IPAddress;
use net_base_s2::ip_endpoint::IPEndPoint;

/// `net::handles::NetworkHandle`: an opaque handle for a device-wide connection
/// to a network. Its meaning depends on the platform.
pub type NetworkHandle = i64;

/// `net::handles::kInvalidNetworkHandle`.
pub const INVALID_NETWORK_HANDLE: NetworkHandle = -1;

static EMULATE_NETWORK_BINDING_FOR_TESTING: AtomicBool = AtomicBool::new(false);

/// `net::handles::SetEmulateNetworkBindingForTesting`.
pub fn set_emulate_network_binding_for_testing(enabled: bool) {
    EMULATE_NETWORK_BINDING_FOR_TESTING.store(enabled, Ordering::Relaxed);
}

/// `net::handles::GetEmulateNetworkBindingForTesting`.
pub fn get_emulate_network_binding_for_testing() -> bool {
    EMULATE_NETWORK_BINDING_FOR_TESTING.load(Ordering::Relaxed)
}

/// `net::handles::MaybeTranslateEmulatedNetworkAddressForTesting`.
///
/// If network binding emulation is enabled and `target_network` is not
/// `INVALID_NETWORK_HANDLE`, the destination IPv4 loopback address 127.0.0.1
/// becomes 127.0.0.X, where X is `target_network`. Otherwise `address` is
/// returned unchanged.
///
/// The C++ `CHECK`s that `target_network` is in 2..=254 and that the test
/// binary is running (`CHECK_IS_TEST`) abort. Here an out-of-range
/// `target_network` gives `address` unchanged. There is no test-only check in
/// this crate.
pub fn maybe_translate_emulated_network_address_for_testing(
    address: &IPEndPoint,
    target_network: NetworkHandle,
) -> IPEndPoint {
    if get_emulate_network_binding_for_testing()
        && target_network != INVALID_NETWORK_HANDLE
        && *address.address() == IPAddress::ipv4_localhost()
    {
        if let Ok(last_octet) = u8::try_from(target_network) {
            if (2..=254).contains(&last_octet) {
                return IPEndPoint::new(
                    IPAddress::from_ipv4(127, 0, 0, last_octet),
                    address.port(),
                    None,
                );
            }
        }
    }
    address.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn localhost(port: u16) -> IPEndPoint {
        IPEndPoint::new(IPAddress::ipv4_localhost(), port, None)
    }

    #[test]
    fn invalid_handle_is_minus_one() {
        assert_eq!(-1, INVALID_NETWORK_HANDLE);
    }

    // One test, because the emulation flag is process-wide.
    #[test]
    fn translation_only_when_emulating() {
        let address = localhost(80);
        set_emulate_network_binding_for_testing(false);
        assert_eq!(
            address,
            maybe_translate_emulated_network_address_for_testing(&address, 5)
        );

        set_emulate_network_binding_for_testing(true);
        let translated = maybe_translate_emulated_network_address_for_testing(&address, 5);
        assert_eq!(IPAddress::from_ipv4(127, 0, 0, 5), *translated.address());
        assert_eq!(80, translated.port());
        // An invalid target leaves the address alone.
        assert_eq!(
            address,
            maybe_translate_emulated_network_address_for_testing(&address, INVALID_NETWORK_HANDLE)
        );
        // Other addresses are not translated.
        let other = IPEndPoint::new(IPAddress::from_ipv4(10, 0, 0, 1), 80, None);
        assert_eq!(
            other,
            maybe_translate_emulated_network_address_for_testing(&other, 5)
        );
        set_emulate_network_binding_for_testing(false);
    }
}
