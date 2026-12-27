// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/internal/revocation_checker.{h,cc}`: checks the revocation
//! status of a validated certificate chain, with stapled OCSP, OCSP and CRLs
//! fetched over the network, and with a CRLSet.
//!
//! The BoringSSL `pki` code (certificate parsing, `CheckOCSP`, `CheckCRL`,
//! `CreateOCSPGetURL`, `ParseCrlDistributionPoints`, the error catalogue and
//! `VerifyCertificateChainDelegate`) is in no crate. It is taken through
//! [`ParsedCertificate`], [`ParsedDistributionPoint`], [`RevocationBackend`],
//! [`CertErrorSink`] and [`CertPathErrors`], which the caller supplies. All the
//! decisions of the revocation checker are made here.

use std::rc::Rc;

use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use crypto_s1::primitives::Primitives;
use crypto_s1::sha2::sha256_hash;
use net_base_s2::net_error_list::OK;
use net_cert_s2::cert_net_fetcher::{CertNetFetcher, DEFAULT};
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;

use crate::crl_set::{CrlSet, CrlSetResult};

/// `kMaxRevocationLeafUpdateAge`. Baseline Requirements 1.6.5, sections 4.9.7 and
/// 4.9.10 for subscriber certificates. It is 7 days, which is enough for CRLs and
/// OCSP, and matches Microsoft's policy.
pub fn max_revocation_leaf_update_age() -> TimeDelta {
    TimeDelta::from_days(7)
}

/// `kMaxRevocationIntermediateUpdateAge`. Baseline Requirements 1.6.5, sections
/// 4.9.7 and 4.9.10 for subordinate CA certificates. It is 366 days, for leap
/// years.
pub fn max_revocation_intermediate_update_age() -> TimeDelta {
    TimeDelta::from_days(366)
}

/// `RevocationPolicy`: how revocation is checked for a chain. The default values
/// give strict checking.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RevocationPolicy {
    /// If true, every certificate of the chain, except the trust anchors, must
    /// have valid, unexpired revocation information that proves it unrevoked.
    pub check_revocation: bool,
    /// If true, revocation checking may fetch OCSP and CRLs over the network.
    pub networking_allowed: bool,
    /// If true, CRLs are checked when there is no OCSP URL, or when the OCSP
    /// result is indeterminate.
    pub crl_allowed: bool,
    /// If true, a certificate without OCSP or CRL URLs is considered unrevoked.
    pub allow_missing_info: bool,
    /// If true, other failures to check (network errors, OCSP error statuses,
    /// unparseable responses) are considered a successful check.
    pub allow_unable_to_check: bool,
    /// If true, the Baseline Requirements limits on the age of revocation
    /// responses are enforced.
    pub enforce_baseline_requirements: bool,
}

impl Default for RevocationPolicy {
    fn default() -> Self {
        Self {
            check_revocation: true,
            networking_allowed: false,
            crl_allowed: true,
            allow_missing_info: false,
            allow_unable_to_check: false,
            enforce_baseline_requirements: true,
        }
    }
}

/// `bssl::OCSPRevocationStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OcspRevocationStatus {
    Revoked,
    Good,
    Unknown,
}

/// `bssl::CRLRevocationStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrlRevocationStatus {
    Revoked,
    Good,
    Unknown,
}

/// `bssl::OCSPVerifyResult`. `R` is the response status type, which the BoringSSL
/// code defines as `OCSPVerifyResult::ResponseStatus`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OcspVerifyResult<R> {
    pub response_status: R,
    pub revocation_status: OcspRevocationStatus,
}

impl<R: Default> Default for OcspVerifyResult<R> {
    fn default() -> Self {
        Self {
            response_status: R::default(),
            revocation_status: OcspRevocationStatus::Unknown,
        }
    }
}

