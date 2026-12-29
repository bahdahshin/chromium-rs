// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/ignore_errors_cert_verifier.{h,cc}`.
//!
//! The C++ hashes the certificates with `crypto::hash::Sha256`, which is
//! global. Here the object takes the `Primitives` of the crypto crate when it
//! is made, and uses them for the hashes.

use std::rc::Rc;

use chromium_base::command_line::CommandLine;
use chromium_mojom::services::network::public::mojom::ocsp_verify_result::{
    OCSPRevocationStatus, OCSPVerifyResultResponseStatus,
};
use crypto_s1::hash::sha256;
use crypto_s1::primitives::Primitives;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_cert_s1::cert_verifier::{CertVerifier, Config, Observer, RequestParams};
use net_cert_s2::asn1_util::extract_spki_from_der_cert;
use net_cert_s2::cert_verify_result::CertVerifyResult;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use services_network_s20::spki_hash_set::{create_spki_hash_set, SPKIHashSet};
use services_network_s8::public::cpp::network_switches::IGNORE_CERTIFICATE_ERRORS_SPKI_LIST;
use std::sync::Arc;

/// `net::OK`.
const OK: i32 = 0;

/// The verifier that the C++ `net::CertVerifier` pointer stands for.
pub type BoxedCertVerifier = Box<dyn CertVerifier<VerifyResult = CertVerifyResult>>;

/// `network::IgnoreErrorsCertVerifier`.
pub struct IgnoreErrorsCertVerifier {
    /// `verifier_`.
    verifier: BoxedCertVerifier,
    /// `allowlist_`: the SPKI hashes whose errors are ignored.
    allowlist: SPKIHashSet,
    /// The hash implementation.
    primitives: Rc<dyn Primitives>,
}

/// `IgnoreErrorsCertVerifier::MaybeWrapCertVerifier`. Returns `verifier`
/// unchanged when `user_data_dir_switch` is set and the command line does not
/// have that switch, or when the SPKI list switch is missing. Otherwise wraps
/// it, with the allowlist of the switch.
pub fn maybe_wrap_cert_verifier(
    command_line: &CommandLine,
    user_data_dir_switch: Option<&str>,
    verifier: BoxedCertVerifier,
    primitives: Rc<dyn Primitives>,
) -> BoxedCertVerifier {
    if (user_data_dir_switch.is_some_and(|name| !command_line.has_switch(name)))
        || !command_line.has_switch(IGNORE_CERTIFICATE_ERRORS_SPKI_LIST)
    {
        return verifier;
    }
    // `SplitString(..., ",", TRIM_WHITESPACE, SPLIT_WANT_ALL)`: empty pieces are kept.
    let spki_list: Vec<String> = command_line
        .switch_value(IGNORE_CERTIFICATE_ERRORS_SPKI_LIST)
        .split(',')
        .map(|piece| chromium_base::strings::trim_ascii_whitespace(piece).to_string())
        .collect();
    Box::new(IgnoreErrorsCertVerifier::new(
        verifier,
        create_spki_hash_set(&spki_list),
        primitives,
    ))
}

impl IgnoreErrorsCertVerifier {
    /// `IgnoreErrorsCertVerifier(verifier, allowlist)`.
    pub fn new(
        verifier: BoxedCertVerifier,
        allowlist: SPKIHashSet,
        primitives: Rc<dyn Primitives>,
    ) -> Self {
        Self {
            verifier,
            allowlist,
            primitives,
        }
    }

    /// `SetAllowlistForTesting`.
    pub fn set_allowlist_for_testing(&mut self, allowlist: SPKIHashSet) {
        self.allowlist = allowlist;
    }
}

impl CertVerifier for IgnoreErrorsCertVerifier {
    type VerifyResult = CertVerifyResult;

    /// `Verify`: returns OK without checking when a certificate of the chain
    /// is on the allowlist. Otherwise calls the wrapped verifier.
    fn verify(
        &self,
        params: &RequestParams,
        verify_result: &mut CertVerifyResult,
        callback: CompletionOnceCallback,
        out_req: &mut Option<Box<dyn net_cert_s1::cert_verifier::Request>>,
        net_log: &NetLogWithSource<'_>,
    ) -> i32 {
        let mut public_key_hashes = Vec::new();
        if let Some(certificate) = params.certificate() {
            for buffer in certificate.cert_buffers() {
                if let Some(cert_spki) = extract_spki_from_der_cert(buffer.bytes()) {
                    public_key_hashes.push(sha256(self.primitives.as_ref(), cert_spki));
                }
            }
        }

        // Intersect SPKI hashes from the chain with the allowlist.
        let ignore_errors = public_key_hashes
            .iter()
            .any(|spki| self.allowlist.contains(spki));
        if ignore_errors {
            verify_result.reset();
            verify_result.verified_cert = params.certificate().cloned();
            verify_result.public_key_hashes = public_key_hashes;
            if !params.ocsp_response().is_empty() {
                verify_result.ocsp_result.response_status =
                    OCSPVerifyResultResponseStatus::kProvided;
                verify_result.ocsp_result.revocation_status = OCSPRevocationStatus::kGood;
            }
            return OK;
        }
        self.verifier
            .verify(params, verify_result, callback, out_req, net_log)
    }

