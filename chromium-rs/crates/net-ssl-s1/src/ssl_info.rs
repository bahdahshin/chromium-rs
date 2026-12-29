// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/ssl/ssl_info.{h,cc}`. The `.cc` file only has the copy and
//! move operations, which are derived.

use std::sync::Arc;

use crate::cert_status_flags::CertStatus;
use crate::ct_policy_status::CtPolicyCompliance;
use crate::signed_certificate_timestamp_and_status::SignedCertificateTimestampAndStatusList;
use crate::x509_certificate::X509Certificate;
use net_base_s2::hash_value::SHA256HashValue;

/// How the TLS session was resumed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum HandshakeType {
    #[default]
    /// Unknown. Also the value of cache entries that do not store it.
    Unknown = 0,
    /// A previous session was resumed.
    Resume = 1,
    /// A new session was negotiated.
    Full = 2,
}

/// SSL connection info. All the fields are public, since it is a struct.
#[derive(Clone, Debug)]
pub struct SSLInfo {
    /// The SSL certificate, as built by the client during validation. `None`
    /// means the info is not valid.
    pub cert: Option<Arc<dyn X509Certificate>>,
    /// The SSL certificate as received from the server.
    pub unverified_cert: Option<Arc<dyn X509Certificate>>,
    /// Bitmask of the status of `cert`, such as known errors.
    pub cert_status: CertStatus,
    /// The ID of the (EC)DH group used by the key exchange, or zero if unknown.
    pub key_exchange_group: u16,
    /// The signature algorithm of the peer, as a TLS SignatureScheme value, or
    /// zero if unknown.
    pub peer_signature_algorithm: u16,
    /// Information about the SSL connection. See `ssl_connection_status_flags.h`.
    pub connection_status: i32,
    /// True if the certificate chains to a standard CA root.
    pub is_issued_by_known_root: bool,
    /// True if pinning was bypassed on this connection.
    pub pkp_bypassed: bool,
    /// True if a client certificate was sent to the server.
    pub client_cert_sent: bool,
    /// True if early data was received, on the server.
    pub early_data_received: bool,
    /// True if early data was accepted.
    pub early_data_accepted: bool,
    /// True if the connection negotiated Encrypted ClientHello.
    pub encrypted_client_hello: bool,
    pub handshake_type: HandshakeType,
    /// The hashes of the SubjectPublicKeyInfo of each certificate in the
    /// verified chain, leaf first.
    pub public_key_hashes: Vec<SHA256HashValue>,
    /// The SCTs and their validation statuses.
    pub signed_certificate_timestamps: SignedCertificateTimestampAndStatusList,
    /// Whether the connection complied with the CT policy.
    pub ct_policy_compliance: CtPolicyCompliance,
    /// True if a certificate error should be treated as fatal.
    pub is_fatal_cert_error: bool,
    /// The stable identifier of the root of the chain. This field is present
    /// when `CHROME_ROOT_STORE_SUPPORTED` is set.
    pub crs_root_id: Option<i32>,
    /// True if the client requested padding through the server padding
    /// extension.
    pub server_padding_requested: bool,
    /// True if the server sent the requested padding.
    pub server_padding_received: bool,
}

impl SSLInfo {
    /// Returns true if the info has a certificate.
    pub fn is_valid(&self) -> bool {
        self.cert.is_some()
    }
}

impl Default for SSLInfo {
    fn default() -> Self {
        SSLInfo {
            cert: None,
            unverified_cert: None,
            cert_status: 0,
            key_exchange_group: 0,
            peer_signature_algorithm: 0,
            connection_status: 0,
            is_issued_by_known_root: false,
            pkp_bypassed: false,
            client_cert_sent: false,
            early_data_received: false,
            early_data_accepted: false,
            encrypted_client_hello: false,
            handshake_type: HandshakeType::Unknown,
            public_key_hashes: Vec::new(),
            signed_certificate_timestamps: Vec::new(),
            ct_policy_compliance: CtPolicyCompliance::default(),
            is_fatal_cert_error: false,
            crs_root_id: None,
            server_padding_requested: false,
            server_padding_received: false,
        }
    }
}
