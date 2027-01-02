// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/ssl_status.h` and its `.cc`.

use std::sync::Arc;

use net_ssl_s1::cert_status_flags::CertStatus;
use net_ssl_s1::ssl_info::SSLInfo;
use net_ssl_s1::x509_certificate::X509Certificate;

/// `content::SSLStatus`: the SSL information of a navigation entry.
#[derive(Clone, Debug)]
pub struct SSLStatus {
    pub initialized: bool,
    /// `scoped_refptr<net::X509Certificate>`. `None` is the null pointer.
    pub certificate: Option<Arc<dyn X509Certificate>>,
    pub cert_status: CertStatus,
    pub key_exchange_group: u16,
    pub peer_signature_algorithm: u16,
    pub connection_status: i32,
    /// A combination of the `ContentStatusFlags` below. Flags are cleared
    /// when a navigation commits.
    pub content_status: i32,
    /// True if PKP was bypassed due to a local trust anchor.
    pub pkp_bypassed: bool,
}

impl SSLStatus {
    /// `ContentStatusFlags::NORMAL_CONTENT`: HTTP page, or HTTPS page with no
    /// insecure content.
    pub const NORMAL_CONTENT: i32 = 0;
    /// HTTPS page containing "displayed" HTTP resources (e.g. images, CSS).
    pub const DISPLAYED_INSECURE_CONTENT: i32 = 1 << 0;
    /// HTTPS page containing "executed" HTTP resources (i.e. script).
    pub const RAN_INSECURE_CONTENT: i32 = 1 << 1;
    /// HTTPS page containing "displayed" HTTPS resources loaded with
    /// certificate errors.
    pub const DISPLAYED_CONTENT_WITH_CERT_ERRORS: i32 = 1 << 2;
    /// HTTPS page containing "executed" HTTPS resources loaded with
    /// certificate errors.
    pub const RAN_CONTENT_WITH_CERT_ERRORS: i32 = 1 << 3;
    /// HTTPS page containing a form targeting an insecure action url.
    pub const DISPLAYED_FORM_WITH_INSECURE_ACTION: i32 = 1 << 6;

    /// `explicit SSLStatus(const net::SSLInfo& ssl_info)`: `initialized` is
    /// true, and `content_status` is `NORMAL_CONTENT`.
    pub fn from_ssl_info(ssl_info: &SSLInfo) -> Self {
        Self {
            initialized: true,
            certificate: ssl_info.cert.clone(),
            cert_status: ssl_info.cert_status,
            key_exchange_group: ssl_info.key_exchange_group,
            peer_signature_algorithm: ssl_info.peer_signature_algorithm,
            connection_status: ssl_info.connection_status,
            content_status: Self::NORMAL_CONTENT,
            pkp_bypassed: ssl_info.pkp_bypassed,
        }
    }
}

impl Default for SSLStatus {
    /// `SSLStatus()`: not initialized, with no certificate and zero flags.
    fn default() -> Self {
        Self {
            initialized: false,
            certificate: None,
            cert_status: 0,
            key_exchange_group: 0,
            peer_signature_algorithm: 0,
            connection_status: 0,
            content_status: Self::NORMAL_CONTENT,
            pkp_bypassed: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flag_values_match_cpp() {
        assert_eq!(SSLStatus::NORMAL_CONTENT, 0);
        assert_eq!(SSLStatus::DISPLAYED_INSECURE_CONTENT, 1);
        assert_eq!(SSLStatus::RAN_INSECURE_CONTENT, 2);
        assert_eq!(SSLStatus::DISPLAYED_CONTENT_WITH_CERT_ERRORS, 4);
        assert_eq!(SSLStatus::RAN_CONTENT_WITH_CERT_ERRORS, 8);
        assert_eq!(SSLStatus::DISPLAYED_FORM_WITH_INSECURE_ACTION, 64);
    }

    #[test]
    fn default_is_not_initialized() {
        let status = SSLStatus::default();
        assert!(!status.initialized);
        assert!(status.certificate.is_none());
        assert_eq!(status.cert_status, 0);
        assert_eq!(status.content_status, SSLStatus::NORMAL_CONTENT);
        assert!(!status.pkp_bypassed);
    }

    #[test]
    fn from_ssl_info_copies_the_fields() {
        let info = SSLInfo {
            cert_status: 0x20,
            key_exchange_group: 23,
            peer_signature_algorithm: 0x0804,
            connection_status: 0x0300_0000,
            pkp_bypassed: true,
            ..SSLInfo::default()
        };
        let status = SSLStatus::from_ssl_info(&info);
        assert!(status.initialized);
        assert!(status.certificate.is_none());
        assert_eq!(status.cert_status, 0x20);
        assert_eq!(status.key_exchange_group, 23);
        assert_eq!(status.peer_signature_algorithm, 0x0804);
        assert_eq!(status.connection_status, 0x0300_0000);
        assert_eq!(status.content_status, SSLStatus::NORMAL_CONTENT);
        assert!(status.pkp_bypassed);
    }
}
