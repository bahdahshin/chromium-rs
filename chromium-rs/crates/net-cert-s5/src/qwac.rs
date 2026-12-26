// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/qwac.h` and `net/cert/qwac.cc`.
//!
//! These functions recognise qualified website authentication certificates
//! (QWACs) from their QCStatements, certificate policies and extended key
//! usage, as ETSI TS 119 411-5 and ETSI EN 319 412-5 describe them.
//!
//! The C++ `bssl::der::Input` is `&[u8]` here, and the C++ `bssl::der::Parser`
//! is [`net_cert_s2::asn1_util::Der`]. The certificate is a trait, because
//! `bssl::ParsedCertificate` is not in this slice.

use std::collections::BTreeSet;

use net_cert_s2::asn1_util::Der;

/// `kCabfBrEvOid`: the CA/Browser Forum EV policy, 2.23.140.1.1.
pub const CABF_BR_EV_OID: [u8; 5] = [0x67, 0x81, 0x0c, 0x01, 0x01];
/// `kCabfBrOvOid`: 2.23.140.1.2.2.
pub const CABF_BR_OV_OID: [u8; 6] = [0x67, 0x81, 0x0c, 0x01, 0x02, 0x02];
/// `kCabfBrIvOid`: 2.23.140.1.2.3.
pub const CABF_BR_IV_OID: [u8; 6] = [0x67, 0x81, 0x0c, 0x01, 0x02, 0x03];
/// `kQevcpwOid`: 0.4.0.194112.1.4, QEVCP-w.
pub const QEVCPW_OID: [u8; 7] = [0x04, 0x00, 0x8b, 0xec, 0x40, 0x01, 0x04];
/// `kQncpwOid`: 0.4.0.194112.1.5, QNCP-w.
pub const QNCPW_OID: [u8; 7] = [0x04, 0x00, 0x8b, 0xec, 0x40, 0x01, 0x05];
/// `kQncpwgenOid`: 0.4.0.194112.1.6, QNCP-w-gen.
pub const QNCPWGEN_OID: [u8; 7] = [0x04, 0x00, 0x8b, 0xec, 0x40, 0x01, 0x06];
/// `kIdKpTlsBinding`: 0.4.0.194115.1.0, id-kp-tls-binding.
pub const ID_KP_TLS_BINDING: [u8; 7] = [0x04, 0x00, 0x8b, 0xec, 0x43, 0x01, 0x00];
/// `kQcStatementsOid`: 1.3.6.1.5.5.7.1.3, id-pe-qcStatements.
pub const QC_STATEMENTS_OID: [u8; 8] = [0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x01, 0x03];
/// `kEtsiQcsQcComplianceOid`: 0.4.0.1862.1.1, id-etsi-qcs-QcCompliance.
pub const ETSI_QCS_QC_COMPLIANCE_OID: [u8; 6] = [0x04, 0x00, 0x8e, 0x46, 0x01, 0x01];
/// `kEtsiQcsQcTypeOid`: 0.4.0.1862.1.6, id-etsi-qcs-QcType.
pub const ETSI_QCS_QC_TYPE_OID: [u8; 6] = [0x04, 0x00, 0x8e, 0x46, 0x01, 0x06];
/// `kEtsiQctWebOid`: 0.4.0.1862.1.6.3, id-etsi-qct-web.
pub const ETSI_QCT_WEB_OID: [u8; 7] = [0x04, 0x00, 0x8e, 0x46, 0x01, 0x06, 0x03];

/// The ASN.1 tag of an OBJECT IDENTIFIER, `CBS_ASN1_OBJECT`.
const TAG_OBJECT: u8 = 0x06;

/// `net::QcStatement`. The fields are DER bytes, without the tag and length of
/// the field itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QcStatement<'a> {
    /// The statementId OID value as DER bytes. Does not include tag&length.
    pub id: &'a [u8],
    /// The raw bytes of statementInfo. Empty if the statement has no info.
    pub info: &'a [u8],
}