    /// `Verify2QwacBinding`: passed to the wrapped verifier.
    fn verify_2qwac_binding(
        &self,
        binding: &str,
        hostname: &str,
        tls_cert: &Arc<dyn net_ssl_s1::x509_certificate::X509Certificate>,
        callback: net_cert_s1::cert_verifier::VerifiedCertCallback,
        net_log: &NetLogWithSource<'_>,
    ) {
        self.verifier
            .verify_2qwac_binding(binding, hostname, tls_cert, callback, net_log);
    }

    /// `SetConfig`: passed to the wrapped verifier.
    fn set_config(&self, config: &Config) {
        self.verifier.set_config(config);
    }

    /// `AddObserver`: passed to the wrapped verifier.
    fn add_observer(&self, observer: &Arc<dyn Observer>) {
        self.verifier.add_observer(observer);
    }

    /// `RemoveObserver`: passed to the wrapped verifier.
    fn remove_observer(&self, observer: &Arc<dyn Observer>) {
        self.verifier.remove_observer(observer);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;
    use std::sync::Arc;

    use chromium_base::command_line::CommandLine;
    use chromium_base::strings::{base64_decode, base64_encode};
    use crypto_s1::reference::ReferencePrimitives;
    use net_base_s2::net_error_list::{
        ERR_CERTIFICATE_TRANSPARENCY_REQUIRED, ERR_CERT_AUTHORITY_INVALID,
        ERR_CERT_COMMON_NAME_INVALID, ERR_CERT_DATE_INVALID, ERR_CERT_INVALID,
        ERR_CERT_KNOWN_INTERCEPTION_BLOCKED, ERR_CERT_NAME_CONSTRAINT_VIOLATION,
        ERR_CERT_NON_UNIQUE_NAME, ERR_CERT_NO_REVOCATION_MECHANISM, ERR_CERT_REVOKED,
        ERR_CERT_UNABLE_TO_CHECK_REVOCATION, ERR_CERT_VALIDITY_TOO_LONG, ERR_CERT_WEAK_KEY,
        ERR_CERT_WEAK_SIGNATURE_ALGORITHM, ERR_SSL_PINNED_KEY_NOT_IN_CERT_CHAIN, OK,
    };
    use net_cert_s2::cert_status_flags::{
        CertStatus, CERT_STATUS_AUTHORITY_INVALID, CERT_STATUS_CERTIFICATE_TRANSPARENCY_REQUIRED,
        CERT_STATUS_COMMON_NAME_INVALID, CERT_STATUS_DATE_INVALID, CERT_STATUS_INVALID,
        CERT_STATUS_KNOWN_INTERCEPTION_BLOCKED, CERT_STATUS_NAME_CONSTRAINT_VIOLATION,
        CERT_STATUS_NON_UNIQUE_NAME, CERT_STATUS_NO_REVOCATION_MECHANISM,
        CERT_STATUS_PINNED_KEY_MISSING, CERT_STATUS_REVOKED,
        CERT_STATUS_UNABLE_TO_CHECK_REVOCATION, CERT_STATUS_VALIDITY_TOO_LONG,
        CERT_STATUS_WEAK_KEY, CERT_STATUS_WEAK_SIGNATURE_ALGORITHM,
    };
    use net_extras_s1::net_log_with_source::NetLogWithSource;
    use net_log_s1::net_log_source_type::NetLogSourceType;
    use net_ssl_s1::x509_certificate::{CertPrincipal, CryptoBuffer, X509Certificate};
    use services_network_s20::spki_hash_set::{create_spki_hash_set, SPKIHashSet};
    use services_network_s8::public::cpp::network_switches::IGNORE_CERTIFICATE_ERRORS_SPKI_LIST;
    use third_party_api::crypto::{Digest, HashKind};

    use net_cert_s1::cert_verifier::{
        CertVerifier, Config, Observer, RequestParams, VerifiedCertCallback,
    };
    use net_cert_s2::asn1_util::extract_spki_from_der_cert;
    use net_cert_s2::cert_verify_result::CertVerifyResult;

    use super::*;

    /// `net/data/ssl/certificates/ok_cert.pem`: its one certificate. The private key
    /// block of that file is not used by these tests, so it is left out.
    const OK_CERT_PEM: &str = r#"-----BEGIN CERTIFICATE-----
MIIDzzCCAregAwIBAgIRAK9kR/vDHU5m5LMjLXXQ+CEwDQYJKoZIhvcNAQELBQAw
YzELMAkGA1UEBhMCVVMxEzARBgNVBAgMCkNhbGlmb3JuaWExFjAUBgNVBAcMDU1v
dW50YWluIFZpZXcxEDAOBgNVBAoMB1Rlc3QgQ0ExFTATBgNVBAMMDFRlc3QgUm9v
dCBDQTAeFw0yNjEwMTIyMTU4NTdaFw0yODEwMTEyMTU4NTdaMGAxCzAJBgNVBAYT
AlVTMRMwEQYDVQQIDApDYWxpZm9ybmlhMRYwFAYDVQQHDA1Nb3VudGFpbiBWaWV3
MRAwDgYDVQQKDAdUZXN0IENBMRIwEAYDVQQDDAkxMjcuMC4wLjEwggEiMA0GCSqG
SIb3DQEBAQUAA4IBDwAwggEKAoIBAQDgU/TzmMEUMwLIpG3+qir3lD2mbwDfO95M
n6PqB9Ss5VsN0azg7fnFmB01LeWzSZcUhUQP3EzSZwiIAaXYp+uT0Wqh91HnhH5S
Kn28bw7Y27amPt7c9aRolkQRhQLtRxLfuGBxlXtih2h6RFYJ1bTI8fbJRpKLaOiD
1dWGcSPDgB6/bAHH0qS8QG3g48AuMHi9rd0lZtP1BwdW187icsUlfQzhp28AqNqr
S1RDCWSktlI4L7fMAd0cAycDR7/f5jew7RjcUQvUdSLfUHs86zc5HJtvCHunBayM
Q/fx2lEGs4JFPsiBc56wpc92lq+BLKwBKkpYSx2+/x+Fwife8XgLAgMBAAGjgYAw
fjAMBgNVHRMBAf8EAjAAMB0GA1UdDgQWBBTi4KRzlZvpbv3OKcRvB4ELlr1HujAf
BgNVHSMEGDAWgBSbJguKmKm7HbkfHOMaQDPtjheIqzAdBgNVHSUEFjAUBggrBgEF
BQcDAQYIKwYBBQUHAwIwDwYDVR0RBAgwBocEfwAAATANBgkqhkiG9w0BAQsFAAOC
AQEAPZGqdeIvBIivTn3A0EHtnuTX91Ij8XMzDv+TAycUT/daQ7FLVPXsdnDQEy/I
ruOX/qINGEolC7rnyBlvXcxcFLQs2sZB0u3LJLKiqOoYcoY++U4KuLtapYp9TYS6
VW9CyW0O10uDad2j6yTX1pKh8LW2Dj3LOuML2MOlR5iLLEmSDKX6iDNZJZ1JlpGE
31T79ESfU6eqC43/1E6JFLbq5rvfQmCYGSIICPL7NYERe89ss6ImDwZiX6Ci91+/
p3YzC+5t/ZkTWSn5HFBpY/tcsbZ7fTRL/Nf3D67qNgVohQniCuiGuduD1hstFw38
ocJp8ZpPrP5mXzuGzxLT/gl0DQ==
-----END CERTIFICATE-----
"#;

    /// `net/data/ssl/certificates/x509_verify_results.chain.pem`: the leaf, its
    /// intermediate CA and the root CA.
    const CHAIN_PEM: &str = r#"-----BEGIN CERTIFICATE-----
MIID1jCCAr6gAwIBAgIQDVGFUZcYO1arsiCZNTYUejANBgkqhkiG9w0BAQsFADBr
MQswCQYDVQQGEwJVUzETMBEGA1UECAwKQ2FsaWZvcm5pYTEWMBQGA1UEBwwNTW91
bnRhaW4gVmlldzEQMA4GA1UECgwHVGVzdCBDQTEdMBsGA1UEAwwUVGVzdCBJbnRl
cm1lZGlhdGUgQ0EwHhcNMjYxMDEyMjE1ODU3WhcNMjgxMDExMjE1ODU3WjBgMQsw
CQYDVQQGEwJVUzETMBEGA1UECAwKQ2FsaWZvcm5pYTEWMBQGA1UEBwwNTW91bnRh
aW4gVmlldzEQMA4GA1UECgwHVGVzdCBDQTESMBAGA1UEAwwJMTI3LjAuMC4xMIIB
IjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEA4FP085jBFDMCyKRt/qoq95Q9
pm8A3zveTJ+j6gfUrOVbDdGs4O35xZgdNS3ls0mXFIVED9xM0mcIiAGl2Kfrk9Fq
ofdR54R+Uip9vG8O2Nu2pj7e3PWkaJZEEYUC7UcS37hgcZV7YodoekRWCdW0yPH2
yUaSi2jog9XVhnEjw4Aev2wBx9KkvEBt4OPALjB4va3dJWbT9QcHVtfO4nLFJX0M
4advAKjaq0tUQwlkpLZSOC+3zAHdHAMnA0e/3+Y3sO0Y3FEL1HUi31B7POs3ORyb
bwh7pwWsjEP38dpRBrOCRT7IgXOesKXPdpavgSysASpKWEsdvv8fhcIn3vF4CwID
AQABo4GAMH4wDAYDVR0TAQH/BAIwADAdBgNVHQ4EFgQU4uCkc5Wb6W79zinEbweB
C5a9R7owHwYDVR0jBBgwFoAUF1xF89CsHBBMi0NEIMTdk8XFGTswHQYDVR0lBBYw
FAYIKwYBBQUHAwEGCCsGAQUFBwMCMA8GA1UdEQQIMAaHBH8AAAEwDQYJKoZIhvcN
AQELBQADggEBAJLNRgASdpwneB7jDEOFSUpexCSy6LhguTlMqgeMYJkkjhnmsE1c
i/A0ra18ph5L+f9I3/u2L1B/C9afEf50Dgzn0lOLA++Lawafa1OHwgvsSiaOD+iL
jPwoefDBIArQc7UG/saEE+NYas2sw7FMBogB+WEjMEArlJWG6dhcu8wxSHsTZ/5j
9wYdCqwQ294L9lWgQp+IsNkzm+t1QFp5TyOdesP4Qn+cqZW8XuZ9GjiWx77UWgFr
l/SwTpnQTzVNcXot9PLsnzj1Q9tHl12rihQKuIWUTNWdTS5JWgQp8JXyYjPqq5Kf
GJ8xf3srkHjY2YQqWgmwDHRJFHhHwWnYmb0=
-----END CERTIFICATE-----
-----BEGIN CERTIFICATE-----
MIIDvDCCAqSgAwIBAgIRAK9kR/vDHU5m5LMjLXXQ+B8wDQYJKoZIhvcNAQELBQAw
YzELMAkGA1UEBhMCVVMxEzARBgNVBAgMCkNhbGlmb3JuaWExFjAUBgNVBAcMDU1v
dW50YWluIFZpZXcxEDAOBgNVBAoMB1Rlc3QgQ0ExFTATBgNVBAMMDFRlc3QgUm9v
dCBDQTAeFw0yNjEwMTIyMTU4NTZaFw0zNjEwMDkyMTU4NTZaMGsxCzAJBgNVBAYT
AlVTMRMwEQYDVQQIDApDYWxpZm9ybmlhMRYwFAYDVQQHDA1Nb3VudGFpbiBWaWV3
MRAwDgYDVQQKDAdUZXN0IENBMR0wGwYDVQQDDBRUZXN0IEludGVybWVkaWF0ZSBD
QTCCASIwDQYJKoZIhvcNAQEBBQADggEPADCCAQoCggEBAJ3pveQ9Si/7wvnmIipC
FUYcjI9HTOnFV5UfZnCTIvCUw7u1W++kb8jHiZV1ugw2v05rqTVHCEOeKWriw/sD
tx+24VFr7XsZx/nOO9xl6WbHg5TE0U7u7WRLgfEa6lpkGBtqTpPQE2yQYMrSTrck
FviyCFidjaczRRU0ga0tLZxg7/krmP55040sSNsSkfQu+r/1JsGCBYDdTKhwv6e8
EDR3OdtHBA/tRLJlRiIgiFkoD8cMorSRpaKqygWfiptuo8vUpOgkdZ0ggSJbX3c+
yfEeruuKM4wnWx6+bSEbQnKV454TA3WnWNS+aBL+Y45LEXo056Nr3XOuPhma7JGL
c68CAwEAAaNjMGEwDwYDVR0TAQH/BAUwAwEB/zAdBgNVHQ4EFgQUF1xF89CsHBBM
i0NEIMTdk8XFGTswDgYDVR0PAQH/BAQDAgEGMB8GA1UdIwQYMBaAFJsmC4qYqbsd
uR8c4xpAM+2OF4irMA0GCSqGSIb3DQEBCwUAA4IBAQCtMJbxL7AFJc5QftvWzA+k
E2ww0UCxBIiFiIGUu8S7kkAFledzp4lnEwsMc+/KRUD4L7++f1Sn6KeMrAKKndN5
IpMCHvZrKZcXTmeJeOPlVgcJxCHG6FqywGGA9AYgRSaGTI2E7tai/4HVRKrpqUoO
0sRgzcbBSnfnjWT6RCif2oukaU2aBDOWLn8f5wNc80c/oc9Zo7Uj/ItTHqDpfo1D
038J8kHGqLXoy0+ZHqoVoIDQpRxBC3k4PRtLuj1rqbDDLLDD+uQFioD5BgXKtNGm
WDRjiCZEi21Ck8/JsQAfSO2xwF8QaHizWxGAAvu1T0Qh1dw5xGiTF0OTsQ8zP1eu
-----END CERTIFICATE-----
-----BEGIN CERTIFICATE-----
MIIDljCCAn6gAwIBAgIUR5dccPXuZMt7xmusiIsfrV7oQLowDQYJKoZIhvcNAQEL
BQAwYzELMAkGA1UEBhMCVVMxEzARBgNVBAgMCkNhbGlmb3JuaWExFjAUBgNVBAcM
DU1vdW50YWluIFZpZXcxEDAOBgNVBAoMB1Rlc3QgQ0ExFTATBgNVBAMMDFRlc3Qg
Um9vdCBDQTAeFw0yNjEwMTIyMTU4NTZaFw0zNjEwMDkyMTU4NTZaMGMxCzAJBgNV
BAYTAlVTMRMwEQYDVQQIDApDYWxpZm9ybmlhMRYwFAYDVQQHDA1Nb3VudGFpbiBW
aWV3MRAwDgYDVQQKDAdUZXN0IENBMRUwEwYDVQQDDAxUZXN0IFJvb3QgQ0EwggEi
MA0GCSqGSIb3DQEBAQUAA4IBDwAwggEKAoIBAQDGgR+Sc7ZYhdmNrLcg/ce/QLLq
+uULUgGPmsHreoDB84mkPtUbYcy1z4CxGtu7JeAYv5JpJlDN5z//DTy0HxQSq2c3
3gcDbBJ0gjasw9TTZJ+R7Vv2qXqknJjoZWyU4ctVc674HVCweOV0/7E3LMsZPaSM
53ZOhlw/37PtRSNPVJszxoleEx3dfVmlBzQohicf+p5TTyq2Qq03EmL1cja2AhJA
RP7HnpWJQ1FetG7HZ4BYQ77MByi9Wf8cTI2QQvTP/VQAT0hyK+FnPIQXaJW/ygd7
34adVuMy43CHt/g69+NuZRR8u3a3F/FCjG8qNGQQNRSMhfZXv/NcVZ2tAxDzAgMB
AAGjQjBAMA8GA1UdEwEB/wQFMAMBAf8wHQYDVR0OBBYEFJsmC4qYqbsduR8c4xpA
M+2OF4irMA4GA1UdDwEB/wQEAwIBBjANBgkqhkiG9w0BAQsFAAOCAQEAJQJahIPt
Gb7JqyNol0qKKbU3LKWMBX/N59IrJ+H5bi/nQWbLcBDHqSm26rrGnZ8wW5ZZWpS1
jUle1wLXn5Do4TZhhN7nBqG2qvw3PUuahaZ5X31NOcAJAr210Z09AoJm1dcUSSAI
ZelVi+qUJFoes52g8DjWWLyZSnMhZPHEcMbii77vltxiKode4McErZvS9aykSpyS
PYJTKtJd8EqfKBp/OBzXadp5QypAvhwHoXqN5jyG11rNFfJL/QlNNoOrJyiwaNpO
Z902wghIzTyHb62LX0638TBtWCa8k/xij43VoeVv8ctp5DPB5uKynYDzQZYDWAsz
GNzJlIpmZZFD+w==
-----END CERTIFICATE-----
"#;

    /// The switch that `kTestUserDataDirSwitch` names in the C++ test.
    const TEST_USER_DATA_DIR_SWITCH: &str = "test-user-data-dir";

    /// `MakeAllowlist`: the SPKI hash of the intermediate CA (the second certificate of
    /// the chain file), one invalid entry, and two entries that match nothing.
    fn make_allowlist() -> Vec<String> {
        let certs = certificates_in(CHAIN_PEM);
        let cert_spki = extract_spki_from_der_cert(&certs[1]).expect("the chain has an SPKI");
        let hash = crypto_s1::hash::sha256(&ReferencePrimitives, cert_spki);
        vec![
            "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=".to_owned(),
            "foobar".to_owned(),
            base64_encode(&hash),
            "BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB=".to_owned(),
        ]
    }

    /// The `CERTIFICATE` blocks of a PEM text, in order, as DER bytes. Other blocks are
    /// skipped, as `FORMAT_AUTO` does for the certificate lists of the C++ test.
    fn certificates_in(pem: &str) -> Vec<Vec<u8>> {
        let mut certs = Vec::new();
        let mut body: Option<String> = None;
        for line in pem.lines() {
            match line.trim() {
                "-----BEGIN CERTIFICATE-----" => body = Some(String::new()),
                "-----END CERTIFICATE-----" => {
                    if let Some(text) = body.take() {
                        certs.push(base64_decode(&text).expect("the PEM body is base64"));
                    }
                }
                other => {
                    if let Some(text) = body.as_mut() {
                        text.push_str(other);
                    }
                }
            }
        }
        certs
    }

    /// A certificate with its DER buffers, as the verifier reads them. The
    /// accessors that the verifier does not read return fixed values.
    #[derive(Debug)]
    struct TestBuffer(Vec<u8>);

    impl CryptoBuffer for TestBuffer {
        fn bytes(&self) -> &[u8] {
            &self.0
        }
    }

    #[derive(Debug)]
    struct TestCertificate {
        buffers: Vec<Arc<dyn CryptoBuffer>>,
        name: CertPrincipal,
    }

    impl X509Certificate for TestCertificate {
        fn serial_number(&self) -> &[u8] {
            &[]
        }
        fn subject(&self) -> &CertPrincipal {
            &self.name
        }
        fn issuer(&self) -> &CertPrincipal {
            &self.name
        }
        fn valid_start(&self) -> chromium_base::time::Time {
            chromium_base::time::Time::default()
        }
        fn valid_expiry(&self) -> chromium_base::time::Time {
            chromium_base::time::Time::default()
        }
        fn signature_algorithm(&self) -> Option<net_ssl_s1::x509_certificate::SignatureAlgorithm> {
            None
        }
        fn set_valid_start_for_testing(&mut self, _time: chromium_base::time::Time) {}
        fn set_valid_expiry_for_testing(&mut self, _time: chromium_base::time::Time) {}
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
            false
        }
    }

