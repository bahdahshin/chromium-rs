// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/ct_verifier.h`, the interface of Certificate Transparency
//! verification. The implementation is elsewhere, so only the trait is here.

use chromium_base::time::Time;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_ssl_s1::signed_certificate_timestamp_and_status::SignedCertificateTimestampAndStatusList;
use net_ssl_s1::x509_certificate::X509Certificate;

/// The Certificate Transparency verifier, `CTVerifier`.
pub trait CtVerifier {
    /// Verifies the SCTs of `cert` and appends one entry for each to
    /// `output_scts`. `sct_list_from_tls_extension` is the SCT list that the TLS
    /// extension sent.
    fn verify(
        &self,
        cert: &dyn X509Certificate,
        sct_list_from_tls_extension: &[u8],
        current_time: Time,
        output_scts: &mut SignedCertificateTimestampAndStatusList,
        net_log: &NetLogWithSource<'_>,
    );
}