/// `ParseQcStatements`. It returns `None` if the extension does not parse.
pub fn parse_qc_statements(extension_value: &[u8]) -> Option<Vec<QcStatement<'_>>> {
    let mut results = Vec::new();
    let mut parser = Der::new(extension_value);
    let mut statements_parser = parser.read_sequence()?;
    while statements_parser.has_more() {
        let mut statement_parser = statements_parser.read_sequence()?;
        let statement_id = statement_parser.read_tag(TAG_OBJECT)?;
        let mut statement_info: &[u8] = &[];
        if statement_parser.has_more() {
            statement_info = statement_parser.read_raw_tlv()?;
        }
        if statement_parser.has_more() {
            return None;
        }
        results.push(QcStatement {
            id: statement_id,
            info: statement_info,
        });
    }
    Some(results)
}

/// `ParseQcTypeInfo`. It returns the OIDs of a `QcType` sequence, or `None` if
/// it does not parse.
pub fn parse_qc_type_info(statement_info: &[u8]) -> Option<Vec<&[u8]>> {
    // QcType::= SEQUENCE OF OBJECT IDENTIFIER (id-etsi-qct-esign |
    //     id-etsi-qct-eseal | id-etsi-qct-web, ...)
    let mut info_parser = Der::new(statement_info);
    let mut qctype_parser = info_parser.read_sequence()?;
    let mut results = Vec::new();
    while qctype_parser.has_more() {
        let qctype_id = qctype_parser.read_tag(TAG_OBJECT)?;
        results.push(qctype_id);
    }
    if info_parser.has_more() {
        return None;
    }
    Some(results)
}

/// The result of `HasQwacQcStatements`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QwacQcStatementsStatus {
    NotQwac,
    Inconsistent,
    HasQwacStatements,
}

/// `HasQwacQcStatements`.
pub fn has_qwac_qc_statements(qc_statements: &[QcStatement<'_>]) -> QwacQcStatementsStatus {
    // ETSI TS 119 411-5 - V2.1.1 - section 6.1.2 requires QCStatements as in
    // clause 4.2 of ETSI EN 319 412-4. ETSI EN 319 412-5 - V2.4.1 - section
    // 4.2.1 requires the id-etsi-qcs-QcCompliance statement, and section 4.2.3
    // requires the QC type statement, which for a website certificate is
    // id-etsi-qct-web.
    let mut has_qc_compliance = false;
    let mut has_qctype_web = false;
    for statement in qc_statements {
        if statement.id == ETSI_QCS_QC_COMPLIANCE_OID.as_slice() {
            has_qc_compliance = true;
        } else if statement.id == ETSI_QCS_QC_TYPE_OID.as_slice() {
            let Some(qc_types) = parse_qc_type_info(statement.info) else {
                return QwacQcStatementsStatus::NotQwac;
            };
            for qc_type_id in qc_types {
                if qc_type_id == ETSI_QCT_WEB_OID.as_slice() {
                    has_qctype_web = true;
                }
            }
        }
    }

    if has_qc_compliance && has_qctype_web {
        QwacQcStatementsStatus::HasQwacStatements
    } else if has_qc_compliance || has_qctype_web {
        QwacQcStatementsStatus::Inconsistent
    } else {
        QwacQcStatementsStatus::NotQwac
    }
}

/// The result of the policy checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QwacPoliciesStatus {
    NotQwac,
    Inconsistent,
    HasQwacPolicies,
}