    fn test_certificate(certs: &[Vec<u8>]) -> Arc<dyn X509Certificate> {
        let buffers = certs
            .iter()
            .map(|der| Arc::new(TestBuffer(der.clone())) as Arc<dyn CryptoBuffer>)
            .collect();
        Arc::new(TestCertificate {
            buffers,
            name: CertPrincipal::default(),
        })
    }

    /// `GetNonAllowlistedTestCert`: `ImportCertFromFile(ok_cert.pem)`, which keeps
    /// only the first certificate of the file and no intermediates.
    fn get_non_allowlisted_test_cert() -> Arc<dyn X509Certificate> {
        let certs = certificates_in(OK_CERT_PEM);
        assert!(!certs.is_empty(), "ok_cert.pem has a certificate");
        test_certificate(&certs[..1])
    }

    /// `GetAllowlistedTestCert`: `CreateCertificateChainFromFile` of the chain file.
    fn get_allowlisted_test_cert() -> Arc<dyn X509Certificate> {
        let certs = certificates_in(CHAIN_PEM);
        let cert = test_certificate(&certs);
        assert_eq!(cert.intermediate_buffers().len(), 2);
        cert
    }

    /// `MapNetErrorToCertStatus` of `net/cert/mock_cert_verifier.cc`.
    fn map_net_error_to_cert_status(error: i32) -> CertStatus {
        match error {
            ERR_CERT_COMMON_NAME_INVALID => CERT_STATUS_COMMON_NAME_INVALID,
            ERR_CERT_DATE_INVALID => CERT_STATUS_DATE_INVALID,
            ERR_CERT_AUTHORITY_INVALID => CERT_STATUS_AUTHORITY_INVALID,
            ERR_CERT_NO_REVOCATION_MECHANISM => CERT_STATUS_NO_REVOCATION_MECHANISM,
            ERR_CERT_UNABLE_TO_CHECK_REVOCATION => CERT_STATUS_UNABLE_TO_CHECK_REVOCATION,
            ERR_CERTIFICATE_TRANSPARENCY_REQUIRED => CERT_STATUS_CERTIFICATE_TRANSPARENCY_REQUIRED,
            ERR_CERT_REVOKED => CERT_STATUS_REVOKED,
            ERR_CERT_INVALID => CERT_STATUS_INVALID,
            ERR_CERT_WEAK_SIGNATURE_ALGORITHM => CERT_STATUS_WEAK_SIGNATURE_ALGORITHM,
            ERR_CERT_NON_UNIQUE_NAME => CERT_STATUS_NON_UNIQUE_NAME,
            ERR_CERT_WEAK_KEY => CERT_STATUS_WEAK_KEY,
            ERR_SSL_PINNED_KEY_NOT_IN_CERT_CHAIN => CERT_STATUS_PINNED_KEY_MISSING,
            ERR_CERT_NAME_CONSTRAINT_VIOLATION => CERT_STATUS_NAME_CONSTRAINT_VIOLATION,
            ERR_CERT_VALIDITY_TOO_LONG => CERT_STATUS_VALIDITY_TOO_LONG,
            ERR_CERT_KNOWN_INTERCEPTION_BLOCKED => {
                CERT_STATUS_KNOWN_INTERCEPTION_BLOCKED | CERT_STATUS_REVOKED
            }
            _ => 0,
        }
    }

