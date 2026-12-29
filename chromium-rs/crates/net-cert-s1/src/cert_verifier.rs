// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/cert_verifier.h` and `net/cert/cert_verifier.cc`.
//!
//! [`CertVerifier`] is a trait. The implementations (`MultiThreadedCertVerifier`,
//! `CachingCertVerifier`, `CoalescingCertVerifier`) are not in this crate.
//! The types that the C++ header takes from other files, `CertVerifyResult`,
//! `CertNetFetcher` and the `CertVerifyProc` parameters, are associated types,
//! so each implementation names its own.

use std::cmp::Ordering;
use std::sync::Arc;

use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_ssl_s1::x509_certificate::X509Certificate;
use third_party_api::crypto::{Digest, HashKind};

/// `CertVerifier::Observer`. Observers are told when the verifier's internal
/// configuration changes, so that they can drop cached trust decisions.
pub trait Observer: Send + Sync {
    /// Called when the certificate verifier changes internal configuration.
    /// This is not called by [`CertVerifier::set_config`].
    fn on_cert_verifier_changed(&self);
}

/// `CertVerifier::Config`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Config {
    /// Enable online revocation checking via CRLs and OCSP for the certificate
    /// chain. Note that revocation checking is soft-fail.
    pub enable_rev_checking: bool,
    /// Enable online revocation checking via CRLs and OCSP for the certificate
    /// chain if the constructed chain terminates in a locally-installed,
    /// non-public trust anchor. A revocation error is a hard failure.
    pub require_rev_checking_local_anchors: bool,
}

/// `CertVerifier::Request`: a verification that is in progress. Dropping it
/// cancels the verification, as in C++.
pub trait Request: Send {}

/// `CertVerifier::VERIFY_DISABLE_NETWORK_FETCHES`: actively overrides the
/// configuration to disable dependent network fetches, to avoid re-entrancy.
pub const VERIFY_DISABLE_NETWORK_FETCHES: i32 = 1 << 0;
/// `CertVerifier::VERIFY_SXG_CT_REQUIREMENTS`: evaluates Certificate
/// Transparency as Signed Exchanges require.
pub const VERIFY_SXG_CT_REQUIREMENTS: i32 = 1 << 1;
/// `CertVerifier::VERIFY_FLAGS_LAST`.
pub const VERIFY_FLAGS_LAST: i32 = VERIFY_SXG_CT_REQUIREMENTS;

/// Appends `s` to `out` with a length prefix, so that the hash is injective.
/// The length is written in native byte order, as the C++ writes `uint64_t`.
fn push_length_prefixed(out: &mut Vec<u8>, s: &[u8]) {
    let len = u64::try_from(s.len()).unwrap_or(u64::MAX);
    out.extend_from_slice(&len.to_ne_bytes());
    out.extend_from_slice(s);
}

/// `CertVerifier::RequestParams`: the parameters to verify a certificate
/// against a hostname.
///
/// Two parameter sets are equal when their keys are equal. The key is a
/// SHA-256 over the certificate chain and the other fields, so comparisons do
/// not compare every field.
#[derive(Clone, Debug, Default)]
pub struct RequestParams {
    // `None` for the default constructor. The C++ dereferences a null
    // certificate in the other constructor, so that case cannot be passed.
    certificate: Option<Arc<dyn X509Certificate>>,
    hostname: String,
    flags: i32,
    ocsp_response: Vec<u8>,
    sct_list: Vec<u8>,
    // Used to optimize sorting and indexing comparisons.
    key: Vec<u8>,
}

impl RequestParams {
    /// `CertVerifier::RequestParams::RequestParams(certificate, hostname, flags,
    /// ocsp_response, sct_list)`.
    ///
    /// `digest` computes the SHA-256 of the key, which is the only hash that is
    /// used. The input is the same bytes as the C++ incremental update: each
    /// certificate buffer, the hostname, the flags as native `int`, the OCSP
    /// response and the SCT list, each with a native `uint64_t` length.
    pub fn new(
        digest: &dyn Digest,
        certificate: Arc<dyn X509Certificate>,
        hostname: &str,
        flags: i32,
        ocsp_response: &[u8],
        sct_list: &[u8],
    ) -> Self {
        let mut input = Vec::new();
        for cert_buffer in certificate.cert_buffers() {
            push_length_prefixed(&mut input, cert_buffer.bytes());
        }
        push_length_prefixed(&mut input, hostname.as_bytes());
        input.extend_from_slice(&flags.to_ne_bytes());
        push_length_prefixed(&mut input, ocsp_response);
        push_length_prefixed(&mut input, sct_list);
        let key = digest.hash(HashKind::Sha256, &input);
        Self {
            certificate: Some(certificate),
            hostname: hostname.to_owned(),
            flags,
            ocsp_response: ocsp_response.to_vec(),
            sct_list: sct_list.to_vec(),
            key,
        }
    }

    /// `RequestParams::certificate()`. `None` only for the default value.
    pub fn certificate(&self) -> Option<&Arc<dyn X509Certificate>> {
        self.certificate.as_ref()
    }

