// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/ssl/ssl_cert_request_info.{h,cc}`.
//!
//! The C++ class is reference counted. Here the caller shares it with `Arc`.

use net_base_s2::host_port_pair::HostPortPair;

/// The server criteria for a client certificate, from a TLS CertificateRequest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SSLCertRequestInfo {
    /// The host and port of the SSL server that requested client authentication.
    pub host_and_port: HostPortPair,
    /// True if the server that issued the request was the HTTPS proxy, and
    /// false if it was the origin server.
    pub is_proxy: bool,
    /// The DER-encoded X.509 DistinguishedName of each certificate authority
    /// that the server allows.
    pub cert_authorities: Vec<Vec<u8>>,
    /// The signature algorithms, as TLS 1.3 SignatureScheme values, that the
    /// server supports.
    pub signature_algorithms: Vec<u16>,
}

impl SSLCertRequestInfo {
    /// Makes an empty request info.
    pub fn new() -> Self {
        SSLCertRequestInfo {
            host_and_port: HostPortPair::new("", 0),
            is_proxy: false,
            cert_authorities: Vec::new(),
            signature_algorithms: Vec::new(),
        }
    }

    /// Clears all the fields.
    pub fn reset(&mut self) {
        self.host_and_port = HostPortPair::new("", 0);
        self.is_proxy = false;
        self.cert_authorities.clear();
        self.signature_algorithms.clear();
    }
}

impl Default for SSLCertRequestInfo {
    fn default() -> Self {
        Self::new()
    }
}
