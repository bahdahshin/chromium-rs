// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/devtools/devtools_response_store.h` and `.cc`.
//!
//! The C++ hashes the URL with `crypto::hash::Sha256`. Here the caller passes
//! the SHA-256 implementation as a `crypto_s1::primitives::Primitives` value.
//! Request ids are bytes, as in C++, and are not converted to text.

use crate::hashing_lru_cache::HashingLruCache;
use crypto_s1::hash::sha256;
use crypto_s1::primitives::Primitives;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_http_s4::alternate_protocol_usage::AlternateProtocolUsage;
use net_ssl_s1::cert_status_flags::CertStatus;
use net_ssl_s1::ssl_info::SSLInfo;
use url_parse_s1::Url;
use url_s2::gurl::GURL;

/// `DevToolsResponseStore::kDefaultMaxSize`.
pub const DEFAULT_MAX_SIZE: usize = 1000;
/// `DevToolsResponseStore::kMaxRequestIdLength`.
pub const MAX_REQUEST_ID_LENGTH: usize = 256;
/// `DevToolsResponseStore::kMaxMissedLookups`.
pub const MAX_MISSED_LOOKUPS: usize = DEFAULT_MAX_SIZE;

/// The number of alias hops that `Find` follows.
const MAX_ALIAS_HOPS: usize = 8;

/// A SHA-256 digest of a URL without its fragment.
type UrlDigest = [u8; 32];

/// A request id and the digest of a URL.
type Key = (Vec<u8>, UrlDigest);

/// `DevToolsResponseStore::Record`: the security and connection data of one
/// response.
#[derive(Clone, Debug)]
pub struct Record {
    /// The certificate status flags.
    pub cert_status: CertStatus,
    /// The SSL info of the connection, if there was one.
    pub ssl_info: Option<SSLInfo>,
    /// The address of the remote endpoint.
    pub remote_endpoint: IPEndPoint,
    /// The protocol name, such as `h2`. It is bytes, as in C++.
    pub protocol: Vec<u8>,
    /// True if the connection was reused.
    pub connection_reused: bool,
    /// The ID of the connection.
    pub connection_id: u32,
    /// How an alternate protocol was used.
    pub alternate_protocol_usage: AlternateProtocolUsage,
}

impl Default for Record {
    fn default() -> Self {
        Self {
            cert_status: 0,
            ssl_info: None,
            remote_endpoint: IPEndPoint::default(),
            protocol: Vec::new(),
            connection_reused: false,
            connection_id: 0,
            alternate_protocol_usage: AlternateProtocolUsage::UnspecifiedReason,
        }
    }
}

/// `DevToolsResponseStore`: keeps the response records of a DevTools session,
/// keyed by request id and URL without its fragment.
pub struct DevToolsResponseStore {
    /// Hashes URLs.
    primitives: Box<dyn Primitives>,
    records: HashingLruCache<Key, Record>,
    missed_lookups: HashingLruCache<Key, ()>,
    url_aliases: HashingLruCache<Key, UrlDigest>,
}

/// `IsValidKey`: a request id that is not empty and not too long, and a valid URL.
fn is_valid_key(request_id: &[u8], url: &GURL) -> bool {
    !request_id.is_empty() && request_id.len() <= MAX_REQUEST_ID_LENGTH && url.is_valid()
}

impl DevToolsResponseStore {
    /// Creates a store that holds at most `max_size` records.
    pub fn new(max_size: usize, primitives: Box<dyn Primitives>) -> Self {
        Self {
            primitives,
            records: HashingLruCache::new(max_size),
            missed_lookups: HashingLruCache::new(MAX_MISSED_LOOKUPS),
            url_aliases: HashingLruCache::new(max_size),
        }
    }

    /// Creates a store with `DEFAULT_MAX_SIZE`.
    pub fn with_default_size(primitives: Box<dyn Primitives>) -> Self {
        Self::new(DEFAULT_MAX_SIZE, primitives)
    }

