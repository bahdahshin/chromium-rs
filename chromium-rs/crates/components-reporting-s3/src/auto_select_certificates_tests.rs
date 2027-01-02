// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/certificate_matching/auto_select_certificates_unittest.cc`.
//!
//! The C++ test loads `client_1.pem` and `client_2.pem` from the test
//! certificates directory. This crate has no PEM loader for them, so the
//! certificates are fakes with the issuer and the subject of those files:
//! `client_1` is issued by "B CA" for "Client Cert A", and `client_2` by "E CA"
//! for "Client Cert D". The fakes compare by their bytes, as the C++
//! `EqualsExcludingChain` compares the certificates.

use std::sync::Arc;

use chromium_base::time::Time;
use chromium_base::value::{Dict, List, Value};
use net_cert_s3::client_cert_identity::{
    ClientCertIdentity, ClientCertIdentityData, ClientCertIdentityList, PrivateKeyCallback,
};
use net_ssl_s1::x509_certificate::{
    CertPrincipal, CryptoBuffer, SignatureAlgorithm, X509Certificate,
};

use crate::auto_select_certificates::{auto_select_certificates, SelectCertificatesResult};

#[derive(Debug)]
struct FakeBuffer(Vec<u8>);

impl CryptoBuffer for FakeBuffer {
    fn bytes(&self) -> &[u8] {
        &self.0
    }
}

#[derive(Debug)]
struct FakeCertificate {
    buffer: Arc<dyn CryptoBuffer>,
    buffers: Vec<Arc<dyn CryptoBuffer>>,
    issuer: CertPrincipal,
    subject: CertPrincipal,
}

impl FakeCertificate {
    fn with_names(name: &str, issuer_cn: &str, subject_cn: &str) -> Arc<dyn X509Certificate> {
        let buffer: Arc<dyn CryptoBuffer> = Arc::new(FakeBuffer(name.as_bytes().to_vec()));
        Arc::new(Self {
            buffers: vec![buffer.clone()],
            buffer,
            issuer: CertPrincipal {
                common_name: issuer_cn.to_owned(),
                ..Default::default()
            },
            subject: CertPrincipal {
                common_name: subject_cn.to_owned(),
                ..Default::default()
            },
        })
    }
}

impl X509Certificate for FakeCertificate {
    fn serial_number(&self) -> &[u8] {
        &[]
    }
    fn subject(&self) -> &CertPrincipal {
        &self.subject
    }
    fn issuer(&self) -> &CertPrincipal {
        &self.issuer
    }
    fn valid_start(&self) -> Time {
        Time::default()
    }
    fn valid_expiry(&self) -> Time {
        Time::default()
    }
    fn signature_algorithm(&self) -> Option<SignatureAlgorithm> {
        None
    }
    fn set_valid_start_for_testing(&mut self, _time: Time) {}
    fn set_valid_expiry_for_testing(&mut self, _time: Time) {}
    fn cert_buffer(&self) -> &Arc<dyn CryptoBuffer> {
        &self.buffer
    }
    fn cert_buffers(&self) -> &[Arc<dyn CryptoBuffer>] {
        &self.buffers
    }
    fn equals_excluding_chain(&self, other: &dyn X509Certificate) -> bool {
        self.buffer.bytes() == other.cert_buffer().bytes()
    }
    fn equals_including_chain(&self, other: &dyn X509Certificate) -> bool {
        self.equals_excluding_chain(other)
    }
    fn has_expired(&self) -> bool {
        false
    }
    fn verify_name_match(&self, _hostname: &str) -> bool {
        false
    }
}

#[derive(Debug)]
struct FakeIdentity {
    data: ClientCertIdentityData,
}

impl ClientCertIdentity for FakeIdentity {
    fn data(&self) -> &ClientCertIdentityData {
        &self.data
    }
    fn acquire_private_key(&self, private_key_callback: PrivateKeyCallback) {
        private_key_callback(None);
    }
}

fn identity(cert: Arc<dyn X509Certificate>) -> Box<dyn ClientCertIdentity> {
    Box::new(FakeIdentity {
        data: ClientCertIdentityData::new(cert),
    })
}

fn client_1() -> Arc<dyn X509Certificate> {
    FakeCertificate::with_names("client_1.pem", "B CA", "Client Cert A")
}

fn client_2() -> Arc<dyn X509Certificate> {
    FakeCertificate::with_names("client_2.pem", "E CA", "Client Cert D")
}