/// `Has1QwacPolicies`. The certificate policy OIDs are DER contents.
pub fn has_1_qwac_policies(policy_set: &BTreeSet<Vec<u8>>) -> QwacPoliciesStatus {
    // ETSI TS 119 411-5 - V2.1.1 - section 4.1.1: a 1-QWAC is issued under
    // QEVCP-w or QNCP-w. ETSI EN 319 411-2 - V2.6.0 - section 4.2.2 defines
    // those with the EV, OV and IV levels of assurance.
    let has = |oid: &[u8]| policy_set.contains(oid);
    let has_ev = has(&CABF_BR_EV_OID);
    let has_iv = has(&CABF_BR_IV_OID);
    let has_ov = has(&CABF_BR_OV_OID);
    let has_qevcpw = has(&QEVCPW_OID);
    let has_qncpw = has(&QNCPW_OID);

    if (has_ev && has_qevcpw) || ((has_ov || has_iv) && has_qncpw) {
        QwacPoliciesStatus::HasQwacPolicies
    } else if has_qevcpw || has_qncpw {
        QwacPoliciesStatus::Inconsistent
    } else {
        QwacPoliciesStatus::NotQwac
    }
}

/// `Has2QwacPolicies`. The 2-QWAC is issued under QNCP-w-gen.
pub fn has_2_qwac_policies(policy_set: &BTreeSet<Vec<u8>>) -> QwacPoliciesStatus {
    if policy_set.contains(QNCPWGEN_OID.as_slice()) {
        QwacPoliciesStatus::HasQwacPolicies
    } else {
        QwacPoliciesStatus::NotQwac
    }
}

/// The certificate fields that [`has_2_qwac_eku`] reads.
pub trait ExtendedKeyUsage {
    /// The extendedKeyUsage OIDs as DER contents, or `None` if the certificate
    /// has no extendedKeyUsage extension.
    fn extended_key_usage(&self) -> Option<&[Vec<u8>]>;
}

/// The result of `Has2QwacEku`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QwacEkuStatus {
    NotQwac,
    Inconsistent,
    HasQwacEku,
}

