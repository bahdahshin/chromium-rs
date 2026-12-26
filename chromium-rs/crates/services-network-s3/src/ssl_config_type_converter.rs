// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/network/ssl_config_type_converter.h` and `.cc`.
//!
//! The C++ functions are in `namespace mojo`, as the typemap traits of the
//! converted types. They convert the `network::mojom::SSLConfig` to the `net`
//! types. They are tested with the unit tests of `SSLConfigServiceMojo`.

use chromium_mojom::services::network::public::mojom::ssl_config::{
    SSLConfig, SSLNamedGroupsPreset, SSLVersion,
};
use net_cert_s1::cert_verifier::Config as CertVerifierConfig;
use net_cert_s1::ssl_config_service::{
    SSLContextConfig, SSLNamedGroupInfo, TimeBoundTrustAnchorIDs, SSL_GROUP_SECP256R1,
    SSL_GROUP_SECP384R1, SSL_GROUP_X25519, SSL_GROUP_X25519_MLKEM768,
};
use net_ssl_s1::ssl_config::{SSL_PROTOCOL_VERSION_TLS1_2, SSL_PROTOCOL_VERSION_TLS1_3};

/// `SSL_GROUP_MLKEM1024`. It is not in the crates of this port, so it is the
/// IANA codepoint of ML-KEM-1024, taken from memory as 0x0202. The value is not
/// checked against BoringSSL, whose headers are not in the source tree, nor
/// against the IANA registry.
pub const SSL_GROUP_MLKEM1024: u16 = 0x0202;

/// `mojo::MojoSSLVersionToNetSSLVersion(network::mojom::SSLVersion)`.
pub fn mojo_ssl_version_to_net_ssl_version(mojo_version: SSLVersion) -> u16 {
    match mojo_version {
        SSLVersion::kTLS12 => SSL_PROTOCOL_VERSION_TLS1_2,
        SSLVersion::kTLS13 => SSL_PROTOCOL_VERSION_TLS1_3,
    }
}

/// `mojo::MojoSSLConfigToSSLContextConfig(const SSLConfigPtr&)`.
///
/// The named groups are translated from the simplified preset of the mojom
/// type, which is the difference from a plain type conversion.
pub fn mojo_ssl_config_to_ssl_context_config(mojo_config: &SSLConfig) -> SSLContextConfig {
    let mut net_config = SSLContextConfig {
        version_min: mojo_ssl_version_to_net_ssl_version(mojo_config.version_min),
        version_max: mojo_ssl_version_to_net_ssl_version(mojo_config.version_max),
        ..SSLContextConfig::default()
    };
    debug_assert!(net_config.version_min <= net_config.version_max);
    net_config.disabled_cipher_suites = mojo_config.disabled_cipher_suites.clone();
    net_config.tls13_cipher_prefer_aes_256 = mojo_config.tls13_cipher_prefer_aes_256;

    // Translate the configuration options related to named groups.
    match mojo_config.named_groups_preset {
        // The default list is read by `net::SSLContextConfig`.
        SSLNamedGroupsPreset::kDefault => {}
        SSLNamedGroupsPreset::kCnsa2 => {
            net_config.supported_named_groups = Some(vec![
                SSLNamedGroupInfo {
                    group_id: SSL_GROUP_MLKEM1024,
                    send_key_share: false,
                },
                SSLNamedGroupInfo {
                    group_id: SSL_GROUP_X25519_MLKEM768,
                    send_key_share: true,
                },
                SSLNamedGroupInfo {
                    group_id: SSL_GROUP_SECP384R1,
                    send_key_share: false,
                },
                SSLNamedGroupInfo {
                    group_id: SSL_GROUP_SECP256R1,
                    send_key_share: false,
                },
                SSLNamedGroupInfo {
                    group_id: SSL_GROUP_X25519,
                    send_key_share: true,
                },
            ]);
        }
    }

    if let Some(ids) = &mojo_config.time_bound_trust_anchor_ids {
        net_config.time_bound_trust_anchor_ids = Some(TimeBoundTrustAnchorIDs {
            max_usable_time: ids.max_usable_time,
            trust_anchor_ids: ids.trust_anchor_ids.clone(),
        });
    }
    net_config.trust_anchor_ids = mojo_config.trust_anchor_ids.clone();
    net_config
}

/// `mojo::MojoSSLConfigToCertVerifierConfig(const SSLConfigPtr&)`.
pub fn mojo_ssl_config_to_cert_verifier_config(mojo_config: &SSLConfig) -> CertVerifierConfig {
    CertVerifierConfig {
        enable_rev_checking: mojo_config.rev_checking_enabled,
        require_rev_checking_local_anchors: mojo_config.rev_checking_required_local_anchors,
    }
}