    /// `RequestParams::hostname()`. The canonical hostname, as `&str`.
    pub fn hostname(&self) -> &str {
        &self.hostname
    }

    /// `RequestParams::flags()`: a bitwise OR of the `VERIFY_*` flags.
    pub fn flags(&self) -> i32 {
        self.flags
    }

    /// `RequestParams::ocsp_response()`: the stapled OCSP response, if any.
    pub fn ocsp_response(&self) -> &[u8] {
        &self.ocsp_response
    }

    /// `RequestParams::sct_list()`: the SignedCertificateTimestampList, if any.
    pub fn sct_list(&self) -> &[u8] {
        &self.sct_list
    }
}

impl PartialEq for RequestParams {
    /// `RequestParams::operator==`: compares the keys.
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl Eq for RequestParams {}

impl PartialOrd for RequestParams {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for RequestParams {
    /// `RequestParams::operator<`, with the keys ordered as bytes. The C++
    /// `std::string` compares as unsigned characters, as `Vec<u8>` does.
    fn cmp(&self, other: &Self) -> Ordering {
        self.key.cmp(&other.key)
    }
}

/// The callback of [`CertVerifier::verify_2qwac_binding`]: it gets the verified
/// chain, or `None`.
pub type VerifiedCertCallback = Box<dyn FnOnce(Option<Arc<dyn X509Certificate>>) + Send>;

/// `CertVerifier`: verifies certificates. Its methods take `&self`, so that an
/// implementation can serve many requests at once and keep its state behind a
/// lock.
pub trait CertVerifier {
    /// `CertVerifyResult`, the output of [`CertVerifier::verify`]. That class is
    /// not in this crate, so each implementation names it.
    type VerifyResult;

    /// `CertVerifier::Verify`. Returns `OK` (0) or an error code. The result
    /// is always filled in. When it returns `ERR_IO_PENDING`, `callback` gets
    /// the result later, unless the request in `out_req` or the verifier is
    /// dropped first. An implementation may leave `out_req` unset when it
    /// completes synchronously.
    fn verify(
        &self,
        params: &RequestParams,
        verify_result: &mut Self::VerifyResult,
        callback: CompletionOnceCallback,
        out_req: &mut Option<Box<dyn Request>>,
        net_log: &NetLogWithSource<'_>,
    ) -> i32;

    /// `CertVerifier::Verify2QwacBinding`. On success `callback` gets the
    /// verified 2-QWAC chain. Otherwise it gets `None`. It may run after the
    /// verifier is dropped.
    fn verify_2qwac_binding(
        &self,
        binding: &str,
        hostname: &str,
        tls_cert: &Arc<dyn X509Certificate>,
        callback: VerifiedCertCallback,
        net_log: &NetLogWithSource<'_>,
    );

    /// `CertVerifier::SetConfig`. New verifications use `config`. Those in
    /// progress keep the old configuration. Only the owner of the verifier
    /// should call this.
    fn set_config(&self, config: &Config);

    /// `CertVerifier::AddObserver`. Implementations keep a weak reference, as
    /// C++ keeps a raw pointer that is removed before the observer dies.
    fn add_observer(&self, observer: &Arc<dyn Observer>);

    /// `CertVerifier::RemoveObserver`.
    fn remove_observer(&self, observer: &Arc<dyn Observer>);
}

/// `CertVerifierWithUpdatableProc`: a [`CertVerifier`] whose verification
/// procedure can be replaced while it runs.
pub trait CertVerifierWithUpdatableProc: CertVerifier {
    /// `CertNetFetcher`, which is not in this crate.
    type CertNetFetcher: ?Sized;
    /// `CertVerifyProc::ImplParams`, which is not in this crate.
    type ImplParams;
    /// `CertVerifyProc::InstanceParams`, which is not in this crate.
    type InstanceParams;

    /// `CertVerifierWithUpdatableProc::UpdateVerifyProcData`.
    fn update_verify_proc_data(
        &self,
        cert_net_fetcher: Arc<Self::CertNetFetcher>,
        impl_params: &Self::ImplParams,
        instance_params: &Self::InstanceParams,
    );
}

// `CertVerifier::CreateDefaultWithoutCaching` and `CertVerifier::CreateDefault`
// are not ported. They build `MultiThreadedCertVerifier`, `CachingCertVerifier`
// and `CoalescingCertVerifier`, and `CertVerifyProc` builtins, none of which is
// in this crate.

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::Time;
    use net_ssl_s1::x509_certificate::{CertPrincipal, CryptoBuffer, SignatureAlgorithm};

    #[derive(Debug)]
    struct FakeBuffer(Vec<u8>);

    impl CryptoBuffer for FakeBuffer {
        fn bytes(&self) -> &[u8] {
            &self.0
        }
    }

    /// A certificate that holds only its buffers. The comparison only reads
    /// the buffers.
    #[derive(Debug)]
    struct FakeCert {
        buffers: Vec<Arc<dyn CryptoBuffer>>,
        subject: CertPrincipal,
        issuer: CertPrincipal,
    }