    /// Stores `record` for `request_id` and `url`. Returns true if a missed
    /// lookup for the same request id and URL was waiting for it.
    pub fn add(&mut self, request_id: &[u8], url: &GURL, record: Record) -> bool {
        if !is_valid_key(request_id, url) {
            return false;
        }
        let key = self.key(request_id, url);
        let mut matched_missed_lookup = false;
        if !self.missed_lookups.is_empty() && self.missed_lookups.peek(&key).is_some() {
            self.missed_lookups.erase(&key);
            matched_missed_lookup = true;
        }
        if !self.url_aliases.is_empty() && self.url_aliases.peek(&key).is_some() {
            self.url_aliases.erase(&key);
        }
        self.records.put(key, record);
        matched_missed_lookup
    }

    /// Remembers that a lookup for `request_id` and `url` found nothing.
    pub fn record_missed_lookup(&mut self, request_id: &[u8], url: &GURL) {
        if !is_valid_key(request_id, url) {
            return;
        }
        let key = self.key(request_id, url);
        self.missed_lookups.put(key, ());
    }

    /// Makes the record of `alias_url` be the record of `target_url`, for the
    /// same request id.
    pub fn add_url_alias(&mut self, request_id: &[u8], alias_url: &GURL, target_url: &GURL) {
        if !is_valid_key(request_id, alias_url) || !target_url.is_valid() {
            return;
        }
        let alias_digest = self.digest_url_without_ref(alias_url);
        let target_digest = self.digest_url_without_ref(target_url);
        if alias_digest == target_digest {
            return;
        }
        let key: Key = (request_id.to_vec(), alias_digest);
        if self.records.peek(&key).is_some() {
            self.records.erase(&key);
        }
        self.url_aliases.put(key, target_digest);
    }

    /// Removes the record, the aliases and the missed lookup of `request_id`
    /// and `url`.
    pub fn remove(&mut self, request_id: &[u8], url: &GURL) {
        if !is_valid_key(request_id, url) {
            return;
        }
        let key = self.key(request_id, url);
        if self.records.peek(&key).is_some() {
            self.records.erase(&key);
        }
        if !self.url_aliases.is_empty() {
            let (key_ref, digest_ref) = (&key, &key.1);
            self.url_aliases.retain(|alias_key, target| {
                let erase =
                    alias_key == key_ref || (alias_key.0 == request_id && target == digest_ref);
                !erase
            });
        }
        if !self.missed_lookups.is_empty() && self.missed_lookups.peek(&key).is_some() {
            self.missed_lookups.erase(&key);
        }
    }

    /// Returns the record for `request_id` and `url`, following up to
    /// `MAX_ALIAS_HOPS` aliases. The record is made the most recently used.
    pub fn find(&mut self, request_id: &[u8], url: &GURL) -> Option<&Record> {
        if !is_valid_key(request_id, url) {
            return None;
        }
        let mut key = self.key(request_id, url);
        let mut found: Option<Key> = None;
        for hop in 0..=MAX_ALIAS_HOPS {
            if self.records.get(&key).is_some() {
                found = Some(key.clone());
                break;
            }
            if hop == MAX_ALIAS_HOPS || self.url_aliases.is_empty() {
                break;
            }
            let Some(target) = self.url_aliases.get(&key).copied() else {
                break;
            };
            key.1 = target;
        }
        let found = found?;
        self.records.peek(&found)
    }

    /// Removes all records, missed lookups and aliases.
    pub fn clear(&mut self) {
        self.records.clear();
        self.missed_lookups.clear();
        self.url_aliases.clear();
    }

    /// The number of records.
    pub fn size(&self) -> usize {
        self.records.len()
    }

    fn key(&self, request_id: &[u8], url: &GURL) -> Key {
        (request_id.to_vec(), self.digest_url_without_ref(url))
    }

