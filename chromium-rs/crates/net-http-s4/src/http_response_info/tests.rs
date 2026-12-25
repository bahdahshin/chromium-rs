// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of `net/http/http_response_info_unittest.cc`, and tests of damaged
//! input. The certificate is a stand-in, which holds only its bytes.

use net_base_s2::host_port_pair::{Authority, UrlAuthority};
use net_base_s2::proxy_server::Scheme;
use net_http_s1::http_response_headers::Builder;
use net_http_s1::http_version::HttpVersion;
use net_ssl_s1::x509_certificate::{CertPrincipal, CryptoBuffer, SignatureAlgorithm};
use third_party_api::icu::Idna;
use url_4::component::Component;
use url_parse_s1::url_parse::{parse_authority, ParserMode};

use super::*;
use crate::ssl_connection_status_flags::{
    ssl_connection_status_set_cipher_suite, ssl_connection_status_set_version,
};

#[derive(Debug)]
struct FakeBuffer(Vec<u8>);

impl CryptoBuffer for FakeBuffer {
    fn bytes(&self) -> &[u8] {
        &self.0
    }
}

/// A certificate that holds only its bytes.
#[derive(Debug)]
struct FakeCert {
    buffers: Vec<Arc<dyn CryptoBuffer>>,
    principal: CertPrincipal,
}

impl FakeCert {
    fn create(bytes: &[u8]) -> Arc<dyn X509Certificate> {
        Arc::new(Self {
            buffers: vec![Arc::new(FakeBuffer(bytes.to_vec()))],
            principal: CertPrincipal::default(),
        })
    }
}

impl X509Certificate for FakeCert {
    fn serial_number(&self) -> &[u8] {
        &[]
    }
    fn subject(&self) -> &CertPrincipal {
        &self.principal
    }
    fn issuer(&self) -> &CertPrincipal {
        &self.principal
    }
    fn valid_start(&self) -> Time {
        Time::UNIX_EPOCH
    }
    fn valid_expiry(&self) -> Time {
        Time::UNIX_EPOCH
    }
    fn signature_algorithm(&self) -> Option<SignatureAlgorithm> {
        None
    }
    fn set_valid_start_for_testing(&mut self, _time: Time) {}
    fn set_valid_expiry_for_testing(&mut self, _time: Time) {}
    fn cert_buffer(&self) -> &Arc<dyn CryptoBuffer> {
        &self.buffers[0]
    }
    fn cert_buffers(&self) -> &[Arc<dyn CryptoBuffer>] {
        &self.buffers
    }
    fn equals_excluding_chain(&self, other: &dyn X509Certificate) -> bool {
        self.cert_buffer().bytes() == other.cert_buffer().bytes()
    }
    fn equals_including_chain(&self, other: &dyn X509Certificate) -> bool {
        self.equals_excluding_chain(other)
    }
    fn has_expired(&self) -> bool {
        false
    }
    fn verify_name_match(&self, _hostname: &str) -> bool {
        true
    }
}

struct TestDeps;

impl UrlAuthority for TestDeps {
    fn parse_authority(&self, spec: &str) -> Authority {
        let whole = Component {
            begin: 0,
            len: spec.len() as i32,
        };
        let [username, password, hostname, port] =
            parse_authority(spec.as_bytes(), &whole, ParserMode::SpecialUrl);
        Authority {
            username,
            password,
            hostname,
            port,
        }
    }
}

impl Idna for TestDeps {
    fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
        None
    }
}

impl ProxyDeps for TestDeps {
    fn idna(&self) -> &dyn Idna {
        self
    }
}