/// The errors of the revocation checker, as `bssl::cert_errors` defines them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RevocationCertError {
    /// `kCertificateRevoked`.
    CertificateRevoked,
    /// `kNoRevocationMechanism`.
    NoRevocationMechanism,
    /// `kUnableToCheckRevocation`.
    UnableToCheckRevocation,
}

/// `bssl::CertErrors`: the errors of one certificate of a path.
pub trait CertErrorSink {
    /// `AddError`.
    fn add_error(&mut self, error: RevocationCertError);

    /// `ContainsAnyErrorWithSeverity(SEVERITY_HIGH)`.
    fn contains_high_severity_error(&self) -> bool;
}

/// `bssl::CertPathErrors`: the errors of each certificate of a path.
pub trait CertPathErrors {
    /// `GetErrorsForCert(index)`.
    fn errors_for_cert(&mut self, index: usize) -> &mut dyn CertErrorSink;
}

/// `bssl::VerifyCertificateChainDelegate`. The revocation checker only passes it
/// on to the BoringSSL code, which checks the signature algorithms through it.
pub trait VerifyCertificateChainDelegate {}

/// `bssl::ParsedCertificate`: the parts of a parsed certificate that the revocation
/// checker reads.
pub trait ParsedCertificate {
    /// `tbs().spki_tlv`: the DER of the SubjectPublicKeyInfo.
    fn spki_tlv(&self) -> &[u8];
    /// `tbs().subject_tlv`: the DER of the subject name.
    fn subject_tlv(&self) -> &[u8];
    /// `tbs().serial_number`: the DER of the serial number.
    fn serial_number(&self) -> &[u8];
    /// `has_authority_info_access()`.
    fn has_authority_info_access(&self) -> bool;
    /// `ocsp_uris()`: the OCSP URIs of the Authority Information Access extension.
    fn ocsp_uris(&self) -> Vec<String>;
    /// The CRL distribution points, from `GetExtension` and
    /// `ParseCrlDistributionPoints`. `None` if the extension is absent or cannot be
    /// parsed.
    fn crl_distribution_points(&self) -> Option<Vec<Box<dyn ParsedDistributionPoint>>>;
}

/// `bssl::ParsedDistributionPoint`.
pub trait ParsedDistributionPoint {
    /// `crl_issuer` is set. These are indirect CRLs, which are skipped.
    fn has_crl_issuer(&self) -> bool;
    /// `reasons` is set. These CRLs cover only some reasons, and are skipped.
    fn has_reasons(&self) -> bool;
    /// The URIs of `distribution_point_fullname`. `None` if there is no full name.
    fn fullname_uris(&self) -> Option<Vec<String>>;
}

/// The inputs of `CheckCRL` that describe the chain and the CRL, apart from the
/// CRL bytes and the delegate.
pub struct CrlCheck<'a> {
    /// The chain, from the leaf to the trust anchor.
    pub certs: &'a [Rc<dyn ParsedCertificate>],
    /// The index in `certs` of the certificate whose revocation is checked.
    pub target_cert_index: usize,
    /// The distribution point that the CRL was fetched from.
    pub distribution_point: &'a dyn ParsedDistributionPoint,
    /// The verification time, as `time_t`.
    pub time_now: i64,
    /// The largest allowed age of the CRL, if the Baseline Requirements apply.
    pub max_age_seconds: Option<i64>,
}

/// The BoringSSL `pki` functions that the revocation checker calls. `R` is the
/// OCSP response status type.
pub trait RevocationBackend<R> {
    /// `CreateOCSPGetURL(cert, issuer, ocsp_uri)`. `None` if BoringSSL fails or the
    /// request is too large to base64-encode.
    fn create_ocsp_get_url(
        &self,
        cert: &dyn ParsedCertificate,
        issuer: Option<&dyn ParsedCertificate>,
        ocsp_uri: &str,
    ) -> Option<String>;

