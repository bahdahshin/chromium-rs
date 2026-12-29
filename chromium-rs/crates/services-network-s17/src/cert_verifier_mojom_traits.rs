// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/cert_verifier/cert_verifier_mojom_traits.{h,cc}`.
//!
//! `RequestParams` holds a certificate. Reading it needs the code that parses a
//! DER chain into an `X509Certificate`, which is the X509 typemap of the C++
//! Mojo traits and is not in this crate. The caller gives it as
//! [`CertificateChainParser`]. The key of the request is computed with a
//! [`Digest`], which the caller also gives.
//!
//! The C++ `CertVerifierConfig` has no parser, so its traits are complete.

use std::sync::Arc;

use chromium_mojom::services::network::public::mojom::cert_verifier_service::{
    CertVerifierConfig as WireConfig, RequestParams as WireRequestParams,
};
use chromium_mojom::services::network::public::mojom::x509_certificate::X509Certificate as WireCertificate;
use net_cert_s1::cert_verifier::{Config, RequestParams};
use net_ssl_s1::x509_certificate::X509Certificate;
use third_party_api::crypto::Digest;

/// Parses a DER certificate chain, the certificate first, into an
/// `X509Certificate`. `None` where the C++ `CreateFromDERCertChain` returns null.
pub trait CertificateChainParser {
    /// Parses `cert` and `intermediates`, in that order.
    fn create_from_der_cert_chain(
        &self,
        cert: &[u8],
        intermediates: &[Vec<u8>],
    ) -> Option<Arc<dyn X509Certificate>>;
}

/// `StructTraits<cert_verifier::mojom::RequestParamsDataView, ...>`: the getters
/// and `Read` for the request parameters.
///
/// The certificate is written as its buffers: the first buffer is the
/// certificate and the others are the intermediates. Returns `None` when the
/// request has no certificate, since a Mojo message cannot hold a null
/// certificate.
pub fn request_params_to_mojom(params: &RequestParams) -> Option<WireRequestParams> {
    let certificate = params.certificate()?;
    let buffers = certificate.cert_buffers();
    let (cert, intermediates) = buffers.split_first()?;
    Some(WireRequestParams {
        certificate: WireCertificate {
            cert: cert.bytes().to_vec(),
            intermediates: intermediates.iter().map(|b| b.bytes().to_vec()).collect(),
        },
        hostname: params.hostname().to_string(),
        flags: params.flags(),
        ocsp_response: params.ocsp_response().to_vec(),
        sct_list: params.sct_list().to_vec(),
    })
}

/// `StructTraits<RequestParamsDataView, ...>::Read`. `None` when the
/// certificate cannot be parsed, as the C++ `Read` returns false.
pub fn request_params_from_mojom(
    data: WireRequestParams,
    parser: &dyn CertificateChainParser,
    digest: &dyn Digest,
) -> Option<RequestParams> {
    let certificate = parser
        .create_from_der_cert_chain(&data.certificate.cert, &data.certificate.intermediates)?;
    Some(RequestParams::new(
        digest,
        certificate,
        &data.hostname,
        data.flags,
        &data.ocsp_response,
        &data.sct_list,
    ))
}

/// `StructTraits<CertVerifierConfigDataView, net::CertVerifier::Config>`: the
/// getters.
pub fn config_to_mojom(config: &Config) -> WireConfig {
    WireConfig {
        enable_rev_checking: config.enable_rev_checking,
        require_rev_checking_local_anchors: config.require_rev_checking_local_anchors,
    }
}