impl HttpResponseInfoDeps for TestDeps {
    fn proxy_deps(&self) -> &dyn ProxyDeps {
        self
    }
    fn create_certificate_from_pickle(
        &self,
        iter: &mut PickleIterator<'_>,
    ) -> Option<Arc<dyn X509Certificate>> {
        iter.read_string().map(FakeCert::create)
    }
    fn persist_certificate(&self, cert: &dyn X509Certificate, pickle: &mut Pickle) {
        pickle.write_string(cert.cert_buffer().bytes());
    }
    fn read_signed_certificate_timestamp_from_pickle(&self, iter: &mut PickleIterator<'_>) -> bool {
        iter.read_string().is_some()
    }
    fn cipher_uses_ecdhe_key_exchange(&self, cipher_suite: u16) -> bool {
        // TLS_ECDHE_RSA_WITH_CHACHA20_POLY1305_SHA256.
        cipher_suite == 0xcca8
    }
}

/// `HttpResponseInfoTest::SetUp`.
fn response_info() -> HttpResponseInfo {
    HttpResponseInfo {
        headers: Some(Builder::new(HttpVersion::new(1, 1), b"200 OK").build()),
        ..HttpResponseInfo::default()
    }
}

/// The same with a certificate, for a valid `ssl_info`.
fn tls_response_info(version: SSLVersion, cipher_suite: u16) -> HttpResponseInfo {
    let mut info = response_info();
    info.ssl_info.cert = Some(FakeCert::create(b"ok_cert"));
    let status = &mut info.ssl_info.connection_status;
    ssl_connection_status_set_version(version as i32, status);
    ssl_connection_status_set_cipher_suite(cipher_suite, status);
    info
}

fn restore(pickle: &Pickle) -> Option<(HttpResponseInfo, bool)> {
    let mut info = HttpResponseInfo::default();
    let mut truncated = false;
    info.init_from_pickle(&TestDeps, pickle.iter(), &mut truncated)
        .then_some((info, truncated))
}

fn pickle_and_restore(info: &HttpResponseInfo) -> HttpResponseInfo {
    let (restored, truncated) =
        restore(&info.make_pickle(&TestDeps, false, false)).expect("the pickle is valid");
    assert!(!truncated);
    restored
}

#[test]
fn unused_since_prefetch() {
    let mut info = response_info();
    assert!(!info.unused_since_prefetch);
    assert!(!pickle_and_restore(&info).unused_since_prefetch);
    info.unused_since_prefetch = true;
    assert!(info.clone().unused_since_prefetch);
    assert!(pickle_and_restore(&info).unused_since_prefetch);
}

#[test]
fn proxy_chain() {
    let mut info = response_info();
    assert!(!info.proxy_chain.is_valid());
    assert!(!info.was_fetched_via_proxy());
    assert!(!pickle_and_restore(&info).proxy_chain.is_valid());

    info.proxy_chain = ProxyChain::direct();
    let restored = pickle_and_restore(&info);
    assert!(restored.proxy_chain.is_valid());
    assert!(!restored.was_fetched_via_proxy());

    info.proxy_chain =
        ProxyChain::from_scheme_host_and_port(&TestDeps, Scheme::Http, "foo", Some(80));
    assert!(info.clone().was_fetched_via_proxy());
    let restored = pickle_and_restore(&info);
    assert!(restored.was_fetched_via_proxy());
    assert_eq!(restored.proxy_chain, info.proxy_chain);
}

#[test]
fn pkp_bypass_persists() {
    for bypassed in [true, false] {
        let mut info = response_info();
        info.ssl_info.pkp_bypassed = bypassed;
        assert_eq!(pickle_and_restore(&info).ssl_info.pkp_bypassed, bypassed);
    }
}

#[test]
fn async_revalidation_requested_is_not_persisted() {
    let mut info = response_info();
    assert!(!info.async_revalidation_requested);
    info.async_revalidation_requested = true;
    assert!(info.clone().async_revalidation_requested);
    assert!(!pickle_and_restore(&info).async_revalidation_requested);
}

#[test]
fn stale_revalidation_timeout() {
    let mut info = response_info();
    assert!(info.stale_revalidate_timeout.is_null());
    assert!(pickle_and_restore(&info).stale_revalidate_timeout.is_null());
    let test_time = Time::from_time_t(1000);
    info.stale_revalidate_timeout = test_time;
    assert_eq!(info.clone().stale_revalidate_timeout, test_time);
    assert_eq!(
        pickle_and_restore(&info).stale_revalidate_timeout,
        test_time
    );
}