    /// `CheckOCSP(response, cert, issuer, time, max_age_seconds, delegate,
    /// &response_details)`. Returns the status and the response details.
    fn check_ocsp(
        &self,
        response: &[u8],
        cert: &dyn ParsedCertificate,
        issuer: Option<&dyn ParsedCertificate>,
        time_now: i64,
        max_age_seconds: Option<i64>,
        delegate: &dyn VerifyCertificateChainDelegate,
    ) -> (OcspRevocationStatus, R);

    /// `CheckCRL(crl, certs, target_cert_index, distribution_point, time,
    /// max_age_seconds, delegate)`.
    fn check_crl(
        &self,
        crl: &[u8],
        check: &CrlCheck<'_>,
        delegate: &dyn VerifyCertificateChainDelegate,
    ) -> CrlRevocationStatus;
}

/// What the revocation checker needs besides the chain and the policy: the
/// services that `CheckCertRevocation` takes from its callers.
pub struct RevocationEnv<'a, R, D: UrlFunctions> {
    /// The BoringSSL functions.
    pub backend: &'a dyn RevocationBackend<R>,
    /// Parses the URLs of the certificates, `GURL`.
    pub url_functions: &'a D,
    /// Fetches OCSP and CRLs. May be `None`, which fails the checks that need it.
    pub net_fetcher: Option<&'a dyn CertNetFetcher>,
    /// Passed on to the BoringSSL functions.
    pub delegate: &'a dyn VerifyCertificateChainDelegate,
    /// `base::TimeTicks::Now()`, for the deadline.
    pub clock: &'a dyn Clock,
    /// Limits the online checks. A null deadline means none. It is not a hard
    /// limit: one fetch may take longer.
    pub deadline: TimeTicks,
    /// `current_time`: the time at which the chain is checked.
    pub current_time: Time,
}

/// The target of one [`check_cert_revocation`] call.
struct CertTarget<'a> {
    index: usize,
    stapled_ocsp_response: &'a [u8],
    max_age_seconds: Option<i64>,
}

/// `MarkCertificateRevoked`.
fn mark_certificate_revoked(errors: &mut dyn CertErrorSink) {
    // Open in C++: a parameter that says which mechanism revoked the certificate
    // (CRLSet, OCSP, stapled OCSP, ...) is not added here.
    errors.add_error(RevocationCertError::CertificateRevoked);
}

/// Returns the URL if it is valid and uses the http scheme. The http scheme is
/// required, since https could make a circular dependency.
fn http_url<D: UrlFunctions>(url_functions: &D, text: &str) -> Option<GURL> {
    let url = GURL::from_bytes(url_functions, text.as_bytes());
    if !url.is_valid() || !url.scheme_is(b"http") {
        return None;
    }
    Some(url)
}