    /// `net::MockCertVerifier`: every call returns the default result, with no rules.
    /// The default is shared with the test, as the C++ test keeps a raw pointer to the
    /// mock. The mock keeps no observers, and `verify_2qwac_binding` gives `None`.
    struct MockCertVerifier {
        default_result: Rc<Cell<i32>>,
    }

    impl CertVerifier for MockCertVerifier {
        type VerifyResult = CertVerifyResult;

        fn verify(
            &self,
            params: &RequestParams,
            verify_result: &mut CertVerifyResult,
            _callback: net_base_s3::completion_once_callback::CompletionOnceCallback,
            _out_req: &mut Option<Box<dyn net_cert_s1::cert_verifier::Request>>,
            _net_log: &NetLogWithSource<'_>,
        ) -> i32 {
            let rv = self.default_result.get();
            verify_result.verified_cert = params.certificate().cloned();
            verify_result.cert_status = map_net_error_to_cert_status(rv);
            rv
        }

        fn verify_2qwac_binding(
            &self,
            _binding: &str,
            _hostname: &str,
            _tls_cert: &Arc<dyn X509Certificate>,
            callback: VerifiedCertCallback,
            _net_log: &NetLogWithSource<'_>,
        ) {
            callback(None);
        }

        fn set_config(&self, _config: &Config) {}

