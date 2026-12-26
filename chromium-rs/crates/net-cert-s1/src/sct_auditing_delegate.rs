// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/sct_auditing_delegate.h`, as an interface.

use net_base_s2::host_port_pair::HostPortPair;
use net_ssl_s1::signed_certificate_timestamp_and_status::SignedCertificateTimestampAndStatusList;
use net_ssl_s1::x509_certificate::X509Certificate;

/// `SCTAuditingDelegate`: queues reports of the Signed Certificate Timestamps
/// that a site presents, for auditing.
pub trait SCTAuditingDelegate {
    /// `SCTAuditingDelegate::MaybeEnqueueReport`. `validated_certificate_chain`
    /// is `None` when the C++ pointer is null.
    fn maybe_enqueue_report(
        &self,
        host_port_pair: &HostPortPair,
        validated_certificate_chain: Option<&dyn X509Certificate>,
        signed_certificate_timestamps: &SignedCertificateTimestampAndStatusList,
    );
}