/// `CheckCertRevocation`. Checks the revocation status of the certificate at
/// `target.index` in `certs`. Returns false if the check failed, and adds the
/// errors to `cert_errors`.
///
/// The open items that C++ marks in its comments (saving stapled OCSP responses,
/// making the verification time an input) are not part of the behaviour here.
fn check_cert_revocation<R, D: UrlFunctions>(
    certs: &[Rc<dyn ParsedCertificate>],
    target: CertTarget<'_>,
    policy: &RevocationPolicy,
    env: &RevocationEnv<'_, R, D>,
    cert_errors: &mut dyn CertErrorSink,
    stapled_ocsp_verify_result: Option<&mut OcspVerifyResult<R>>,
) -> bool {
    let Some(cert) = certs.get(target.index) else {
        // The caller passes an index into `certs`, so this does not happen.
        debug_assert!(false, "target index is out of range");
        return false;
    };
    let cert: &dyn ParsedCertificate = cert.as_ref();
    let issuer_rc = certs.get(target.index + 1);
    let issuer: Option<&dyn ParsedCertificate> = issuer_rc.map(|issuer| issuer.as_ref());

    let time_now = env.current_time.to_time_t();
    let delegate = env.delegate;

    // Check using stapled OCSP, if it is available.
    if !target.stapled_ocsp_response.is_empty() && issuer.is_some() {
        let (ocsp_status, response_details) = env.backend.check_ocsp(
            target.stapled_ocsp_response,
            cert,
            issuer,
            time_now,
            target.max_age_seconds,
            delegate,
        );
        if let Some(result) = stapled_ocsp_verify_result {
            result.response_status = response_details;
            result.revocation_status = ocsp_status;
        }

        match ocsp_status {
            OcspRevocationStatus::Revoked => {
                mark_certificate_revoked(cert_errors);
                return false;
            }
            OcspRevocationStatus::Good => return true,
            // Open in C++: if the OCSP response was invalid, keep looking or fail?
            OcspRevocationStatus::Unknown => {}
        }
    }

    if !policy.check_revocation {
        // Open in C++: the CRL and OCSP caches are not checked here.
        return true;
    }

    let mut found_revocation_info = false;

    // Check OCSP.
    if cert.has_authority_info_access() {
        // Try each of the OCSP URIs.
        for ocsp_uri in cert.ocsp_uris() {
            // Only http:// URLs are considered, see `http_url`.
            let Some(_parsed_ocsp_url) = http_url(env.url_functions, &ocsp_uri) else {
                continue;
            };

            found_revocation_info = true;

            // The deadline is checked after `found_revocation_info` is set, so that
            // no misleading kNoRevocationMechanism error is reported.
            if !env.deadline.is_null() && env.clock.now_ticks() > env.deadline {
                break;
            }

            if !policy.networking_allowed {
                continue;
            }

            let Some(net_fetcher) = env.net_fetcher else {
                // C++ logs an error here: there was no `net_fetcher`.
                continue;
            };

            // Open in C++: the work is duplicated if there are several URLs to try, and
            // POST is not used instead of GET for requests over 255 bytes.
            let Some(get_url_str) = env.backend.create_ocsp_get_url(cert, issuer, &ocsp_uri) else {
                // An unexpected failure in BoringSSL, or the input was too large to
                // base64-encode.
                continue;
            };
            let get_url = GURL::from_bytes(env.url_functions, get_url_str.as_bytes());
            if !get_url.is_valid() {
                // Invalid URL.
                continue;
            }

            // Fetch it over the network.
            let mut net_ocsp_request = net_fetcher.fetch_ocsp(&get_url, DEFAULT, DEFAULT);
            let (net_error, ocsp_response_bytes) = net_ocsp_request.wait_for_result();
            if net_error != OK {
                continue;
            }

            let (ocsp_status, _response_details) = env.backend.check_ocsp(
                &ocsp_response_bytes,
                cert,
                issuer,
                time_now,
                target.max_age_seconds,
                delegate,
            );
            match ocsp_status {
                OcspRevocationStatus::Revoked => {
                    mark_certificate_revoked(cert_errors);
                    return false;
                }
                OcspRevocationStatus::Good => return true,
                OcspRevocationStatus::Unknown => {}
            }
        }
    }

    // Check CRLs.
    if policy.crl_allowed {
        if let Some(distribution_points) = cert.crl_distribution_points() {
            for distribution_point in &distribution_points {
                // Indirect CRLs (CRLissuer differs from the certificate issuer) are
                // optional in RFC 5280's profile, so they are ignored.
                if distribution_point.has_crl_issuer() {
                    continue;
                }

                // A CRL with only some reasons does not cover the certificate. RFC
                // 5280 requires a distribution point that covers all reasons.
                if distribution_point.has_reasons() {
                    continue;
                }

                // Only a distribution point with a full name of URIs is supported.
                let Some(crl_uris) = distribution_point.fullname_uris() else {
                    continue;
                };

                for crl_uri in &crl_uris {
                    // Only http:// URLs are considered, see `http_url`.
                    let Some(parsed_crl_url) = http_url(env.url_functions, crl_uri) else {
                        continue;
                    };

                    found_revocation_info = true;

                    // The deadline is checked after `found_revocation_info` is set,
                    // as above.
                    if !env.deadline.is_null() && env.clock.now_ticks() > env.deadline {
                        break;
                    }

                    if !policy.networking_allowed {
                        continue;
                    }

                    let Some(net_fetcher) = env.net_fetcher else {
                        // C++ logs an error here: there was no `net_fetcher`.
                        continue;
                    };

                    // A CRL that is cached is not refetched, and there is no separate
                    // CRL cache: the CRL server must send good HTTP cache headers.
                    let mut net_crl_request =
                        net_fetcher.fetch_crl(&parsed_crl_url, DEFAULT, DEFAULT);
                    let (net_error, crl_response_bytes) = net_crl_request.wait_for_result();
                    if net_error != OK {
                        continue;
                    }

                    let crl_status = env.backend.check_crl(
                        &crl_response_bytes,
                        &CrlCheck {
                            certs,
                            target_cert_index: target.index,
                            distribution_point: distribution_point.as_ref(),
                            time_now,
                            max_age_seconds: target.max_age_seconds,
                        },
                        delegate,
                    );
                    match crl_status {
                        CrlRevocationStatus::Revoked => {
                            mark_certificate_revoked(cert_errors);
                            return false;
                        }
                        CrlRevocationStatus::Good => return true,
                        CrlRevocationStatus::Unknown => {}
                    }
                }
            }
        }
    }

    // Reaching here means that revocation checking was inconclusive. Decide whether
    // a failure to complete it is an error.

    if !found_revocation_info {
        if policy.allow_missing_info {
            // The certificate lacks any recognized revocation mechanism, and the
            // policy permits that.
            return true;
        }
        // The certificate lacks any recognized revocation mechanism, and the policy
        // forbids that.
        cert_errors.add_error(RevocationCertError::NoRevocationMechanism);
        return false;
    }

    // In soft-fail mode other failures are permitted.
    // Open in C++: no warning is added to `cert_errors` for the failure.
    if policy.allow_unable_to_check {
        return true;
    }

    // Otherwise the policy does not allow the revocation check to fail.
    cert_errors.add_error(RevocationCertError::UnableToCheckRevocation);
    false
}

