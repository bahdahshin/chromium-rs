// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/ssl/ssl_config.{h,cc}`.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::cert_status_flags::CertStatus;
use crate::next_proto::{NextProto, NextProtoVector};
use crate::x509_certificate::X509Certificate;
use net_base_s2::proxy_chain::ProxyChain;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_base_s5::privacy_mode::PrivacyMode;
use net_base_s5::session_usage::SessionUsage;

/// TLS 1.2, as the ProtocolVersion value encoded as a `uint16_t`.
pub const SSL_PROTOCOL_VERSION_TLS1_2: u16 = 0x0303;
/// TLS 1.3, as the ProtocolVersion value encoded as a `uint16_t`.
pub const SSL_PROTOCOL_VERSION_TLS1_3: u16 = 0x0304;

/// The default minimum protocol version.
pub const DEFAULT_SSL_VERSION_MIN: u16 = SSL_PROTOCOL_VERSION_TLS1_2;
/// The default maximum protocol version.
pub const DEFAULT_SSL_VERSION_MAX: u16 = SSL_PROTOCOL_VERSION_TLS1_3;

/// `CertVerifier::VERIFY_DISABLE_NETWORK_FETCHES` from `net/cert/cert_verifier.h`,
/// which has no crate yet. Its value is `1 << 0`.
const VERIFY_DISABLE_NETWORK_FETCHES: i32 = 1 << 0;

/// The ALPS data of each protocol, as `base::flat_map` in C++. The keys are
/// sorted, as in a flat map.
pub type ApplicationSettings = BTreeMap<NextProto, Vec<u8>>;

/// A certificate with its status, as allowed to be bad.
#[derive(Clone, Debug, Default)]
pub struct CertAndStatus {
    /// The certificate. `None` is the null pointer of the C++ class.
    pub cert: Option<Arc<dyn X509Certificate>>,
    pub cert_status: CertStatus,
}

impl CertAndStatus {
    /// Makes an entry from a certificate and its status.
    pub fn new(cert: Option<Arc<dyn X509Certificate>>, status: CertStatus) -> Self {
        CertAndStatus {
            cert,
            cert_status: status,
        }
    }
}

/// A collection of SSL-related configuration settings.
#[derive(Clone, Debug)]
pub struct SSLConfig {
    /// The minimum and maximum protocol versions. If `None`, the values from
    /// the SSLConfigService are used.
    pub version_min_override: Option<u16>,
    pub version_max_override: Option<u16>,
    /// Whether early data is enabled on this connection. Early data has
    /// weaker security properties than normal data. See
    /// `StreamSocket::ConfirmHandshake`. If unsure, leave it off.
    pub early_data_enabled: bool,
    /// If true, only ECDHE cipher suites are enabled.
    pub require_ecdhe: bool,
    /// Known-bad certificates, with their statuses, that should not trigger a
    /// certificate error.
    pub allowed_bad_certs: Vec<CertAndStatus>,
    /// True if all certificate errors should be ignored.
    pub ignore_certificate_errors: bool,
    /// True if, for a single connection, dependent network fetches should be
    /// disabled, to avoid re-entrancy.
    pub disable_cert_verification_network_fetches: bool,
    /// The application level protocols for ALPN, in decreasing order of
    /// preference.
    pub alpn_protos: NextProtoVector,
    /// True if renegotiation is allowed for the default application-level
    /// protocol when the peer does not negotiate ALPN.
    pub renego_allowed_default: bool,
    /// The application-level protocols for which renegotiation is enabled.
    pub renego_allowed_for_protos: NextProtoVector,
    /// The ALPS data for each supported protocol in `alpn_protos`.
    pub application_settings: ApplicationSettings,
    /// If the session cache is partitioned by the network isolation key, this
    /// is the key.
    pub network_anonymization_key: NetworkAnonymizationKey,
    /// If not empty, a serialized ECHConfigList to encrypt the ClientHello.
    pub ech_config_list: Vec<u8>,
    /// An extra boolean to partition the session cache by.
    pub privacy_mode: PrivacyMode,
    /// True if the post-handshake peeking of the transport is skipped. For
    /// tests only.
    pub disable_post_handshake_peek_for_testing: bool,
    /// The proxy chain of this SSL session, and the index of the session
    /// within it.
    pub proxy_chain: ProxyChain,
    pub proxy_chain_index: usize,
    /// The usage of this session, as an endpoint or as a proxy.
    pub session_usage: SessionUsage,
    /// The TLS Trust Anchor IDs in wire format, if the extension is sent. An
    /// empty vector sends the extension with no trust anchors.
    pub trust_anchor_ids: Option<Vec<u8>>,
    /// The amount of server padding to request, if any. Experimental.
    pub server_padding_to_request: Option<u16>,
}