/// `StructTraits<CertVerifierConfigDataView, ...>::Read`. It cannot fail.
pub fn config_from_mojom(data: WireConfig) -> Config {
    Config {
        enable_rev_checking: data.enable_rev_checking,
        require_rev_checking_local_anchors: data.require_rev_checking_local_anchors,
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::strings::base64_decode;
    use chromium_base::time::Time;
    use net_cert_s1::cert_verifier::VERIFY_DISABLE_NETWORK_FETCHES;
    use net_ssl_s1::x509_certificate::{CertPrincipal, CryptoBuffer, SignatureAlgorithm};
    use third_party_api::crypto::HashKind;

    use super::*;

    /// The body of `net/data/ssl/certificates/ok_cert.pem`, the certificate of
    /// the C++ test. Its base64 is decoded here, since the PEM parser is not in
    /// any slice.
    const OK_CERT_PEM_BODY: &str = "\
        MIIDzzCCAregAwIBAgIRAK9kR/vDHU5m5LMjLXXQ+CEwDQYJKoZIhvcNAQELBQAw\
        YzELMAkGA1UEBhMCVVMxEzARBgNVBAgMCkNhbGlmb3JuaWExFjAUBgNVBAcMDU1v\
        dW50YWluIFZpZXcxEDAOBgNVBAoMB1Rlc3QgQ0ExFTATBgNVBAMMDFRlc3QgUm9v\
        dCBDQTAeFw0yNjEwMTIyMTU4NTdaFw0yODEwMTEyMTU4NTdaMGAxCzAJBgNVBAYT\
        AlVTMRMwEQYDVQQIDApDYWxpZm9ybmlhMRYwFAYDVQQHDA1Nb3VudGFpbiBWaWV3\
        MRAwDgYDVQQKDAdUZXN0IENBMRIwEAYDVQQDDAkxMjcuMC4wLjEwggEiMA0GCSqG\
        SIb3DQEBAQUAA4IBDwAwggEKAoIBAQDgU/TzmMEUMwLIpG3+qir3lD2mbwDfO95M\
        n6PqB9Ss5VsN0azg7fnFmB01LeWzSZcUhUQP3EzSZwiIAaXYp+uT0Wqh91HnhH5S\
        Kn28bw7Y27amPt7c9aRolkQRhQLtRxLfuGBxlXtih2h6RFYJ1bTI8fbJRpKLaOiD\
        1dWGcSPDgB6/bAHH0qS8QG3g48AuMHi9rd0lZtP1BwdW187icsUlfQzhp28AqNqr\
        S1RDCWSktlI4L7fMAd0cAycDR7/f5jew7RjcUQvUdSLfUHs86zc5HJtvCHunBayM\
        Q/fx2lEGs4JFPsiBc56wpc92lq+BLKwBKkpYSx2+/x+Fwife8XgLAgMBAAGjgYAw\
        fjAMBgNVHRMBAf8EAjAAMB0GA1UdDgQWBBTi4KRzlZvpbv3OKcRvB4ELlr1HujAf\
        BgNVHSMEGDAWgBSbJguKmKm7HbkfHOMaQDPtjheIqzAdBgNVHSUEFjAUBggrBgEF\
        BQcDAQYIKwYBBQUHAwIwDwYDVR0RBAgwBocEfwAAATANBgkqhkiG9w0BAQsFAAOC\
        AQEAPZGqdeIvBIivTn3A0EHtnuTX91Ij8XMzDv+TAycUT/daQ7FLVPXsdnDQEy/I\
        ruOX/qINGEolC7rnyBlvXcxcFLQs2sZB0u3LJLKiqOoYcoY++U4KuLtapYp9TYS6\
        VW9CyW0O10uDad2j6yTX1pKh8LW2Dj3LOuML2MOlR5iLLEmSDKX6iDNZJZ1JlpGE\
        31T79ESfU6eqC43/1E6JFLbq5rvfQmCYGSIICPL7NYERe89ss6ImDwZiX6Ci91+/\
        p3YzC+5t/ZkTWSn5HFBpY/tcsbZ7fTRL/Nf3D67qNgVohQniCuiGuduD1hstFw38\
        ocJp8ZpPrP5mXzuGzxLT/gl0DQ==";

    /// The digest of the tests. The hash is the input itself. The key of the
    /// request is then the framed input, which is injective, so equal keys
    /// mean equal requests, as with SHA-256.
    #[derive(Debug)]
    struct IdentityDigest;

    impl Digest for IdentityDigest {
        fn hash(&self, _kind: HashKind, data: &[u8]) -> Vec<u8> {
            data.to_vec()
        }
        fn hmac(&self, _kind: HashKind, _key: &[u8], _data: &[u8]) -> Vec<u8> {
            panic!("the request parameters do not use HMAC")
        }
        fn hkdf(
            &self,
            _kind: HashKind,
            _secret: &[u8],
            _salt: &[u8],
            _info: &[u8],
            _len: usize,
        ) -> Vec<u8> {
            panic!("the request parameters do not use HKDF")
        }
    }

    /// A certificate buffer.
    #[derive(Debug)]
    struct Buffer(Vec<u8>);

    impl CryptoBuffer for Buffer {
        fn bytes(&self) -> &[u8] {
            &self.0
        }
    }

    /// A certificate with its buffers. The parser is faked, so the fields
    /// other than the buffers are empty.
    #[derive(Debug)]
    struct FakeCertificate {
        buffers: Vec<Arc<dyn CryptoBuffer>>,
        subject: CertPrincipal,
        issuer: CertPrincipal,
    }

    impl FakeCertificate {
        fn new(cert: &[u8], intermediates: &[Vec<u8>]) -> Self {
            let buffers = std::iter::once(cert)
                .chain(intermediates.iter().map(Vec::as_slice))
                .map(|bytes| Arc::new(Buffer(bytes.to_vec())) as Arc<dyn CryptoBuffer>)
                .collect();
            Self {
                buffers,
                subject: CertPrincipal::default(),
                issuer: CertPrincipal::default(),
            }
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

    /// Stands in for the X.509 parser: the DER bytes become the buffers of a
    /// [`FakeCertificate`], without any check of the certificate.
    struct FakeParser;

    impl CertificateChainParser for FakeParser {
        fn create_from_der_cert_chain(
            &self,
            cert: &[u8],
            intermediates: &[Vec<u8>],
        ) -> Option<Arc<dyn X509Certificate>> {
            Some(Arc::new(FakeCertificate::new(cert, intermediates)))
        }
    }

    /// `RequestParams` of the C++ test: the certificate of `ok_cert.pem`, and
    /// the other fields, which go through the mojom struct and back.
    #[test]
    fn request_params_round_trip() {
        let body: String = OK_CERT_PEM_BODY.split_whitespace().collect();
        let Some(cert_der) = base64_decode(&body) else {
            panic!("the test certificate is base64");
        };
        let certificate: Arc<dyn X509Certificate> = Arc::new(FakeCertificate::new(&cert_der, &[]));
        let params = RequestParams::new(
            &IdentityDigest,
            certificate,
            "www.example.com",
            VERIFY_DISABLE_NETWORK_FETCHES,
            b"i_am_an_ocsp_response",
            b"and_i_am_an_sct_list!",
        );

        let Some(wire) = request_params_to_mojom(&params) else {
            panic!("the request has a certificate");
        };
        let Some(out) = request_params_from_mojom(wire, &FakeParser, &IdentityDigest) else {
            panic!("the certificate parses");
        };

        assert_eq!(params, out);
        assert_eq!(out.hostname(), "www.example.com");
        assert_eq!(out.flags(), VERIFY_DISABLE_NETWORK_FETCHES);
        assert_eq!(out.ocsp_response(), b"i_am_an_ocsp_response");
        assert_eq!(out.sct_list(), b"and_i_am_an_sct_list!");
        assert_eq!(
            out.certificate()
                .map(|certificate| certificate.cert_buffers().len()),
            Some(1)
        );
        let Some(out_certificate) = out.certificate() else {
            panic!("the request keeps its certificate");
        };
        assert_eq!(out_certificate.cert_buffer().bytes(), cert_der.as_slice());
    }

    #[test]
    fn config_round_trip_default() {
        let config = Config::default();
        assert_eq!(config_from_mojom(config_to_mojom(&config)), config);
    }

    #[test]
    fn config_round_trip_true() {
        let config = Config {
            enable_rev_checking: true,
            require_rev_checking_local_anchors: true,
        };
        assert_eq!(config_from_mojom(config_to_mojom(&config)), config);
    }
}
