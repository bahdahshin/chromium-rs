// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/net/secure_dns_config.{h,cc}`.

use net_base_s2::ip_endpoint::IPEndPoint;
use net_cert_s2::secure_dns_mode::SecureDnsMode;
use net_dns_s2::dns_over_https_config::DnsOverHttpsConfig;

/// `SecureDnsConfig::ManagementMode`, the forced management description types.
/// The override cases are checked in the order they are listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ManagementMode {
    /// Chrome did not override the secure DNS settings.
    NoOverride,
    /// Secure DNS was disabled due to detection of a managed environment.
    DisabledManaged,
    /// Secure DNS was disabled due to detection of OS-level parental controls.
    DisabledParentalControls,
}

/// `SecureDnsConfig`: the secure DNS mode, the DoH servers, the management
/// mode and the fallback DoH nameservers. Move-only, as in C++: Rust moves by
/// default and the type does not implement `Clone`.
#[derive(Debug, PartialEq)]
pub struct SecureDnsConfig {
    mode: SecureDnsMode,
    doh_servers: DnsOverHttpsConfig,
    management_mode: ManagementMode,
    fallback_doh_nameservers: Vec<IPEndPoint>,
}

/// String representations for `SecureDnsMode`, used for both configuration
/// storage and UI state.
pub const MODE_OFF: &str = "off";
/// String representation of `SecureDnsMode::kAutomatic`.
pub const MODE_AUTOMATIC: &str = "automatic";
/// String representation of `SecureDnsMode::kSecure`.
pub const MODE_SECURE: &str = "secure";

impl SecureDnsConfig {
    /// Creates a config from its four parts.
    pub fn new(
        mode: SecureDnsMode,
        doh_servers: DnsOverHttpsConfig,
        management_mode: ManagementMode,
        fallback_doh_nameservers: Vec<IPEndPoint>,
    ) -> SecureDnsConfig {
        SecureDnsConfig {
            mode,
            doh_servers,
            management_mode,
            fallback_doh_nameservers,
        }
    }

    /// Identifies the `SecureDnsMode` for one of the names above, or returns
    /// `None` if the name is not recognized.
    pub fn parse_mode(name: &str) -> Option<SecureDnsMode> {
        if name == MODE_SECURE {
            Some(SecureDnsMode::Secure)
        } else if name == MODE_AUTOMATIC {
            Some(SecureDnsMode::Automatic)
        } else if name == MODE_OFF {
            Some(SecureDnsMode::Off)
        } else {
            None
        }
    }

    /// Converts a secure DNS mode to one of the names above.
    pub fn mode_to_string(mode: SecureDnsMode) -> &'static str {
        match mode {
            SecureDnsMode::Secure => MODE_SECURE,
            SecureDnsMode::Automatic => MODE_AUTOMATIC,
            SecureDnsMode::Off => MODE_OFF,
        }
    }

    /// `mode()`.
    pub fn mode(&self) -> SecureDnsMode {
        self.mode
    }

    /// `doh_servers()`.
    pub fn doh_servers(&self) -> &DnsOverHttpsConfig {
        &self.doh_servers
    }

    /// `management_mode()`.
    pub fn management_mode(&self) -> ManagementMode {
        self.management_mode
    }

    /// `fallback_doh_nameservers()`.
    pub fn fallback_doh_nameservers(&self) -> &[IPEndPoint] {
        &self.fallback_doh_nameservers
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use net_base_s1::ip_address::IPAddress;
    use net_cert_s2::dns_protocol::DEFAULT_PORT;
    use net_dns_s2::uri_template::UriTemplateExpander;

    use super::*;

    /// A stand-in for the URI template library, for these tests only. It
    /// accepts literal text and the form variable `{?dns}`, and nothing else.
    /// The tests check this crate's logic on these templates, not the library.
    struct DnsOnlyExpander;

    impl UriTemplateExpander for DnsOnlyExpander {
        fn expand(
            &self,
            template: &str,
            _params: &BTreeMap<String, String>,
        ) -> (bool, String, BTreeSet<String>) {
            let mut vars = BTreeSet::new();
            let mut rest = template;
            let mut out = String::new();
            while let Some(start) = rest.find('{') {
                let Some(end) = rest[start..].find('}') else {
                    return (false, String::new(), BTreeSet::new());
                };
                let expr = &rest[start + 1..start + end];
                if expr != "?dns" || rest[..start].contains('}') {
                    return (false, String::new(), BTreeSet::new());
                }
                vars.insert("dns".to_string());
                out.push_str(&rest[..start]);
                rest = &rest[start + end + 1..];
            }
            if rest.contains('}') || template.contains(' ') {
                return (false, String::new(), BTreeSet::new());
            }
            out.push_str(rest);
            (true, out, vars)
        }
    }

    #[test]
    fn parse_mode() {
        assert_eq!(SecureDnsConfig::parse_mode("off"), Some(SecureDnsMode::Off));
        assert_eq!(
            SecureDnsConfig::parse_mode("automatic"),
            Some(SecureDnsMode::Automatic)
        );
        assert_eq!(
            SecureDnsConfig::parse_mode("secure"),
            Some(SecureDnsMode::Secure)
        );

        assert_eq!(SecureDnsConfig::parse_mode("foo"), None);
        assert_eq!(SecureDnsConfig::parse_mode(""), None);
    }

    #[test]
    fn mode_to_string() {
        assert_eq!(SecureDnsConfig::mode_to_string(SecureDnsMode::Off), "off");
        assert_eq!(
            SecureDnsConfig::mode_to_string(SecureDnsMode::Automatic),
            "automatic"
        );
        assert_eq!(
            SecureDnsConfig::mode_to_string(SecureDnsMode::Secure),
            "secure"
        );
    }

    #[test]
    fn constructor() {
        let doh_config = DnsOverHttpsConfig::from_string(
            &DnsOnlyExpander,
            "https://template1 https://template2/{?dns}",
        )
        .expect("the two templates are valid");
        let fallback_doh_nameservers = vec![IPEndPoint::new(
            IPAddress::from_ipv4(1, 2, 3, 4),
            DEFAULT_PORT,
            None,
        )];
        let config = SecureDnsConfig::new(
            SecureDnsMode::Secure,
            doh_config.clone(),
            ManagementMode::DisabledParentalControls,
            fallback_doh_nameservers.clone(),
        );
        assert_eq!(config.mode(), SecureDnsMode::Secure);
        assert_eq!(*config.doh_servers(), doh_config);
        assert_eq!(
            config.management_mode(),
            ManagementMode::DisabledParentalControls
        );
        assert_eq!(
            config.fallback_doh_nameservers(),
            &fallback_doh_nameservers[..]
        );
    }
}