/// `Has2QwacEku`.
pub fn has_2_qwac_eku(cert: &dyn ExtendedKeyUsage) -> QwacEkuStatus {
    // ETSI TS 119 411-5 V2.1.1 - 4.2.2: the extKeyUsage value shall only assert
    // the id-kp-tls-binding purpose.
    let Some(usages) = cert.extended_key_usage() else {
        return QwacEkuStatus::NotQwac;
    };
    if !usages
        .iter()
        .any(|oid| oid.as_slice() == ID_KP_TLS_BINDING.as_slice())
    {
        return QwacEkuStatus::NotQwac;
    }
    if usages.len() != 1 {
        return QwacEkuStatus::Inconsistent;
    }
    QwacEkuStatus::HasQwacEku
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The extendedKeyUsage OIDs of a certificate, for [`has_2_qwac_eku`].
    struct FakeEku(Option<Vec<Vec<u8>>>);

    impl ExtendedKeyUsage for FakeEku {
        fn extended_key_usage(&self) -> Option<&[Vec<u8>]> {
            self.0.as_deref()
        }
    }

    /// `id-kp-serverAuth` and `id-kp-clientAuth`, as DER contents.
    const SERVER_AUTH: [u8; 8] = [0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x03, 0x01];
    const CLIENT_AUTH: [u8; 8] = [0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x03, 0x02];

    fn policy_set(policies: &[&[u8]]) -> BTreeSet<Vec<u8>> {
        policies.iter().map(|p| p.to_vec()).collect()
    }

    #[test]
    fn parse_qc_statements_invalid_sequence() {
        assert!(parse_qc_statements(b"invalid").is_none());
    }

    #[test]
    fn parse_qc_statements_empty_sequence() {
        // An empty QCStatements sequence doesn't really make sense, but RFC
        // 3739 does not specify that the sequence must be non-empty, so the
        // port allows it.
        let r = parse_qc_statements(&[0x30, 0x0]);
        assert_eq!(r, Some(Vec::new()));
    }

    #[test]
    fn parse_qc_statements_invalid_statement_sequence() {
        // SEQUENCE { OBJECT_IDENTIFIER { 1.2.3 } }
        let invalid = [0x30, 0x04, 0x06, 0x02, 0x2a, 0x03];
        assert!(parse_qc_statements(&invalid).is_none());
    }

    #[test]
    fn parse_qc_statements_invalid_statement_oid() {
        // SEQUENCE { SEQUENCE { SEQUENCE { OBJECT_IDENTIFIER { 1.2.4 } } } }
        let invalid = [0x30, 0x08, 0x30, 0x06, 0x30, 0x04, 0x06, 0x02, 0x2a, 0x04];
        assert!(parse_qc_statements(&invalid).is_none());
    }

    #[test]
    fn parse_qc_statements_multiple_statements_some_with_info() {
        let value = [
            0x30, 0x36, 0x30, 0x15, 0x06, 0x08, 0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x0b, 0x02,
            0x30, 0x09, 0x06, 0x07, 0x04, 0x00, 0x8b, 0xec, 0x49, 0x01, 0x02, 0x30, 0x08, 0x06,
            0x06, 0x04, 0x00, 0x8e, 0x46, 0x01, 0x01, 0x30, 0x13, 0x06, 0x06, 0x04, 0x00, 0x8e,
            0x46, 0x01, 0x06, 0x30, 0x09, 0x06, 0x07, 0x04, 0x00, 0x8e, 0x46, 0x01, 0x06, 0x03,
        ];
        let r = parse_qc_statements(&value).expect("parses");
        assert_eq!(3, r.len());
        let id_0 = [0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x0b, 0x02];
        assert_eq!(id_0.as_slice(), r[0].id);
        let info_0 = [
            0x30, 0x09, 0x06, 0x07, 0x04, 0x00, 0x8b, 0xec, 0x49, 0x01, 0x02,
        ];
        assert_eq!(info_0.as_slice(), r[0].info);
        assert_eq!(ETSI_QCS_QC_COMPLIANCE_OID.as_slice(), r[1].id);
        assert!(r[1].info.is_empty());
        assert_eq!(ETSI_QCS_QC_TYPE_OID.as_slice(), r[2].id);
        let info_2 = [
            0x30, 0x09, 0x06, 0x07, 0x04, 0x00, 0x8e, 0x46, 0x01, 0x06, 0x03,
        ];
        assert_eq!(info_2.as_slice(), r[2].info);
    }

    #[test]
    fn has_qwac_qc_statements_empty() {
        assert_eq!(QwacQcStatementsStatus::NotQwac, has_qwac_qc_statements(&[]));
    }

    #[test]
    fn parse_qc_type_info_invalid_sequence() {
        assert!(parse_qc_type_info(b"invalid").is_none());
    }

    #[test]
    fn parse_qc_type_info_empty_sequence() {
        let r = parse_qc_type_info(&[0x30, 0x0]);
        assert_eq!(r, Some(Vec::new()));
    }

    #[test]
    fn parse_qc_type_info_single_value() {
        // SEQUENCE { OBJECT_IDENTIFIER { 1.2.3 } }
        let qc_type_info = [0x30, 0x04, 0x06, 0x02, 0x2a, 0x03];
        let r = parse_qc_type_info(&qc_type_info).expect("parses");
        assert_eq!(vec![[0x2a, 0x03].as_slice()], r);
    }

    #[test]
    fn parse_qc_type_info_multiple_values() {
        let qc_type_info = [
            0x30, 0x0c, 0x06, 0x02, 0x2a, 0x03, 0x06, 0x02, 0x51, 0x06, 0x06, 0x02, 0x2a, 0x04,
        ];
        let r = parse_qc_type_info(&qc_type_info).expect("parses");
        assert_eq!(
            vec![
                [0x2a, 0x03].as_slice(),
                [0x51, 0x06].as_slice(),
                [0x2a, 0x04].as_slice()
            ],
            r
        );
    }

    #[test]
    fn parse_qc_type_info_invalid_trailing_data() {
        // SEQUENCE { OBJECT_IDENTIFIER { 1.2.3 } } SEQUENCE { }
        let invalid = [0x30, 0x04, 0x06, 0x02, 0x2a, 0x03, 0x30, 0x0];
        assert!(parse_qc_type_info(&invalid).is_none());
    }

    #[test]
    fn parse_qc_type_info_invalid_statement_oid() {
        // SEQUENCE { SEQUENCE { SEQUENCE { OBJECT_IDENTIFIER { 1.2.4 } } } }
        let invalid = [0x30, 0x08, 0x30, 0x06, 0x30, 0x04, 0x06, 0x02, 0x2a, 0x04];
        assert!(parse_qc_type_info(&invalid).is_none());
    }

    #[test]
    fn has_qwac_qc_statements_valid() {
        // SEQUENCE { OBJECT_IDENTIFIER { 0.4.0.1862.1.6.3 } }
        let qct_web_oid_sequence = [
            0x30, 0x09, 0x06, 0x07, 0x04, 0x00, 0x8e, 0x46, 0x01, 0x06, 0x03,
        ];
        let statements = [
            QcStatement {
                id: &ETSI_QCS_QC_COMPLIANCE_OID,
                info: &[],
            },
            QcStatement {
                id: &ETSI_QCS_QC_TYPE_OID,
                info: &qct_web_oid_sequence,
            },
        ];
        assert_eq!(
            QwacQcStatementsStatus::HasQwacStatements,
            has_qwac_qc_statements(&statements)
        );
    }

    #[test]
    fn has_qwac_qc_statements_no_qc_type() {
        let statements = [QcStatement {
            id: &ETSI_QCS_QC_COMPLIANCE_OID,
            info: &[],
        }];
        assert_eq!(
            QwacQcStatementsStatus::Inconsistent,
            has_qwac_qc_statements(&statements)
        );
    }

    #[test]
    fn has_qwac_qc_statements_wrong_qc_type() {
        // SEQUENCE { OBJECT_IDENTIFIER { 0.4.0.1862.1.6.2 } }
        let qct_eseal_oid_sequence = [
            0x30, 0x09, 0x06, 0x07, 0x04, 0x00, 0x8e, 0x46, 0x01, 0x06, 0x02,
        ];
        let statements = [
            QcStatement {
                id: &ETSI_QCS_QC_COMPLIANCE_OID,
                info: &[],
            },
            QcStatement {
                id: &ETSI_QCS_QC_TYPE_OID,
                info: &qct_eseal_oid_sequence,
            },
        ];
        assert_eq!(
            QwacQcStatementsStatus::Inconsistent,
            has_qwac_qc_statements(&statements)
        );
    }

    #[test]
    fn has_qwac_qc_statements_no_qc_compliance() {
        let qct_web_oid_sequence = [
            0x30, 0x09, 0x06, 0x07, 0x04, 0x00, 0x8e, 0x46, 0x01, 0x06, 0x03,
        ];
        let statements = [QcStatement {
            id: &ETSI_QCS_QC_TYPE_OID,
            info: &qct_web_oid_sequence,
        }];
        assert_eq!(
            QwacQcStatementsStatus::Inconsistent,
            has_qwac_qc_statements(&statements)
        );
    }

    #[test]
    fn has_1_qwac_policies_test_policy_cases() {
        use QwacPoliciesStatus::{HasQwacPolicies, Inconsistent, NotQwac};
        let cases: Vec<(QwacPoliciesStatus, Vec<&[u8]>)> = vec![
            // Expected QWAC cases:
            (HasQwacPolicies, vec![&CABF_BR_EV_OID, &QEVCPW_OID]),
            (HasQwacPolicies, vec![&CABF_BR_IV_OID, &QNCPW_OID]),
            (HasQwacPolicies, vec![&CABF_BR_OV_OID, &QNCPW_OID]),
            // Mismatch between EV/non-EV policies:
            (Inconsistent, vec![&CABF_BR_EV_OID, &QNCPW_OID]),
            (Inconsistent, vec![&CABF_BR_IV_OID, &QEVCPW_OID]),
            (Inconsistent, vec![&CABF_BR_OV_OID, &QEVCPW_OID]),
            // Trying to use 2-QWAC policy on a 1-QWAC:
            (NotQwac, vec![&CABF_BR_EV_OID, &QNCPWGEN_OID]),
            (NotQwac, vec![&CABF_BR_IV_OID, &QNCPWGEN_OID]),
            (NotQwac, vec![&CABF_BR_OV_OID, &QNCPWGEN_OID]),
            // Only has EU policies but doesn't have any CABF policy:
            (Inconsistent, vec![&QEVCPW_OID]),
            (Inconsistent, vec![&QNCPW_OID]),
            // Only has CABF policies:
            (NotQwac, vec![&CABF_BR_EV_OID]),
            (NotQwac, vec![&CABF_BR_IV_OID]),
            (NotQwac, vec![&CABF_BR_OV_OID]),
            // No policies:
            (NotQwac, vec![]),
        ];
        let unrelated = [0x01, 0x02, 0x03];
        for (expected, policies) in cases {
            let mut set = policy_set(&policies);
            assert_eq!(expected, has_1_qwac_policies(&set));
            // Adding additional unrelated policies does not change the result.
            set.insert(unrelated.to_vec());
            assert_eq!(expected, has_1_qwac_policies(&set));
        }
    }

    #[test]
    fn has_2_qwac_policies_test_policy_cases() {
        use QwacPoliciesStatus::{HasQwacPolicies, NotQwac};
        let cases: Vec<(QwacPoliciesStatus, Vec<&[u8]>)> = vec![
            // Expected QWAC cases:
            (HasQwacPolicies, vec![&QNCPWGEN_OID]),
            // Trying to use 1-QWAC policies on a 2-QWAC:
            (NotQwac, vec![&CABF_BR_EV_OID, &QEVCPW_OID]),
            (NotQwac, vec![&CABF_BR_IV_OID, &QNCPW_OID]),
            (NotQwac, vec![&CABF_BR_OV_OID, &QNCPW_OID]),
            // No policies:
            (NotQwac, vec![]),
        ];
        let unrelated = [0x01, 0x02, 0x03];
        for (expected, policies) in cases {
            let mut set = policy_set(&policies);
            assert_eq!(expected, has_2_qwac_policies(&set));
            set.insert(unrelated.to_vec());
            assert_eq!(expected, has_2_qwac_policies(&set));
        }
    }

    #[test]
    fn has_2_qwac_eku_test_eku_cases() {
        use QwacEkuStatus::{HasQwacEku, Inconsistent, NotQwac};
        // The certificate builder of the C++ test is not in this crate, so the
        // extendedKeyUsage OIDs are given directly. `None` is a certificate
        // without the extension.
        let cases: Vec<(QwacEkuStatus, Option<Vec<&[u8]>>)> = vec![
            // Expected QWAC case:
            (HasQwacEku, Some(vec![&ID_KP_TLS_BINDING])),
            // Contains additional EKUs:
            (Inconsistent, Some(vec![&ID_KP_TLS_BINDING, &SERVER_AUTH])),
            // Wrong eku:
            (NotQwac, Some(vec![&SERVER_AUTH])),
            (NotQwac, Some(vec![&SERVER_AUTH, &CLIENT_AUTH])),
            // No eku:
            (NotQwac, None),
            (NotQwac, Some(vec![])),
        ];
        for (expected, ekus) in cases {
            let fake = FakeEku(ekus.map(|list| list.into_iter().map(|oid| oid.to_vec()).collect()));
            assert_eq!(expected, has_2_qwac_eku(&fake));
        }
    }
}