/// `KeyExchangeGroupECDHE`, `KeyExchangeGroupTLS13`, `LegacyKeyExchangeInfoDHE`
/// and `LegacyKeyExchangeInfoUnknown`.
#[test]
fn key_exchange_group() {
    for (version, cipher_suite, group, expected) in [
        (SSLVersion::Tls12, 0xcca8, 23, 23),
        (SSLVersion::Tls13, 0x1303, 23, 23),
        (SSLVersion::Tls12, 0x0093, 1024, 0),
        (SSLVersion::Tls12, 0xffff, 1024, 0),
    ] {
        let mut info = tls_response_info(version, cipher_suite);
        info.ssl_info.key_exchange_group = group;
        let restored = pickle_and_restore(&info);
        assert_eq!(restored.ssl_info.key_exchange_group, expected);
    }
}

#[test]
fn peer_signature_algorithm() {
    let mut info = tls_response_info(SSLVersion::Unknown, 0);
    info.ssl_info.peer_signature_algorithm = 0x0804;
    let restored = pickle_and_restore(&info);
    assert_eq!(restored.ssl_info.peer_signature_algorithm, 0x0804);
}

#[test]
fn encrypted_client_hello() {
    for value in [false, true] {
        let mut info = tls_response_info(SSLVersion::Unknown, 0);
        info.ssl_info.encrypted_client_hello = value;
        let restored = pickle_and_restore(&info);
        assert_eq!(restored.ssl_info.encrypted_client_hello, value);
    }
}

#[test]
fn fails_init_from_pickle_with_ssl_v3() {
    let info = tls_response_info(SSLVersion::Tls12, 0);
    let restored = pickle_and_restore(&info);
    assert_eq!(
        ssl_connection_status_to_version(restored.ssl_info.connection_status),
        SSLVersion::Tls12
    );
    let info = tls_response_info(SSLVersion::Ssl3, 0);
    assert!(restore(&info.make_pickle(&TestDeps, false, false)).is_none());
}

#[test]
fn dns_aliases() {
    let mut info = response_info();
    assert!(pickle_and_restore(&info).dns_aliases.is_empty());
    info.dns_aliases = [b"alias1", b"alias2", b"alias3"]
        .map(|alias| alias.to_vec())
        .into();
    assert_eq!(pickle_and_restore(&info).dns_aliases, info.dns_aliases);
}

#[test]
fn dictionary_flags_are_not_persisted() {
    let mut info = response_info();
    info.did_send_available_dictionary = true;
    info.did_use_shared_dictionary = true;
    let restored = pickle_and_restore(&info);
    assert!(!restored.did_send_available_dictionary);
    assert!(!restored.did_use_shared_dictionary);
}

/// `EncodedBodySize`, `EmptyEncodedBodySize` and `NegativeEncodedBodySize`.
#[test]
fn encoded_body_size() {
    let mut info = response_info();
    assert_eq!(pickle_and_restore(&info).encoded_body_size, None);
    let pickle = info.make_pickle_with_signed_body_size_for_testing(&TestDeps, false, false, -1);
    let (restored, _) = restore(&pickle).expect("a negative size is ignored");
    assert_eq!(restored.encoded_body_size, None);
    info.encoded_body_size = Some(12345);
    assert_eq!(pickle_and_restore(&info).encoded_body_size, Some(12345));
}

#[test]
fn zstd_uncompressed_body_size() {
    let mut info = response_info();
    assert_eq!(pickle_and_restore(&info).zstd_uncompressed_body_size, None);
    info.zstd_uncompressed_body_size = Some(7);
    let restored = pickle_and_restore(&info);
    assert_eq!(restored.zstd_uncompressed_body_size, Some(7));
    // A negative size is refused.
    info.zstd_uncompressed_body_size = Some(-1);
    assert!(restore(&info.make_pickle(&TestDeps, false, false)).is_none());
}