    impl FakeCert {
        fn create(buffers: &[&[u8]]) -> Arc<dyn X509Certificate> {
            Arc::new(Self {
                buffers: buffers
                    .iter()
                    .map(|bytes| Arc::new(FakeBuffer(bytes.to_vec())) as Arc<dyn CryptoBuffer>)
                    .collect(),
                subject: CertPrincipal::default(),
                issuer: CertPrincipal::default(),
            })
        }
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
            true
        }
    }

    /// The hash is the input itself. The key is then the framed input, which
    /// is injective, so the comparisons behave as with SHA-256.
    #[derive(Debug)]
    struct IdentityDigest;

    impl Digest for IdentityDigest {
        fn hash(&self, _kind: HashKind, data: &[u8]) -> Vec<u8> {
            data.to_vec()
        }
        fn hmac(&self, _kind: HashKind, _key: &[u8], _data: &[u8]) -> Vec<u8> {
            Vec::new()
        }
        fn hkdf(
            &self,
            _kind: HashKind,
            _secret: &[u8],
            _salt: &[u8],
            _info: &[u8],
            _len: usize,
        ) -> Vec<u8> {
            Vec::new()
        }
    }

    fn params(
        cert: &Arc<dyn X509Certificate>,
        hostname: &str,
        flags: i32,
        ocsp: &[u8],
        sct: &[u8],
    ) -> RequestParams {
        RequestParams::new(&IdentityDigest, cert.clone(), hostname, flags, ocsp, sct)
    }

    #[test]
    fn request_params_comparators() {
        let ok_cert = FakeCert::create(&[b"ok"]);
        let expired_cert = FakeCert::create(&[b"expired"]);
        // A certificate that contains both a leaf and an intermediate.
        let combined_cert = FakeCert::create(&[b"ok", b"root"]);
        let none: &[u8] = &[];
        let tests = [
            (
                params(&ok_cert, "www.example.test", 0, none, none),
                params(&ok_cert, "www.example.test", 0, none, none),
                true,
            ),
            (
                params(&ok_cert, "www.example.test", 0, none, none),
                params(&expired_cert, "www.example.test", 0, none, none),
                false,
            ),
            (
                params(&ok_cert, "www.example.test", 0, none, none),
                params(&combined_cert, "www.example.test", 0, none, none),
                false,
            ),
            (
                params(&ok_cert, "www1.example.test", 0, none, none),
                params(&ok_cert, "www2.example.test", 0, none, none),
                false,
            ),
            (
                params(
                    &ok_cert,
                    "www.example.test",
                    VERIFY_DISABLE_NETWORK_FETCHES,
                    none,
                    none,
                ),
                params(&ok_cert, "www.example.test", 0, none, none),
                false,
            ),
            (
                params(&ok_cert, "www.example.test", 0, b"ocsp response", none),
                params(&ok_cert, "www.example.test", 0, none, none),
                false,
            ),
            (
                params(&ok_cert, "www.example.test", 0, none, b"sct list"),
                params(&ok_cert, "www.example.test", 0, none, none),
                false,
            ),
        ];
        for (key1, key2, equal) in &tests {
            // Each key is equal to itself and not less than itself.
            assert!(!(key1 < key1));
            assert!(!(key2 < key2));
            if *equal {
                assert!(key1 == key2);
                assert!(!(key1 < key2) && !(key2 < key1));
            } else {
                assert!(key1 != key2);
                assert!((key1 < key2) || (key2 < key1));
            }
        }
    }

    #[test]
    fn request_params_accessors_and_default() {
        let cert = FakeCert::create(&[b"ok"]);
        let p = params(
            &cert,
            "www.example.test",
            VERIFY_SXG_CT_REQUIREMENTS,
            b"o",
            b"s",
        );
        assert_eq!(p.hostname(), "www.example.test");
        assert_eq!(p.flags(), VERIFY_SXG_CT_REQUIREMENTS);
        assert_eq!(p.ocsp_response(), b"o");
        assert_eq!(p.sct_list(), b"s");
        assert!(p.certificate().is_some());
        let default = RequestParams::default();
        assert!(default.certificate().is_none());
        assert_eq!(default.hostname(), "");
        assert_eq!(default.flags(), 0);
        assert!(default.ocsp_response().is_empty());
        assert!(default.sct_list().is_empty());
    }

    #[test]
    fn verify_flags_values() {
        assert_eq!(VERIFY_DISABLE_NETWORK_FETCHES, 1);
        assert_eq!(VERIFY_SXG_CT_REQUIREMENTS, 2);
        assert_eq!(VERIFY_FLAGS_LAST, 2);
    }

    #[test]
    fn config_defaults_and_equality() {
        let config = Config::default();
        assert!(!config.enable_rev_checking);
        assert!(!config.require_rev_checking_local_anchors);
        let changed = Config {
            enable_rev_checking: true,
            ..Config::default()
        };
        assert_ne!(config, changed);
        assert_eq!(config, config.clone());
    }
}