/// `CheckValidatedChainRevocation`. Checks the revocation of every certificate of
/// `certs`, a chain that has been validated according to RFC 5280 section 6.1, in
/// order from the leaf to the trust anchor. The errors are added to `errors`.
///
/// Trust anchors skip the checks, as the last certificate of the chain. The checks
/// go from the root towards the leaf. The first failure ends them.
///
/// `stapled_leaf_ocsp_response` is the stapled OCSP response of the leaf. If
/// `stapled_ocsp_verify_result` is given, it is set to the result of checking the
/// leaf against that response.
pub fn check_validated_chain_revocation<R: Default, D: UrlFunctions>(
    certs: &[Rc<dyn ParsedCertificate>],
    policy: &RevocationPolicy,
    env: &RevocationEnv<'_, R, D>,
    stapled_leaf_ocsp_response: &[u8],
    errors: &mut dyn CertPathErrors,
    mut stapled_ocsp_verify_result: Option<&mut OcspVerifyResult<R>>,
) {
    if let Some(result) = stapled_ocsp_verify_result.as_deref_mut() {
        *result = OcspVerifyResult::default();
    }

    // Check each certificate, from the root towards the leaf.
    for reverse_i in 0..certs.len() {
        let i = certs.len() - reverse_i - 1;

        // The trust anchors skip the revocation checks. The only ways to revoke a
        // trust anchor are the CRLSet and the built-in SPKI block list.
        if reverse_i == 0 {
            continue;
        }

        // Stapled OCSP is only given for the leaf.
        let stapled_ocsp: &[u8] = if i == 0 {
            stapled_leaf_ocsp_response
        } else {
            &[]
        };

        let max_age_seconds = if policy.enforce_baseline_requirements {
            let max_age = if i == 0 {
                max_revocation_leaf_update_age()
            } else {
                max_revocation_intermediate_update_age()
            };
            Some(max_age.in_secs())
        } else {
            None
        };

        // Check whether the revocation status of this certificate satisfies the
        // policy.
        let cert_ok = check_cert_revocation(
            certs,
            CertTarget {
                index: i,
                stapled_ocsp_response: stapled_ocsp,
                max_age_seconds,
            },
            policy,
            env,
            errors.errors_for_cert(i),
            if i == 0 {
                stapled_ocsp_verify_result.as_deref_mut()
            } else {
                None
            },
        );

        if !cert_ok {
            // If any certificate fails the revocation checks, the chain is revoked, and
            // the remaining certificates are not checked.
            debug_assert!(errors.errors_for_cert(i).contains_high_severity_error());
            break;
        }
    }
}

