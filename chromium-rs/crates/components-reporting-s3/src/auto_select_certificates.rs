// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/certificate_matching/auto_select_certificates.{h,cc}`.

use chromium_base::value::{List, Value};
use components_speech_s1::certificate_principal_pattern::CertificatePrincipalPattern;
use net_cert_s3::client_cert_identity::{ClientCertIdentity, ClientCertIdentityList};

/// `certificate_matching::SelectCertificatesResult`: the client certificates
/// split by whether a filter matched them.
#[derive(Default)]
pub struct SelectCertificatesResult {
    /// The certificates that a filter matches, in the order they were given.
    pub matching_client_certs: ClientCertIdentityList,
    /// The certificates that no filter matches, in the order they were given.
    pub nonmatching_client_certs: ClientCertIdentityList,
}

/// `CertMatchesSelectionFilters`: whether some dictionary of
/// `auto_selection_filters` matches the issuer and the subject of the
/// certificate. An entry that is not a dictionary is ignored.
fn cert_matches_selection_filters(
    client_cert: &dyn ClientCertIdentity,
    auto_selection_filters: &List,
) -> bool {
    let certificate = client_cert.certificate();
    auto_selection_filters.iter().any(|filter| {
        let Value::Dict(filter) = filter else {
            // The filter has a wrong format, so ignore it. The policy handler
            // reports schema violations of this kind to the UI.
            return false;
        };
        let issuer_pattern = CertificatePrincipalPattern::parse_from_optional_dict(
            dict_at(filter, "ISSUER"),
            "CN",
            "L",
            "O",
            "OU",
        );
        let subject_pattern = CertificatePrincipalPattern::parse_from_optional_dict(
            dict_at(filter, "SUBJECT"),
            "CN",
            "L",
            "O",
            "OU",
        );
        issuer_pattern.matches(certificate.issuer())
            && subject_pattern.matches(certificate.subject())
    })
}

/// `FindDict`: the dictionary under `key`, if the value is one.
fn dict_at<'a>(
    dict: &'a chromium_base::value::Dict,
    key: &str,
) -> Option<&'a chromium_base::value::Dict> {
    dict.get(key).and_then(Value::as_dict)
}

/// `AutoSelectCertificates`: splits `client_certs` into those that a filter in
/// `auto_selection_filters` matches and those that none matches. The order of
/// the certificates is kept in both lists.
pub fn auto_select_certificates(
    auto_selection_filters: &List,
    client_certs: ClientCertIdentityList,
) -> SelectCertificatesResult {
    let mut result = SelectCertificatesResult::default();
    for client_cert in client_certs {
        if cert_matches_selection_filters(client_cert.as_ref(), auto_selection_filters) {
            result.matching_client_certs.push(client_cert);
        } else {
            result.nonmatching_client_certs.push(client_cert);
        }
    }
    result
}
