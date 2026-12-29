// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/public/secure_dns_policy.{h,cc}`, for Linux and ChromeOS.

/// Whether a request may use Secure DNS.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SecureDnsPolicy {
    /// Secure DNS is allowed for this request, if it is generally enabled.
    #[default]
    Allow,
    /// This request must not use Secure DNS, even when it is otherwise enabled.
    Disable,
    /// This request is part of the Secure DNS bootstrap process.
    Bootstrap,
}

/// Returns the name of `secure_dns_policy` for debug output.
pub fn secure_dns_policy_to_debug_string(secure_dns_policy: SecureDnsPolicy) -> &'static str {
    match secure_dns_policy {
        SecureDnsPolicy::Allow => "allow",
        SecureDnsPolicy::Disable => "disable",
        SecureDnsPolicy::Bootstrap => "bootstrap",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_strings() {
        assert_eq!(
            secure_dns_policy_to_debug_string(SecureDnsPolicy::Allow),
            "allow"
        );
        assert_eq!(
            secure_dns_policy_to_debug_string(SecureDnsPolicy::Disable),
            "disable"
        );
        assert_eq!(
            secure_dns_policy_to_debug_string(SecureDnsPolicy::Bootstrap),
            "bootstrap"
        );
    }
}