/// `CheckChainRevocationUsingCRLSet`. Checks the chain against the CRLSet. The
/// checks go from the root towards the leaf, and the root is checked too. The
/// revoked certificate gets an error in `errors`.
///
/// Returns:
/// - `Revoked` if any certificate of the chain is revoked.
/// - `Good` if the leaf is covered by the CRLSet and is known to be good, and no
///   intermediate is revoked. An expired set never gives `Good`.
/// - `Unknown` if no certificate is known to be revoked, and the leaf is not known
///   to be good.
pub fn check_chain_revocation_using_crl_set(
    crl_set: &CrlSet,
    certs: &[Rc<dyn ParsedCertificate>],
    errors: &mut dyn CertPathErrors,
    primitives: &dyn Primitives,
    clock: &dyn Clock,
) -> CrlSetResult {
    // Iterate from the root certificate towards the leaf. The root certificate is
    // also checked for revocation by the CRLSet.
    let mut issuer_spki_hash = [0u8; 32];
    for (reverse_i, cert) in certs.iter().rev().enumerate() {
        let i = certs.len() - reverse_i - 1;
        let cert: &dyn ParsedCertificate = cert.as_ref();

        // True if `cert` is the root of the chain.
        let is_root = reverse_i == 0;
        // True if `cert` is the leaf certificate of the chain.
        let is_target = i == 0;

        // Check for revocation with the SPKI of the certificate.
        let spki_hash = sha256_hash(primitives, cert.spki_tlv());
        let mut result = crl_set.check_spki(&spki_hash);

        // Check for revocation with the subject of the certificate.
        if result != CrlSetResult::Revoked {
            result = crl_set.check_subject(primitives, cert.subject_tlv(), &spki_hash);
        }

        // Check for revocation with the serial number and the SPKI of the issuer.
        if result != CrlSetResult::Revoked && !is_root {
            result = crl_set.check_serial(cert.serial_number(), &issuer_spki_hash);
        }

        // Prepare for the next certificate.
        issuer_spki_hash = spki_hash;

        match result {
            CrlSetResult::Revoked => {
                mark_certificate_revoked(errors.errors_for_cert(i));
                return CrlSetResult::Revoked;
            }
            // The subordinate certificate is considered next.
            CrlSetResult::Unknown => {}
            CrlSetResult::Good => {
                if is_target && !crl_set.is_expired(clock) {
                    // The target is covered by the CRLSet and is known to be good, so
                    // the whole chain is valid, even if the revocation status of the
                    // intermediates was unknown.
                    //
                    // Only the leaf is considered for coverage. Some intermediates
                    // have CRLs without revocations after filtering, and those CRLs
                    // are removed from the CRLSet when it is generated.
                    return CrlSetResult::Good;
                }
            }
        }
    }

    // No certificate is revoked, and the target is not known to be good.
    CrlSetResult::Unknown
}