        fn add_observer(&self, _observer: &Arc<dyn Observer>) {}

        fn remove_observer(&self, _observer: &Arc<dyn Observer>) {}
    }

    /// The digest of the request parameters, from the reference primitives. The
    /// tests use it only for SHA-256 and the hash of the certificates.
    struct TestDigest;

    fn reference_kind(kind: HashKind) -> crypto_s1::hash::HashKind {
        match kind {
            HashKind::Sha256 => crypto_s1::hash::HashKind::Sha256,
            HashKind::Sha384 => crypto_s1::hash::HashKind::Sha384,
            HashKind::Sha512 => crypto_s1::hash::HashKind::Sha512,
            HashKind::Sha1 => panic!("SHA-1 is not used by these tests"),
        }
    }

    impl Digest for TestDigest {
        fn hash(&self, kind: HashKind, data: &[u8]) -> Vec<u8> {
            crypto_s1::hash::hash(&ReferencePrimitives, reference_kind(kind), data)
        }

        fn hmac(&self, kind: HashKind, key: &[u8], data: &[u8]) -> Vec<u8> {
            let kind = reference_kind(kind);
            let mut mac = vec![0; crypto_s1::hash::digest_size_for_hash_kind(kind)];
            crypto_s1::hmac::sign(&ReferencePrimitives, kind, key, data, &mut mac);
            mac
        }