fn create_filter_value(issuer: &str, subject: &str) -> Value {
    let mut filter = Dict::new();
    if !issuer.is_empty() {
        filter.insert(
            "ISSUER".to_owned(),
            Value::Dict(Dict::from([(
                "CN".to_owned(),
                Value::String(issuer.to_owned()),
            )])),
        );
    }
    if !subject.is_empty() {
        filter.insert(
            "SUBJECT".to_owned(),
            Value::Dict(Dict::from([(
                "CN".to_owned(),
                Value::String(subject.to_owned()),
            )])),
        );
    }
    Value::Dict(filter)
}

fn default_client_cert_list() -> ClientCertIdentityList {
    vec![identity(client_1()), identity(client_2())]
}

/// The bytes of each certificate of `list`, for the comparisons.
fn names(list: &ClientCertIdentityList) -> Vec<String> {
    list.iter()
        .map(|cert| String::from_utf8_lossy(cert.certificate().cert_buffer().bytes()).into_owned())
        .collect()
}

fn expect_certs(list: &ClientCertIdentityList, expected: &[Arc<dyn X509Certificate>]) {
    let expected: Vec<String> = expected
        .iter()
        .map(|cert| String::from_utf8_lossy(cert.cert_buffer().bytes()).into_owned())
        .collect();
    assert_eq!(names(list), expected);
}

fn select(filters: &List, certs: ClientCertIdentityList) -> SelectCertificatesResult {
    auto_select_certificates(filters, certs)
}

#[test]
fn empty_filters_returns_no_match() {
    let filters = List::new();
    let result = select(&filters, default_client_cert_list());
    assert!(result.matching_client_certs.is_empty());
    expect_certs(&result.nonmatching_client_certs, &[client_1(), client_2()]);
}

#[test]
fn issuer_filter_selects_matching_cert() {
    // client_1 has "B CA" as its issuer; client_2 has "E CA".
    let filters = vec![create_filter_value("B CA", "")];
    let result = select(&filters, default_client_cert_list());
    expect_certs(&result.matching_client_certs, &[client_1()]);
    expect_certs(&result.nonmatching_client_certs, &[client_2()]);
}

#[test]
fn subject_filter_selects_matching_cert() {
    // client_2 has "Client Cert D" as its subject.
    let filters = vec![create_filter_value("", "Client Cert D")];
    let result = select(&filters, default_client_cert_list());
    expect_certs(&result.matching_client_certs, &[client_2()]);
    expect_certs(&result.nonmatching_client_certs, &[client_1()]);
}

#[test]
fn matching_issuer_and_subject_selects_matching_cert() {
    // client_1 has issuer "B CA" and subject "Client Cert A".
    let filters = vec![create_filter_value("B CA", "Client Cert A")];
    let result = select(&filters, default_client_cert_list());
    expect_certs(&result.matching_client_certs, &[client_1()]);
    expect_certs(&result.nonmatching_client_certs, &[client_2()]);
}

#[test]
fn mismatched_issuer_or_subject_selects_nothing() {
    let filters = vec![
        create_filter_value("Bad Issuer", "Client Cert D"),
        create_filter_value("E CA", "Bad Subject"),
    ];
    let result = select(&filters, default_client_cert_list());
    assert!(result.matching_client_certs.is_empty());
    expect_certs(&result.nonmatching_client_certs, &[client_1(), client_2()]);
}

#[test]
fn empty_dict_filter_matches_all_in_order() {
    let filters = vec![Value::Dict(Dict::new())];
    let certs = vec![identity(client_2()), identity(client_1())];
    let result = select(&filters, certs);
    expect_certs(&result.matching_client_certs, &[client_2(), client_1()]);
    assert!(result.nonmatching_client_certs.is_empty());
}

#[test]
fn multiple_filters_match_distinct_certs() {
    let filters = vec![
        create_filter_value("E CA", ""),
        create_filter_value("", "Client Cert A"),
    ];
    let result = select(&filters, default_client_cert_list());
    expect_certs(&result.matching_client_certs, &[client_1(), client_2()]);
    assert!(result.nonmatching_client_certs.is_empty());
}

#[test]
fn non_dict_filter_entries_are_ignored() {
    let filters = vec![
        Value::String("not-a-dict".to_owned()),
        create_filter_value("E CA", ""),
    ];
    let result = select(&filters, default_client_cert_list());
    expect_certs(&result.matching_client_certs, &[client_2()]);
    expect_certs(&result.nonmatching_client_certs, &[client_1()]);
}