impl Default for SSLConfig {
    fn default() -> Self {
        SSLConfig {
            version_min_override: None,
            version_max_override: None,
            early_data_enabled: false,
            require_ecdhe: false,
            allowed_bad_certs: Vec::new(),
            ignore_certificate_errors: false,
            disable_cert_verification_network_fetches: false,
            alpn_protos: Vec::new(),
            renego_allowed_default: false,
            renego_allowed_for_protos: Vec::new(),
            application_settings: BTreeMap::new(),
            network_anonymization_key: NetworkAnonymizationKey::new(),
            ech_config_list: Vec::new(),
            privacy_mode: PrivacyMode::Disabled,
            disable_post_handshake_peek_for_testing: false,
            proxy_chain: ProxyChain::direct(),
            proxy_chain_index: 0,
            session_usage: SessionUsage::Destination,
            trust_anchor_ids: None,
            server_padding_to_request: None,
        }
    }
}

impl SSLConfig {
    /// Makes a config with the default values.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns true if `cert` is one of the certificates in `allowed_bad_certs`.
    /// The expected status is written to `cert_status`, if it is given.
    ///
    /// An entry with no certificate never matches.
    pub fn is_allowed_bad_cert(
        &self,
        cert: &dyn X509Certificate,
        cert_status: Option<&mut CertStatus>,
    ) -> bool {
        for allowed_bad_cert in &self.allowed_bad_certs {
            let Some(allowed_cert) = &allowed_bad_cert.cert else {
                continue;
            };
            if cert.equals_excluding_chain(allowed_cert.as_ref()) {
                if let Some(status) = cert_status {
                    *status = allowed_bad_cert.cert_status;
                }
                return true;
            }
        }
        false
    }

    /// Returns the certificate verification flags for this config, as a bitwise
    /// OR of the `CertVerifier::VerifyFlags` values.
    pub fn get_cert_verify_flags(&self) -> i32 {
        let mut flags = 0;
        if self.disable_cert_verification_network_fetches {
            flags |= VERIFY_DISABLE_NETWORK_FETCHES;
        }
        flags
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_versions() {
        assert_eq!(DEFAULT_SSL_VERSION_MIN, 0x0303);
        assert_eq!(DEFAULT_SSL_VERSION_MAX, 0x0304);
    }

    #[test]
    fn default_config_has_no_flags() {
        let config = SSLConfig::new();
        assert_eq!(config.get_cert_verify_flags(), 0);
        assert_eq!(config.proxy_chain_index, 0);
        assert_eq!(config.session_usage, SessionUsage::Destination);
        assert_eq!(config.privacy_mode, PrivacyMode::Disabled);
        assert!(config.allowed_bad_certs.is_empty());
    }

    #[test]
    fn disabled_network_fetches_set_the_flag() {
        let config = SSLConfig {
            disable_cert_verification_network_fetches: true,
            ..SSLConfig::new()
        };
        assert_eq!(
            config.get_cert_verify_flags(),
            VERIFY_DISABLE_NETWORK_FETCHES
        );
    }

    #[test]
    fn cert_and_status_default_is_empty() {
        let entry = CertAndStatus::default();
        assert!(entry.cert.is_none());
        assert_eq!(entry.cert_status, 0);
    }
}