        fn hkdf(
            &self,
            kind: HashKind,
            secret: &[u8],
            salt: &[u8],
            info: &[u8],
            len: usize,
        ) -> Vec<u8> {
            let mut out = vec![0; len];
            crypto_s1::kdf::hkdf(
                &ReferencePrimitives,
                reference_kind(kind),
                secret,
                salt,
                info,
                &mut out,
            );
            out
        }
    }

    /// `IgnoreErrorsCertVerifierTest`: the wrapped mock, and the verifier with the
    /// allowlist of `SetUp`.
    struct Fixture {
        mock_default: Rc<Cell<i32>>,
        verifier: IgnoreErrorsCertVerifier,
    }

    impl Fixture {
        fn new() -> Self {
            let mock_default = Rc::new(Cell::new(ERR_CERT_INVALID));
            let mock = MockCertVerifier {
                default_result: Rc::clone(&mock_default),
            };
            let mut verifier = IgnoreErrorsCertVerifier::new(
                Box::new(mock),
                SPKIHashSet::new(),
                Rc::new(ReferencePrimitives),
            );
            verifier.set_allowlist_for_testing(create_spki_hash_set(&make_allowlist()));
            Self {
                mock_default,
                verifier,
            }
        }
    }

    /// `MakeRequestParams`, then `Verify` with a callback that is not used, since the
    /// mock completes at once. Returns the result of `Verify`.
    fn verify_cert(
        verifier: &dyn CertVerifier<VerifyResult = CertVerifyResult>,
        cert: Arc<dyn X509Certificate>,
    ) -> i32 {
        let params = RequestParams::new(&TestDigest, cert, "example.com", 0, &[], &[]);
        let mut verify_result = CertVerifyResult::default();
        let mut request = None;
        let net_log = NetLogWithSource::make(None, NetLogSourceType::None);
        verifier.verify(
            &params,
            &mut verify_result,
            Box::new(|_rv| {}),
            &mut request,
            &net_log,
        )
    }