    /// `DigestUrlWithoutRef`: the SHA-256 digest of the URL without its fragment.
    fn digest_url_without_ref(&self, url: &GURL) -> UrlDigest {
        if !url.has_ref() {
            return sha256(self.primitives.as_ref(), url.spec());
        }
        let without_ref = url.get_without_ref(&Url::default());
        sha256(self.primitives.as_ref(), without_ref.spec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::strings::base64_decode_forgiving;
    use chromium_base::time::Time;
    use crypto_s1::reference::ReferencePrimitives;
    use net_base_s1::ip_address::IPAddress;
    use net_cert_s2::cert_status_flags::CERT_STATUS_DATE_INVALID;
    use net_http_s4::alternate_protocol_usage::AlternateProtocolUsage as Usage;
    use net_ssl_s1::x509_certificate::{
        CertPrincipal, CryptoBuffer, SignatureAlgorithm, X509Certificate,
    };
    use std::sync::Arc;
    use url_parse_s1::gurl;

    #[derive(Debug)]
    struct FakeBuffer(Vec<u8>);

    impl CryptoBuffer for FakeBuffer {
        fn bytes(&self) -> &[u8] {
            &self.0
        }
    }

    /// A certificate that holds only its DER bytes. This port has no X.509
    /// parser, so the C++ `ImportCertFromFile` is replaced by decoding the PEM
    /// body. The store and the comparison use the bytes only, as
    /// `equals_excluding_chain` does.
    #[derive(Debug)]
    struct FakeCert {
        buffers: Vec<Arc<dyn CryptoBuffer>>,
        subject: CertPrincipal,
        issuer: CertPrincipal,
    }

    impl X509Certificate for FakeCert {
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
            self.cert_buffers()
                .iter()
                .map(|buffer| buffer.bytes())
                .eq(other.cert_buffers().iter().map(|buffer| buffer.bytes()))
        }
        fn has_expired(&self) -> bool {
            false
        }
        fn verify_name_match(&self, _hostname: &str) -> bool {
            false
        }
    }

    /// The certificate of `ok_cert.pem`, as the C++ `ImportCertFromFile` gives it.
    fn ok_cert() -> Arc<dyn X509Certificate> {
        let der = base64_decode_forgiving(OK_CERT_BASE64).expect("base64 of ok_cert.pem");
        Arc::new(FakeCert {
            buffers: vec![Arc::new(FakeBuffer(der))],
            subject: CertPrincipal::default(),
            issuer: CertPrincipal::default(),
        })
    }

    /// The base64 body of the `CERTIFICATE` block of `ok_cert.pem` in
    /// `net/data/ssl/certificates`, copied as it is.
    const OK_CERT_BASE64: &str = concat!(
        "MIIDzzCCAregAwIBAgIRAK9kR/vDHU5m5LMjLXXQ+CEwDQYJKoZIhvcNAQELBQAw",
        "YzELMAkGA1UEBhMCVVMxEzARBgNVBAgMCkNhbGlmb3JuaWExFjAUBgNVBAcMDU1v",
        "dW50YWluIFZpZXcxEDAOBgNVBAoMB1Rlc3QgQ0ExFTATBgNVBAMMDFRlc3QgUm9v",
        "dCBDQTAeFw0yNjEwMTIyMTU4NTdaFw0yODEwMTEyMTU4NTdaMGAxCzAJBgNVBAYT",
        "AlVTMRMwEQYDVQQIDApDYWxpZm9ybmlhMRYwFAYDVQQHDA1Nb3VudGFpbiBWaWV3",
        "MRAwDgYDVQQKDAdUZXN0IENBMRIwEAYDVQQDDAkxMjcuMC4wLjEwggEiMA0GCSqG",
        "SIb3DQEBAQUAA4IBDwAwggEKAoIBAQDgU/TzmMEUMwLIpG3+qir3lD2mbwDfO95M",
        "n6PqB9Ss5VsN0azg7fnFmB01LeWzSZcUhUQP3EzSZwiIAaXYp+uT0Wqh91HnhH5S",
        "Kn28bw7Y27amPt7c9aRolkQRhQLtRxLfuGBxlXtih2h6RFYJ1bTI8fbJRpKLaOiD",
        "1dWGcSPDgB6/bAHH0qS8QG3g48AuMHi9rd0lZtP1BwdW187icsUlfQzhp28AqNqr",
        "S1RDCWSktlI4L7fMAd0cAycDR7/f5jew7RjcUQvUdSLfUHs86zc5HJtvCHunBayM",
        "Q/fx2lEGs4JFPsiBc56wpc92lq+BLKwBKkpYSx2+/x+Fwife8XgLAgMBAAGjgYAw",
        "fjAMBgNVHRMBAf8EAjAAMB0GA1UdDgQWBBTi4KRzlZvpbv3OKcRvB4ELlr1HujAf",
        "BgNVHSMEGDAWgBSbJguKmKm7HbkfHOMaQDPtjheIqzAdBgNVHSUEFjAUBggrBgEF",
        "BQcDAQYIKwYBBQUHAwIwDwYDVR0RBAgwBocEfwAAATANBgkqhkiG9w0BAQsFAAOC",
        "AQEAPZGqdeIvBIivTn3A0EHtnuTX91Ij8XMzDv+TAycUT/daQ7FLVPXsdnDQEy/I",
        "ruOX/qINGEolC7rnyBlvXcxcFLQs2sZB0u3LJLKiqOoYcoY++U4KuLtapYp9TYS6",
        "VW9CyW0O10uDad2j6yTX1pKh8LW2Dj3LOuML2MOlR5iLLEmSDKX6iDNZJZ1JlpGE",
        "31T79ESfU6eqC43/1E6JFLbq5rvfQmCYGSIICPL7NYERe89ss6ImDwZiX6Ci91+/",
        "p3YzC+5t/ZkTWSn5HFBpY/tcsbZ7fTRL/Nf3D67qNgVohQniCuiGuduD1hstFw38",
        "ocJp8ZpPrP5mXzuGzxLT/gl0DQ==",
    );

    /// The record of the C++ `MakeRecord()`.
    fn make_record() -> Record {
        Record {
            cert_status: CERT_STATUS_DATE_INVALID,
            ssl_info: Some(SSLInfo {
                cert: Some(ok_cert()),
                cert_status: CERT_STATUS_DATE_INVALID,
                ..SSLInfo::default()
            }),
            remote_endpoint: IPEndPoint::new(IPAddress::from_ipv4(127, 0, 0, 1), 443, None),
            protocol: b"h2".to_vec(),
            connection_reused: true,
            connection_id: 7,
            alternate_protocol_usage: Usage::Broken,
        }
    }

    fn store() -> DevToolsResponseStore {
        DevToolsResponseStore::with_default_size(Box::new(ReferencePrimitives))
    }

    fn store_with_size(max_size: usize) -> DevToolsResponseStore {
        DevToolsResponseStore::new(max_size, Box::new(ReferencePrimitives))
    }

    fn with_protocol(protocol: &str) -> Record {
        Record {
            protocol: protocol.as_bytes().to_vec(),
            ..make_record()
        }
    }

    #[test]
    fn finds_record_with_equal_url() {
        let mut store = store();
        store.add(b"1", &gurl("https://a.test/image.png"), make_record());
        let record = store.find(b"1", &gurl("https://a.test/image.png")).cloned();
        let record = record.expect("record");
        assert_eq!(CERT_STATUS_DATE_INVALID, record.cert_status);
        let ssl_info = record.ssl_info.as_ref().expect("ssl info");
        let cert = ssl_info.cert.as_ref().expect("cert");
        assert!(cert.equals_excluding_chain(ok_cert().as_ref()));
        assert_eq!(CERT_STATUS_DATE_INVALID, ssl_info.cert_status);
        assert_eq!(b"h2".to_vec(), record.protocol);
        assert_eq!(443, record.remote_endpoint.port());
        assert!(record.connection_reused);
        assert_eq!(7, record.connection_id);
        assert_eq!(Usage::Broken, record.alternate_protocol_usage);
    }

    #[test]
    fn ignores_fragment() {
        let mut store = store();
        store.add(
            b"1",
            &gurl("https://a.test/image.png#stored"),
            make_record(),
        );
        assert!(store
            .find(b"1", &gurl("https://a.test/image.png#reported"))
            .is_some());
        assert!(store
            .find(b"1", &gurl("https://a.test/image.png"))
            .is_some());
        assert_eq!(1, store.size());
    }

    #[test]
    fn rejects_different_url() {
        let mut store = store();
        store.add(b"1", &gurl("https://a.test/image.png"), make_record());
        assert!(store
            .find(b"1", &gurl("https://b.test/image.png"))
            .is_none());
        assert!(store
            .find(b"1", &gurl("https://a.test/image.png?query"))
            .is_none());
        assert!(store.find(b"1", &gurl("http://a.test/image.png")).is_none());
    }

    #[test]
    fn unknown_request_id() {
        let mut store = store();
        assert!(store
            .find(b"1", &gurl("https://a.test/image.png"))
            .is_none());
        store.add(b"1", &gurl("https://a.test/image.png"), make_record());
        assert!(store
            .find(b"2", &gurl("https://a.test/image.png"))
            .is_none());
    }

    #[test]
    fn ignores_empty_request_id() {
        let mut store = store();
        store.add(b"", &gurl("https://a.test/image.png"), make_record());
        assert_eq!(0, store.size());
        assert!(store.find(b"", &gurl("https://a.test/image.png")).is_none());
    }

    #[test]
    fn ignores_invalid_url() {
        let mut store = store();
        store.add(b"1", &gurl("invalid#fragment"), make_record());
        store.add(b"1", &GURL::default(), make_record());
        assert_eq!(0, store.size());
        assert!(store.find(b"1", &gurl("invalid#fragment")).is_none());
        assert!(store.find(b"1", &gurl("other-invalid#fragment")).is_none());
        assert!(store.find(b"1", &GURL::default()).is_none());
        store.add(b"1", &gurl("https://a.test/image.png"), make_record());
        assert_eq!(1, store.size());
        assert!(store.find(b"1", &gurl("invalid#fragment")).is_none());
        assert!(store.find(b"1", &GURL::default()).is_none());
    }

    #[test]
    fn keeps_one_record_for_each_redirect_hop() {
        let mut store = store();
        store.add(
            b"1",
            &gurl("https://a.test/redirect"),
            with_protocol("http/1.1"),
        );
        store.add(b"1", &gurl("https://b.test/final"), make_record());
        assert_eq!(2, store.size());
        let record = store.find(b"1", &gurl("https://a.test/redirect")).cloned();
        assert_eq!(b"http/1.1".to_vec(), record.expect("record").protocol);
        let record = store.find(b"1", &gurl("https://b.test/final")).cloned();
        assert_eq!(b"h2".to_vec(), record.expect("record").protocol);
    }

    #[test]
    fn redirect_chain_that_visits_url_twice_keeps_later_record() {
        let mut store = store();
        store.add(b"1", &gurl("https://a.test/"), with_protocol("http/1.1"));
        store.add(b"1", &gurl("https://b.test/"), make_record());
        store.add(b"1", &gurl("https://a.test/"), with_protocol("h3"));
        assert_eq!(2, store.size());
        let record = store.find(b"1", &gurl("https://a.test/")).cloned();
        assert_eq!(b"h3".to_vec(), record.expect("record").protocol);
    }

    #[test]
    fn ignores_long_request_id() {
        let mut store = store();
        let long_id = vec![b'a'; MAX_REQUEST_ID_LENGTH + 1];
        store.add(&long_id, &gurl("https://a.test/"), make_record());
        assert_eq!(0, store.size());
        assert!(store.find(&long_id, &gurl("https://a.test/")).is_none());
        let max_id = vec![b'a'; MAX_REQUEST_ID_LENGTH];
        store.add(&max_id, &gurl("https://a.test/"), make_record());
        assert_eq!(1, store.size());
        assert!(store.find(&max_id, &gurl("https://a.test/")).is_some());
    }

    #[test]
    fn keeps_record_for_long_url() {
        let mut store = store();
        let long_url = format!("https://a.test/?{}", "a".repeat(100 * 1024));
        assert!(gurl(&long_url).is_valid());
        store.add(b"1", &gurl(&long_url), make_record());
        assert_eq!(1, store.size());
        assert!(store.find(b"1", &gurl(&long_url)).is_some());
        assert!(store
            .find(b"1", &gurl(&format!("{long_url}#fragment")))
            .is_some());
        // The URLs are different only in the last character.
        assert!(store.find(b"1", &gurl(&format!("{long_url}a"))).is_none());
        let shorter = &long_url[..long_url.len() - 1];
        assert!(store.find(b"1", &gurl(shorter)).is_none());
    }

    #[test]
    fn second_add_for_same_url_replaces_record() {
        let mut store = store();
        store.add(b"1", &gurl("https://a.test/image.png"), make_record());
        store.add(b"1", &gurl("https://a.test/image.png"), with_protocol("h3"));
        assert_eq!(1, store.size());
        let record = store.find(b"1", &gurl("https://a.test/image.png")).cloned();
        assert_eq!(b"h3".to_vec(), record.expect("record").protocol);
    }

    #[test]
    fn removes_least_recently_used_record() {
        let mut store = store_with_size(2);
        store.add(b"1", &gurl("https://a.test/1"), make_record());
        store.add(b"2", &gurl("https://a.test/2"), make_record());
        // Use the first record, so that the second one is the oldest.
        assert!(store.find(b"1", &gurl("https://a.test/1")).is_some());
        store.add(b"3", &gurl("https://a.test/3"), make_record());
        assert_eq!(2, store.size());
        assert!(store.find(b"1", &gurl("https://a.test/1")).is_some());
        assert!(store.find(b"2", &gurl("https://a.test/2")).is_none());
        assert!(store.find(b"3", &gurl("https://a.test/3")).is_some());
    }

    #[test]
    fn clear() {
        let mut store = store();
        store.add(b"1", &gurl("https://a.test/1"), make_record());
        store.record_missed_lookup(b"2", &gurl("https://a.test/2"));
        store.add_url_alias(
            b"1",
            &gurl("https://a.test/orig"),
            &gurl("https://a.test/1"),
        );
        store.clear();
        assert_eq!(0, store.size());
        assert!(store.find(b"1", &gurl("https://a.test/1")).is_none());
        assert!(!store.add(b"2", &gurl("https://a.test/2"), make_record()));
        // Re-adding the target record must not match via the cleared alias.
        store.add(b"1", &gurl("https://a.test/1"), make_record());
        assert!(store.find(b"1", &gurl("https://a.test/orig")).is_none());
    }

    #[test]
    fn add_detects_late_record_after_missed_lookup() {
        let mut store = store();
        // Adding without a prior missed lookup returns false.
        assert!(!store.add(b"1", &gurl("https://a.test/1"), make_record()));
        // Recording a missed lookup causes the next matching add to return true
        // once (ignoring URL fragments), and clears the missed-lookup entry.
        store.record_missed_lookup(b"2", &gurl("https://a.test/2#reported"));
        assert!(store.add(b"2", &gurl("https://a.test/2#stored"), make_record()));
        assert!(!store.add(b"2", &gurl("https://a.test/2"), make_record()));
        // A different URL or request id does not match.
        store.record_missed_lookup(b"3", &gurl("https://a.test/3"));
        assert!(!store.add(b"3", &gurl("https://a.test/other"), make_record()));
        assert!(!store.add(b"4", &gurl("https://a.test/3"), make_record()));
        assert!(store.add(b"3", &gurl("https://a.test/3"), make_record()));
    }

    #[test]
    fn missed_lookups_are_bounded() {
        let mut store = store();
        for i in 0..=MAX_MISSED_LOOKUPS {
            store.record_missed_lookup(i.to_string().as_bytes(), &gurl("https://a.test/item"));
        }
        // Entry 0 was evicted; the newest entry is still tracked.
        assert!(!store.add(b"0", &gurl("https://a.test/item"), make_record()));
        let newest = MAX_MISSED_LOOKUPS.to_string();
        assert!(store.add(
            newest.as_bytes(),
            &gurl("https://a.test/item"),
            make_record()
        ));
    }

    #[test]
    fn url_alias_finds_overridden_record() {
        let mut store = store();
        store.add_url_alias(
            b"1",
            &gurl("https://a.test/original#frag"),
            &gurl("http://b.test/overridden"),
        );
        store.add(
            b"1",
            &gurl("http://b.test/overridden"),
            with_protocol("http/1.1"),
        );
        let found = store.find(b"1", &gurl("https://a.test/original")).cloned();
        assert_eq!(b"http/1.1".to_vec(), found.expect("record").protocol);
        // A different request ID does not inherit the alias.
        assert!(store.find(b"2", &gurl("https://a.test/original")).is_none());
    }

    #[test]
    fn url_alias_follows_chain_and_ignores_self_and_cycles() {
        let mut store = store();
        // Self-alias (ignoring fragment) is ignored and does not erase an existing
        // record for the same URL.
        store.add(b"1", &gurl("https://a.test/same"), make_record());
        store.add_url_alias(
            b"1",
            &gurl("https://a.test/same#a"),
            &gurl("https://a.test/same#b"),
        );
        assert!(store.find(b"1", &gurl("https://a.test/same")).is_some());
        // Chained aliases A -> B -> C resolve to C's record.
        store.add_url_alias(b"1", &gurl("https://a.test/a"), &gurl("https://b.test/b"));
        store.add_url_alias(b"1", &gurl("https://b.test/b"), &gurl("https://c.test/c"));
        store.add(b"1", &gurl("https://c.test/c"), with_protocol("h3"));
        let found = store.find(b"1", &gurl("https://a.test/a")).cloned();
        assert_eq!(b"h3".to_vec(), found.expect("record").protocol);
        // Alias cycle terminates cleanly without hanging.
        store.add_url_alias(b"2", &gurl("https://a.test/x"), &gurl("https://a.test/y"));
        store.add_url_alias(b"2", &gurl("https://a.test/y"), &gurl("https://a.test/x"));
        assert!(store.find(b"2", &gurl("https://a.test/x")).is_none());
    }

    #[test]
    fn url_alias_and_record_clear_stale_entries_on_write() {
        let mut store = store();
        // Same-URL redirect loop: A loads first, then a second load of A is
        // overridden to B. Find(A) returns B's record rather than the stale A record.
        store.add(b"1", &gurl("https://a.test/loop"), with_protocol("h2"));
        store.add_url_alias(
            b"1",
            &gurl("https://a.test/loop"),
            &gurl("http://b.test/overridden"),
        );
        store.add(
            b"1",
            &gurl("http://b.test/overridden"),
            with_protocol("http/1.1"),
        );
        let found = store.find(b"1", &gurl("https://a.test/loop")).cloned();
        assert_eq!(b"http/1.1".to_vec(), found.expect("record").protocol);
        // Reverse case: A is overridden to B, then B redirects back to A and loads A.
        // The fresh record for A supersedes the earlier alias.
        store.add(b"1", &gurl("https://a.test/loop"), with_protocol("h3"));
        let found = store.find(b"1", &gurl("https://a.test/loop")).cloned();
        assert_eq!(b"h3".to_vec(), found.expect("record").protocol);
    }

    #[test]
    fn remove_erases_record_alias_and_missed_lookup() {
        let mut store = store();
        store.add(b"1", &gurl("https://a.test/1#frag"), make_record());
        store.add_url_alias(
            b"1",
            &gurl("https://a.test/orig"),
            &gurl("https://a.test/1"),
        );
        store.record_missed_lookup(b"1", &gurl("https://a.test/1"));
        store.remove(b"1", &gurl("https://a.test/1"));
        assert_eq!(0, store.size());
        assert!(store.find(b"1", &gurl("https://a.test/1")).is_none());
        assert!(store.find(b"1", &gurl("https://a.test/orig")).is_none());
        // Missed-lookup entry was also removed, and the alias pointing to the
        // removed target URL was erased so a later load of the target URL does not
        // match the old alias.
        assert!(!store.add(b"1", &gurl("https://a.test/1"), make_record()));
        assert!(store.find(b"1", &gurl("https://a.test/orig")).is_none());
        // Removing an alias source URL clears the alias itself.
        store.add_url_alias(
            b"1",
            &gurl("https://a.test/orig2"),
            &gurl("https://a.test/1"),
        );
        store.remove(b"1", &gurl("https://a.test/orig2"));
        assert!(store.find(b"1", &gurl("https://a.test/orig2")).is_none());
        assert!(store.find(b"1", &gurl("https://a.test/1")).is_some());
    }
}
