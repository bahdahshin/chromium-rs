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
