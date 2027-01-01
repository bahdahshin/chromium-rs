// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/browser/ash/login/saml/saml_metric_utils.{h,cc}`: records which
//! SAML identity provider signed the certificate of a device.
//!
//! The certificates are parsed by `net::X509Certificate`, whose parser is not
//! ported: it is the [`CertificateListParser`] trait.
//!
//! ## Differences from the C++
//! - `LOG(WARNING)` messages are not logged.
//! - `base::UmaHistogramEnumeration` records the enum's number. The samples
//!   are at most `kSalesforce`, so the clamp to `kMaxValue` never applies.

use std::sync::Arc;

use chromium_base::metrics::Histograms;
use net_ssl_s1::x509_certificate::X509Certificate;

/// The histogram that the provider is recorded in.
pub const SAML_PROVIDER_HISTOGRAM: &str = "ChromeOS.SAML.Provider";

/// `ChromeOSSamlProvider`: the values are recorded in the histogram.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChromeOsSamlProvider {
    #[default]
    Unknown = 0,
    Failure = 1,
    Adfs = 2,
    Azure = 3,
    Okta = 4,
    Ping = 5,
    Onelogin = 6,
    Microsoft = 7,
    Clever = 8,
    Cloudgate = 9,
    Windows = 10,
    Salesforce = 11,
}

/// `net::X509Certificate::CreateCertificateListFromBytes` with
/// `FORMAT_PEM_CERT_SEQUENCE`. The first entry may be absent, as the C++
/// `nullptr` entry.
pub trait CertificateListParser {
    /// Parses the PEM certificate sequence in `bytes`.
    fn create_certificate_list_from_bytes(
        &self,
        bytes: &[u8],
    ) -> Vec<Option<Arc<dyn X509Certificate>>>;
}

/// The prefixes of the provider names, in the order of the C++ table. When
/// several match, the last one wins.
const PROVIDERS: [(&str, ChromeOsSamlProvider); 10] = [
    ("adfs", ChromeOsSamlProvider::Adfs),
    ("okta", ChromeOsSamlProvider::Okta),
    ("ping identity", ChromeOsSamlProvider::Ping),
    ("onelogin", ChromeOsSamlProvider::Onelogin),
    ("microsoft", ChromeOsSamlProvider::Microsoft),
    (
        "microsoft azure federated sso certificate",
        ChromeOsSamlProvider::Azure,
    ),
    ("clever", ChromeOsSamlProvider::Clever),
    ("cloudgate", ChromeOsSamlProvider::Cloudgate),
    ("windows", ChromeOsSamlProvider::Windows),
    ("salesforce", ChromeOsSamlProvider::Salesforce),
];

/// `RecordSAMLProvider`: records the provider of the certificate in
/// `x509certificate` (PEM text) to `histograms`.
pub fn record_saml_provider(
    histograms: &Histograms,
    parser: &dyn CertificateListParser,
    x509certificate: &[u8],
) {
    let third_party_cert_list = parser.create_certificate_list_from_bytes(x509certificate);

    let mut provider_name = String::new();
    if let Some(Some(first)) = third_party_cert_list.first() {
        let subject = first.subject();
        if let Some(organization) = subject.organization_names.first() {
            provider_name = organization.clone();
        } else {
            // Some providers don't include organization name in the certificate.
            provider_name = subject.common_name.clone();
        }
    }

    let provider_name = provider_name.to_ascii_lowercase();

    let mut saml_provider = ChromeOsSamlProvider::Unknown;
    if provider_name.is_empty() {
        saml_provider = ChromeOsSamlProvider::Failure;
    } else {
        for (prefix, enum_value) in PROVIDERS {
            if provider_name.starts_with(prefix) {
                saml_provider = enum_value;
            }
        }
    }

    histograms.record(SAML_PROVIDER_HISTOGRAM, saml_provider as i64);
}
