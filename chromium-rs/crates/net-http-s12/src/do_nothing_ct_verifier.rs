// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/do_nothing_ct_verifier.h` and
//! `net/cert/do_nothing_ct_verifier.cc`.

use chromium_base::time::Time;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_ssl_s1::signed_certificate_timestamp_and_status::SignedCertificateTimestampAndStatusList;
use net_ssl_s1::x509_certificate::X509Certificate;

use net_cert_s2::ct_verifier::CtVerifier;

/// An implementation of `CTVerifier` that does not validate SCTs. Using it is
/// an explicit decision not to check Certificate Transparency.
#[derive(Clone, Copy, Debug, Default)]
pub struct DoNothingCtVerifier;

impl CtVerifier for DoNothingCtVerifier {
    fn verify(
        &self,
        _cert: &dyn X509Certificate,
        _sct_list_from_tls_extension: &[u8],
        _current_time: Time,
        output_scts: &mut SignedCertificateTimestampAndStatusList,
        _net_log: &NetLogWithSource<'_>,
    ) {
        output_scts.clear();
    }
}