#[test]
fn was_fetched_with_credentials() {
    let mut info = response_info();
    assert!(info.was_fetched_with_credentials);
    for value in [false, true] {
        info.was_fetched_with_credentials = value;
        assert_eq!(info.clone().was_fetched_with_credentials, value);
        assert_eq!(
            pickle_and_restore(&info).was_fetched_with_credentials,
            value
        );
    }
}

#[test]
fn was_fetched_with_credentials_legacy_entry_defaults_true() {
    for has_extra_flags in [false, true] {
        let mut pickle = Pickle::new();
        if has_extra_flags {
            pickle.write_int(3 | 1 << 31);
            pickle.write_int(0);
        } else {
            pickle.write_int(3);
        }
        pickle.write_i64(0);
        pickle.write_i64(0);
        let headers = response_info().headers.expect("set");
        headers.persist(&mut pickle, PERSIST_RAW);
        pickle.write_string(b"127.0.0.1");
        pickle.write_u16(80);

        let (restored, truncated) = restore(&pickle).expect("a valid old entry");
        assert!(!truncated);
        assert!(restored.was_fetched_with_credentials);
        assert_eq!(restored.remote_endpoint.to_string(), "127.0.0.1:80");
    }
}

// Tests that are not in the C++.

/// Every field that is persisted, at once.
fn full_response_info() -> HttpResponseInfo {
    let mut info = tls_response_info(SSLVersion::Tls13, 0x1303);
    info.ssl_info.cert_status = 5;
    info.ssl_info.key_exchange_group = 23;
    info.ssl_info.peer_signature_algorithm = 0x0804;
    info.request_time = Time::from_time_t(1);
    info.response_time = Time::from_time_t(2);
    info.original_response_time = Time::from_time_t(3);
    info.stale_revalidate_timeout = Time::from_time_t(4);
    info.was_alpn_negotiated = true;
    info.alpn_negotiated_protocol = b"h2".to_vec();
    info.connection_info = HttpConnectionInfo::Http2;
    info.dns_aliases = [b"alias".to_vec()].into();
    info.proxy_chain =
        ProxyChain::from_scheme_host_and_port(&TestDeps, Scheme::Https, "foo", Some(443));
    info.encoded_body_size = Some(1);
    info.zstd_uncompressed_body_size = Some(2);
    info
}

#[test]
fn all_fields_survive() {
    let info = full_response_info();
    let pickle = info.make_pickle(&TestDeps, false, true);
    let (restored, truncated) = restore(&pickle).expect("valid");
    assert!(truncated);
    assert!(restored.was_cached);
    assert_eq!(
        restored.make_pickle(&TestDeps, false, true).as_bytes(),
        pickle.as_bytes()
    );
}

/// A cache entry that is cut off anywhere is refused, without a panic.
#[test]
fn damaged_entries_are_refused() {
    let pickle = full_response_info().make_pickle(&TestDeps, false, false);
    let mut words = Vec::new();
    let mut iter = pickle.iter();
    while let Some(word) = iter.read_int() {
        words.push(word);
    }
    for len in 0..words.len() {
        let mut cut = Pickle::new();
        words[..len].iter().for_each(|word| cut.write_int(*word));
        assert!(restore(&cut).is_none(), "{len} of {} words", words.len());
    }
    // Large counts and lengths fail too. They need no memory.
    for position in 0..words.len() {
        for value in [i32::MAX, i32::MIN, -1] {
            let mut damaged = Pickle::new();
            for (index, word) in words.iter().enumerate() {
                damaged.write_int(if index == position { value } else { *word });
            }
            restore(&damaged);
        }
    }
}

#[test]
fn connection_info_values() {
    for value in 1..=HttpConnectionInfo::Quic2Draft8 as i32 {
        let info = connection_info_from_value(value).expect("in range");
        assert_eq!(info as i32, value);
    }
    for value in [-1, 0, HttpConnectionInfo::Quic2Draft8 as i32 + 1] {
        assert_eq!(connection_info_from_value(value), None);
    }
}
