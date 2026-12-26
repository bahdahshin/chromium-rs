// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/public/secure_dns_mode.h`.

/// The Secure DNS mode, `SecureDnsMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum SecureDnsMode {
    Off = 0,
    Automatic = 1,
    Secure = 2,
}

/// The names of the modes, `kSecureDnsModes`, in the order of the C++ map.
pub const SECURE_DNS_MODES: [(SecureDnsMode, &str); 3] = [
    (SecureDnsMode::Off, "Off"),
    (SecureDnsMode::Automatic, "Automatic"),
    (SecureDnsMode::Secure, "Secure"),
];

/// The name of a mode, looked up in [`SECURE_DNS_MODES`].
pub fn secure_dns_mode_name(mode: SecureDnsMode) -> &'static str {
    SECURE_DNS_MODES
        .iter()
        .find(|(m, _)| *m == mode)
        .map(|(_, name)| *name)
        .unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(secure_dns_mode_name(SecureDnsMode::Off), "Off");
        assert_eq!(secure_dns_mode_name(SecureDnsMode::Automatic), "Automatic");
        assert_eq!(secure_dns_mode_name(SecureDnsMode::Secure), "Secure");
        assert_eq!(SecureDnsMode::Secure as i32, 2);
    }
}
