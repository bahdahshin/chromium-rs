// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/cert_verify_result_mojom_traits.{h,cc}`.
//!
//! The verified certificate, the OCSP result, the SCTs, the policy compliance
//! and the requirements status are read by their own traits, which are not in
//! this slice. The caller reads them, and `read` returns `None` where the C++
//! `Read` returns false for one of them.

use std::sync::Arc;

use chromium_mojom::services::network::public::mojom::ocsp_verify_result::OCSPVerifyResult;
use net_base_s2::hash_value::SHA256HashValue;
use net_cert_s2::cert_verify_result::CertVerifyResult;
use net_cert_s2::ct_policy_status::CtRequirementsStatus;
use net_ssl_s1::ct_policy_status::CtPolicyCompliance;
use net_ssl_s1::signed_certificate_timestamp_and_status::SignedCertificateTimestampAndStatusList;
use net_ssl_s1::x509_certificate::X509Certificate;

/// The parts of a `CertVerifyResult` as the message carries them.
pub struct CertVerifyResultParts {
    /// `verified_cert`, read by the X509 certificate traits.
    pub verified_cert: Option<Arc<dyn X509Certificate>>,
    /// `cert_status`.
    pub cert_status: u32,
    /// `public_key_hashes`.
    pub public_key_hashes: Vec<SHA256HashValue>,
    /// `is_issued_by_known_root`.
    pub is_issued_by_known_root: bool,
    /// `ocsp_result`.
    pub ocsp_result: OCSPVerifyResult,
    /// `scts`.
    pub scts: SignedCertificateTimestampAndStatusList,
    /// `policy_compliance`.
    pub policy_compliance: CtPolicyCompliance,
    /// `ct_requirement_status`.
    pub ct_requirement_status: CtRequirementsStatus,
    /// `crs_root_id`.
    pub crs_root_id: Option<i32>,
}

/// `verified_cert(result)`.
pub fn verified_cert(result: &CertVerifyResult) -> Option<&Arc<dyn X509Certificate>> {
    result.verified_cert.as_ref()
}

/// `cert_status(result)`.
pub fn cert_status(result: &CertVerifyResult) -> u32 {
    result.cert_status
}

/// `public_key_hashes(result)`.
pub fn public_key_hashes(result: &CertVerifyResult) -> &[SHA256HashValue] {
    &result.public_key_hashes
}

/// `is_issued_by_known_root(result)`.
pub fn is_issued_by_known_root(result: &CertVerifyResult) -> bool {
    result.is_issued_by_known_root
}

/// `ocsp_result(result)`.
pub fn ocsp_result(result: &CertVerifyResult) -> &OCSPVerifyResult {
    &result.ocsp_result
}

/// `scts(result)`.
pub fn scts(result: &CertVerifyResult) -> &SignedCertificateTimestampAndStatusList {
    &result.scts
}

/// `policy_compliance(result)`.
pub fn policy_compliance(result: &CertVerifyResult) -> CtPolicyCompliance {
    result.policy_compliance
}

/// `ct_requirement_status(result)`.
pub fn ct_requirement_status(result: &CertVerifyResult) -> CtRequirementsStatus {
    result.ct_requirement_status
}

/// `crs_root_id(result)`.
pub fn crs_root_id(result: &CertVerifyResult) -> Option<i32> {
    result.crs_root_id
}

/// `Read`: the result from its parts. The C++ resets `out` and fills it field
/// by field, so the fields that were read are the ones that are set.
pub fn read(parts: CertVerifyResultParts) -> CertVerifyResult {
    CertVerifyResult {
        verified_cert: parts.verified_cert,
        cert_status: parts.cert_status,
        public_key_hashes: parts.public_key_hashes,
        is_issued_by_known_root: parts.is_issued_by_known_root,
        ocsp_result: parts.ocsp_result,
        scts: parts.scts,
        policy_compliance: parts.policy_compliance,
        ct_requirement_status: parts.ct_requirement_status,
        crs_root_id: parts.crs_root_id,
    }
}
