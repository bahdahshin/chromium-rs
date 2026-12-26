// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/cert_verify_result.h` and `net/cert/cert_verify_result.cc`.
//!
//! `NetLogParams` is not ported. It needs the PEM chain of `verified_cert` and
//! the fields of each SCT. Both are methods of types that are not in this crate
//! (see `x509_certificate_net_log_param` and `ct_signed_certificate_timestamp_log_param`).

use std::sync::Arc;

use chromium_mojom::services::network::public::mojom::ocsp_verify_result::OCSPVerifyResult;
use net_base_s2::hash_value::SHA256HashValue;
use net_ssl_s1::ct_policy_status::CtPolicyCompliance;
use net_ssl_s1::signed_certificate_timestamp_and_status::SignedCertificateTimestampAndStatusList;
use net_ssl_s1::x509_certificate::X509Certificate;

use crate::cert_status_flags::CertStatus;
use crate::ct_policy_status::CtRequirementsStatus;

/// `CertVerifyResult::CrsRootIdSpecialValues::kReserved`.
pub const CRS_ROOT_ID_RESERVED: i32 = 0;
/// `CertVerifyResult::CrsRootIdSpecialValues::kCrsRootIdPrivatelyTrustedRoot`.
pub const CRS_ROOT_ID_PRIVATELY_TRUSTED_ROOT: i32 = 1;
/// `CertVerifyResult::CrsRootIdSpecialValues::kCrsRootIdUnknownId`.
pub const CRS_ROOT_ID_UNKNOWN_ID: i32 = 2;

/// The result of certificate verification, `CertVerifyResult`.
///
/// The C++ copy and move operations are the defaults of the Rust `Clone`.
/// The C++ `crs_root_id` is compiled only with `CHROME_ROOT_STORE_SUPPORTED`.
/// Here it is always present.
#[derive(Clone, Debug)]
pub struct CertVerifyResult {
    /// The verified certificate. `None` for the null `scoped_refptr`.
    pub verified_cert: Option<Arc<dyn X509Certificate>>,
    pub cert_status: CertStatus,
    pub public_key_hashes: Vec<SHA256HashValue>,
    pub is_issued_by_known_root: bool,
    pub ocsp_result: OCSPVerifyResult,
    pub scts: SignedCertificateTimestampAndStatusList,
    pub policy_compliance: CtPolicyCompliance,
    pub ct_requirement_status: CtRequirementsStatus,
    pub crs_root_id: Option<i32>,
}

impl Default for CertVerifyResult {
    /// The values of the C++ default constructor. The compliance default is
    /// `CT_POLICY_COMPLIANCE_DETAILS_NOT_AVAILABLE`.
    fn default() -> Self {
        CertVerifyResult {
            verified_cert: None,
            cert_status: 0,
            public_key_hashes: Vec::new(),
            is_issued_by_known_root: false,
            ocsp_result: OCSPVerifyResult::default(),
            scts: Vec::new(),
            policy_compliance: CtPolicyCompliance::default(),
            ct_requirement_status: CtRequirementsStatus::NotRequired,
            crs_root_id: None,
        }
    }
}

impl CertVerifyResult {
    /// Sets the result back to its default values, as `Reset`.
    pub fn reset(&mut self) {
        *self = CertVerifyResult::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cert_status_flags::CERT_STATUS_REVOKED;

    #[test]
    fn default_values() {
        let result = CertVerifyResult::default();
        assert!(result.verified_cert.is_none());
        assert_eq!(result.cert_status, 0);
        assert!(result.public_key_hashes.is_empty());
        assert!(!result.is_issued_by_known_root);
        assert!(result.scts.is_empty());
        assert_eq!(
            result.policy_compliance,
            CtPolicyCompliance::ComplianceDetailsNotAvailable
        );
        assert_eq!(
            result.ct_requirement_status,
            CtRequirementsStatus::NotRequired
        );
        assert_eq!(result.crs_root_id, None);
    }

    #[test]
    fn reset_restores_defaults() {
        let mut result = CertVerifyResult {
            cert_status: CERT_STATUS_REVOKED,
            is_issued_by_known_root: true,
            public_key_hashes: vec![[1; 32]],
            policy_compliance: CtPolicyCompliance::NotEnoughScts,
            ct_requirement_status: CtRequirementsStatus::RequirementsMet,
            crs_root_id: Some(5),
            ..CertVerifyResult::default()
        };
        result.reset();
        assert_eq!(result.cert_status, 0);
        assert!(!result.is_issued_by_known_root);
        assert!(result.public_key_hashes.is_empty());
        assert_eq!(
            result.policy_compliance,
            CtPolicyCompliance::ComplianceDetailsNotAvailable
        );
        assert_eq!(result.crs_root_id, None);
    }
}