    #[test]
    fn test_no_match_cert_ok() {
        let fixture = Fixture::new();
        fixture.mock_default.set(OK);
        let test_cert = get_non_allowlisted_test_cert();
        assert_eq!(verify_cert(&fixture.verifier, test_cert), OK);
    }

    #[test]
    fn test_no_match_cert_error() {
        let fixture = Fixture::new();
        let test_cert = get_non_allowlisted_test_cert();
        assert_eq!(verify_cert(&fixture.verifier, test_cert), ERR_CERT_INVALID);
    }

    #[test]
    fn test_match() {
        let fixture = Fixture::new();
        let test_cert = get_allowlisted_test_cert();
        assert_eq!(verify_cert(&fixture.verifier, test_cert), OK);
    }

    /// The verifier of `IgnoreCertificateErrorsSPKIListFlagTest`, made with the
    /// command line of its constructor. The mock's default is `ERR_CERT_INVALID`.
    fn spki_list_flag_verifier(
        with_user_data_dir_switch: bool,
    ) -> Box<dyn CertVerifier<VerifyResult = CertVerifyResult>> {
        let mut command_line = CommandLine::from_argv(["program"]);
        if with_user_data_dir_switch {
            command_line.append_switch(TEST_USER_DATA_DIR_SWITCH, "/foo/bar/baz");
        }
        command_line.append_switch(
            IGNORE_CERTIFICATE_ERRORS_SPKI_LIST,
            &make_allowlist().join(","),
        );
        let mock = MockCertVerifier {
            default_result: Rc::new(Cell::new(ERR_CERT_INVALID)),
        };
        maybe_wrap_cert_verifier(
            &command_line,
            Some(TEST_USER_DATA_DIR_SWITCH),
            Box::new(mock),
            Rc::new(ReferencePrimitives),
        )
    }

    /// `TestUserDataDirSwitchRequired/1`: with `--user-data-dir` and the SPKI list,
    /// the allowlisted chain is accepted.
    #[test]
    fn test_user_data_dir_switch_required_present() {
        let verifier = spki_list_flag_verifier(true);
        let test_cert = get_allowlisted_test_cert();
        assert_eq!(verify_cert(verifier.as_ref(), test_cert), OK);
    }

    /// `TestUserDataDirSwitchRequired/0`: without `--user-data-dir`, the verifier is
    /// the mock, and the chain is rejected.
    #[test]
    fn test_user_data_dir_switch_required_absent() {
        let verifier = spki_list_flag_verifier(false);
        let test_cert = get_allowlisted_test_cert();
        assert_eq!(verify_cert(verifier.as_ref(), test_cert), ERR_CERT_INVALID);
    }
}
