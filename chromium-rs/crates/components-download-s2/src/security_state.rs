// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/security_state/core/security_state.{h,cc}`.
//!
//! The C++ reads the secure-origin allowlist from a global. Here the URL and
//! registry functions come in through [`TrustworthyDeps`], and the certificate
//! is a [`X509Certificate`] trait object, where the C++ holds a
//! `scoped_refptr<net::X509Certificate>`.

use std::sync::Arc;

use net_base_s1::url_util::is_localhost;
use net_base_s6::is_potentially_trustworthy::{is_url_potentially_trustworthy, TrustworthyDeps};
use net_cert_s2::cert_status_flags::{
    is_cert_status_error, CertStatus, CERT_STATUS_SHA1_SIGNATURE_PRESENT,
};
use net_ssl_s1::x509_certificate::X509Certificate;
use url_4::url_constants::{BLOB_SCHEME, DATA_SCHEME};
use url_s2::gurl::GURL;

/// `security_state::SecurityLevel`. The values of the deprecated levels
/// (`HTTP_SHOW_WARNING`, `EV_SECURE`, `SECURE_WITH_POLICY_INSTALLED_CERT`) are
/// not used, and are left out. The discriminants are the C++ values.
///
/// These values are persisted to logs. Entries should not be renumbered and
/// numeric values should never be reused.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum SecurityLevel {
    /// Neutral; neither positively secure nor insecure.
    #[default]
    None = 0,
    /// HTTPS (non-EV) with valid cert.
    Secure = 3,
    /// Attempted HTTPS and failed, page not authenticated, active insecure
    /// content, malware, phishing, or another serious issue.
    Dangerous = 5,
    /// Pages deemed insecure, where a warning indicator is shown.
    Warning = 6,
    /// `SECURITY_LEVEL_COUNT`. Not a level of any page.
    SecurityLevelCount = 7,
}

/// `security_state::ContentStatus`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ContentStatus {
    #[default]
    Unknown = 0,
    None = 1,
    Displayed = 2,
    Ran = 3,
    DisplayedAndRan = 4,
}

/// `security_state::MaliciousContentStatus`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum MaliciousContentStatus {
    #[default]
    None = 0,
    Malware = 1,
    UnwantedSoftware = 2,
    SocialEngineering = 3,
    SavedPasswordReuse = 4,
    SignedInSyncPasswordReuse = 5,
    SignedInNonSyncPasswordReuse = 6,
    EnterprisePasswordReuse = 7,
    Billing = 8,
    ManagedPolicyWarn = 9,
    ManagedPolicyBlock = 10,
    WarnableSuspiciousSite = 11,
}

/// `security_state::SafetyTipStatus`. The values are persisted to logs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum SafetyTipStatus {
    /// Safety tip status is not applicable, e.g. there is no current navigation.
    #[default]
    Unknown = 0,
    /// The current page did not trigger any Safety Tip.
    None = 1,
    /// The current page triggered a Safety Tip because it had a lookalike URL.
    Lookalike = 3,
    /// The current page had a lookalike URL, but a Safety Tip was not shown
    /// since it had been previously ignored by the user.
    LookalikeIgnored = 6,
}

impl SafetyTipStatus {
    /// `kMaxValue`.
    pub const MAX_VALUE: SafetyTipStatus = SafetyTipStatus::LookalikeIgnored;
}

/// `security_state::SafetyTipInfo`: the last safety tip shown in the UI.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SafetyTipInfo {
    pub status: SafetyTipStatus,
    /// The URL the safety tip suggested ("Did you mean?"). Only filled in for
    /// lookalike matches.
    pub safe_url: GURL,
}

/// `security_state::VisibleSecurityState`, the input of [`get_security_level`].
///
/// The default value is the C++ default constructor.
#[derive(Clone, Debug, Default)]
pub struct VisibleSecurityState {
    pub url: GURL,
    pub malicious_content_status: MaliciousContentStatus,
    /// What type of Safety Tip (if any) triggered on the page. It is set even
    /// if the Safety Tip UI was not shown, so that metrics do not depend on it.
    pub safety_tip_info: SafetyTipInfo,

    // CONNECTION SECURITY FIELDS
    /// Whether the connection security fields are initialized.
    pub connection_info_initialized: bool,
    /// The certificate of the connection, if any.
    pub certificate: Option<Arc<dyn X509Certificate>>,
    pub two_qwac: Option<Arc<dyn X509Certificate>>,
    pub cert_status: CertStatus,
    pub connection_status: i32,
    /// The ID of the (EC)DH group used by the key exchange. Zero if unknown or
    /// not applicable.
    pub key_exchange_group: u16,
    /// The signature algorithm used by the peer in the TLS handshake, or zero
    /// if unknown or not applicable.
    pub peer_signature_algorithm: u16,
    /// The page displayed passive mixed content.
    pub displayed_mixed_content: bool,
    /// The secure page contained a form with a nonsecure target.
    pub contained_mixed_form: bool,
    /// The page ran active mixed content.
    pub ran_mixed_content: bool,
    /// The page displayed passive subresources with certificate errors.
    pub displayed_content_with_cert_errors: bool,
    /// The page ran active subresources with certificate errors.
    pub ran_content_with_cert_errors: bool,
    /// PKP was bypassed due to a local trust anchor.
    pub pkp_bypassed: bool,
    /// The page was an error page.
    pub is_error_page: bool,
    /// The page is a view-source page.
    pub is_view_source: bool,
    /// The page is a devtools page.
    pub is_devtools: bool,
    /// The page is a reader mode page.
    pub is_reader_mode: bool,
    /// Mixed forms are treated as secure from the visible security state
    /// perspective, for example when another warning is shown for them.
    pub should_treat_displayed_mixed_forms_as_secure: bool,
    /// The page was the result of an HTTPS-Only Mode upgrade.
    pub is_https_only_mode_upgraded: bool,
}

/// `kDisplayedInsecureContentLevel`.
pub const DISPLAYED_INSECURE_CONTENT_LEVEL: SecurityLevel = SecurityLevel::None;
/// `kDisplayedInsecureContentWarningLevel`.
pub const DISPLAYED_INSECURE_CONTENT_WARNING_LEVEL: SecurityLevel = SecurityLevel::Warning;
/// `kRanInsecureContentLevel`.
pub const RAN_INSECURE_CONTENT_LEVEL: SecurityLevel = SecurityLevel::Dangerous;

/// `security_state::GetSecurityLevel`: the level of the current page.
///
/// `deps` supplies the URL and registry functions of the trustworthiness check
/// (`network::IsUrlPotentiallyTrustworthy`).
pub fn get_security_level<D: TrustworthyDeps>(
    deps: &D,
    visible_security_state: &VisibleSecurityState,
) -> SecurityLevel {
    let state = visible_security_state;

    // Override the connection security information if the website failed the
    // browser's malware checks.
    if state.malicious_content_status != MaliciousContentStatus::None {
        return SecurityLevel::Dangerous;
    }

    // An HTTPS-First Mode upgrade that did not succeed and shows the
    // HTTPS-First Mode interstitial is WARNING. This check comes before the
    // checks for `connection_info_initialized` and for certificate errors.
    if state.is_https_only_mode_upgraded && state.is_error_page {
        return SecurityLevel::Warning;
    }

    if !state.connection_info_initialized {
        return SecurityLevel::None;
    }

    // Major certificate errors are DANGEROUS.
    if has_major_certificate_error(state) {
        return SecurityLevel::Dangerous;
    }
    debug_assert!(!is_cert_status_error(state.cert_status));

    let url = &state.url;

    // data: URLs don't define a secure context, and are a vector for spoofing.
    if url.scheme_is(DATA_SCHEME.as_bytes()) {
        return SecurityLevel::Warning;
    }

    // DevTools pages are neutral: they are not confidently secure, but they
    // do not get the "Not secure" badge either.
    if state.is_devtools {
        return SecurityLevel::None;
    }

    // Active insecure subresources downgrade the level. This comes before the
    // handling of non-cryptographic schemes, since secure pages with those
    // schemes (e.g. about:blank) can still have mixed content.
    if state.ran_mixed_content || state.ran_content_with_cert_errors {
        return RAN_INSECURE_CONTENT_LEVEL;
    }

    // Requests to HTTP and to the remaining pseudo URLs (blob:, filesystem:).
    // filesystem: is a standard scheme, so it is not listed.
    let is_cryptographic_with_certificate =
        url.scheme_is_cryptographic() && state.certificate.is_some();
    if !is_cryptographic_with_certificate {
        if !state.is_error_page
            && !is_url_potentially_trustworthy(deps, url)
            && (url.is_standard() || url.scheme_is(BLOB_SCHEME.as_bytes()))
        {
            // Reader Mode pages show their own security state, and are neutral
            // even when the original URL was secure: the content was changed.
            if state.is_reader_mode {
                return SecurityLevel::None;
            }
            return SecurityLevel::Warning;
        }
        return SecurityLevel::None;
    }

    // SHA-1 is a certificate error in most cases, which returned DANGEROUS
    // above. If policy permitted SHA-1, the level is neutral.
    if is_sha1_in_chain(state) {
        return SecurityLevel::None;
    }

    // Active mixed content was handled above.
    debug_assert!(!state.ran_mixed_content);
    debug_assert!(!state.ran_content_with_cert_errors);

    if state.displayed_mixed_content {
        return DISPLAYED_INSECURE_CONTENT_WARNING_LEVEL;
    }

    if (state.contained_mixed_form && !state.should_treat_displayed_mixed_forms_as_secure)
        || state.displayed_content_with_cert_errors
    {
        return DISPLAYED_INSECURE_CONTENT_LEVEL;
    }

    if state.is_view_source {
        return SecurityLevel::None;
    }

    SecurityLevel::Secure
}

/// `security_state::HasMajorCertificateError`: true if the page was loaded with
/// a cryptographic protocol and its certificate has major errors.
pub fn has_major_certificate_error(visible_security_state: &VisibleSecurityState) -> bool {
    let state = visible_security_state;
    if !state.connection_info_initialized {
        return false;
    }

    let is_cryptographic_with_certificate =
        state.url.scheme_is_cryptographic() && state.certificate.is_some();

    let is_major_cert_error = is_cert_status_error(state.cert_status);

    is_cryptographic_with_certificate && is_major_cert_error
}

/// `security_state::IsSchemeCryptographic`: true for a valid `url` with a
/// cryptographic scheme, such as HTTPS or WSS.
pub fn is_scheme_cryptographic(url: &GURL) -> bool {
    url.is_valid() && url.scheme_is_cryptographic()
}

/// `security_state::IsOriginLocalhostOrFile`: true for a valid `url` with a
/// localhost or file:// origin.
pub fn is_origin_localhost_or_file(url: &GURL) -> bool {
    url.is_valid() && (is_localhost(url) || url.scheme_is_file())
}

/// `security_state::IsSslCertificateValid`: only SECURE is valid.
pub fn is_ssl_certificate_valid(security_level: SecurityLevel) -> bool {
    security_level == SecurityLevel::Secure
}

/// The suffix of a histogram name for a security level.
fn histogram_suffix_for_security_level(level: SecurityLevel) -> &'static str {
    match level {
        SecurityLevel::Secure => "SECURE",
        SecurityLevel::None => "NONE",
        SecurityLevel::Warning => "WARNING",
        SecurityLevel::Dangerous => "DANGEROUS",
        _ => "OTHER",
    }
}

/// The suffix of a histogram name for a Safety Tip status.
fn histogram_suffix_for_safety_tip_status(safety_tip_status: SafetyTipStatus) -> &'static str {
    match safety_tip_status {
        SafetyTipStatus::Unknown => "SafetyTip_Unknown",
        SafetyTipStatus::None => "SafetyTip_None",
        SafetyTipStatus::Lookalike => "SafetyTip_Lookalike",
        SafetyTipStatus::LookalikeIgnored => "SafetyTip_LookalikeIgnored",
    }
}

/// `security_state::GetSecurityLevelHistogramName`: `prefix`, a dot, and the
/// suffix of the level.
pub fn get_security_level_histogram_name(prefix: &str, level: SecurityLevel) -> String {
    format!("{}.{}", prefix, histogram_suffix_for_security_level(level))
}

/// `security_state::GetSafetyTipHistogramName`: `prefix`, a dot, and the
/// suffix of the Safety Tip status.
pub fn get_safety_tip_histogram_name(prefix: &str, safety_tip_status: SafetyTipStatus) -> String {
    format!(
        "{}.{}",
        prefix,
        histogram_suffix_for_safety_tip_status(safety_tip_status)
    )
}

/// `security_state::IsSHA1InChain`: true if the certificate is present and
/// its status has the SHA-1 signature flag.
pub fn is_sha1_in_chain(visible_security_state: &VisibleSecurityState) -> bool {
    visible_security_state.certificate.is_some()
        && (visible_security_state.cert_status & CERT_STATUS_SHA1_SIGNATURE_PRESENT) != 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::Time;
    use net_base_s1::registry_controlled_domain::{RuleList, SuffixSet};
    use net_base_s6::is_potentially_trustworthy::TrustworthyDeps;
    use net_http_s4::ssl_connection_status_flags::{
        ssl_connection_status_set_cipher_suite, SSLVersion, SSL_CONNECTION_VERSION_SHIFT,
    };
    use net_ssl_s1::x509_certificate::{CertPrincipal, CryptoBuffer, SignatureAlgorithm};
    use std::sync::OnceLock;
    use third_party_api::icu::Idna;
    use url_4::component::Component;
    use url_parse_s1::{gurl, Url};
    use url_s1::canon_internal::CanonChar;
    use url_s1::canonicalizers::OtherCanonicalizers;
    use url_s1::parsed::Parsed;
    use url_s1::url_canon::{
        CanonHostInfo, CanonMode, CanonOutput, CharsetConverter, Replacements, SchemeType,
    };
    use url_s2::url_util::UrlFunctions;

    use net_cert_s2::cert_status_flags::{
        CERT_STATUS_DATE_INVALID, CERT_STATUS_NO_REVOCATION_MECHANISM,
        CERT_STATUS_PINNED_KEY_MISSING, CERT_STATUS_REVOKED,
        CERT_STATUS_UNABLE_TO_CHECK_REVOCATION, CERT_STATUS_WEAK_SIGNATURE_ALGORITHM,
    };

    const HTTPS_URL: &str = "https://foo.test/";
    const HTTP_URL: &str = "http://foo.test/";
    const LOCALHOST_URL: &str = "http://localhost";
    const FILE_ORIGIN: &str = "file://example_file";
    const WSS_URL: &str = "wss://foo.test/";
    const DATA_URL: &str = "data:text/html,<html>test</html>";

    /// The pseudo URLs, which are not data: URLs.
    const PSEUDO_URLS: [&str; 2] = [
        "blob:http://test/some-guid",
        "filesystem:http://test/some-guid",
    ];

    /// The ciphersuite of the tests: TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256.
    const CIPHERSUITE: u16 = 0xc02f;

    /// A BoringSSL buffer that holds only its bytes.
    #[derive(Debug)]
    struct FakeBuffer(Vec<u8>);

    impl CryptoBuffer for FakeBuffer {
        fn bytes(&self) -> &[u8] {
            &self.0
        }
    }

    /// The certificate of the tests. It is only non-null: no check of the
    /// security level reads its contents. The C++ tests import the certificate
    /// `sha1_2016.pem`, which is not in the source tree.
    #[derive(Debug)]
    struct FakeCert {
        buffers: Vec<Arc<dyn CryptoBuffer>>,
        principal: CertPrincipal,
    }

    impl FakeCert {
        fn create() -> Arc<dyn X509Certificate> {
            Arc::new(Self {
                buffers: vec![Arc::new(FakeBuffer(b"sha1_2016".to_vec()))],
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

    /// The test helper of the C++ file, with the same defaults.
    struct TestSecurityStateHelper {
        url: GURL,
        cert: Option<Arc<dyn X509Certificate>>,
        connection_status: i32,
        cert_status: CertStatus,
        displayed_mixed_content: bool,
        contained_mixed_form: bool,
        ran_mixed_content: bool,
        malicious_content_status: MaliciousContentStatus,
        is_error_page: bool,
        is_view_source: bool,
        safety_tip_info: SafetyTipInfo,
        is_https_only_mode_upgraded: bool,
    }

    impl TestSecurityStateHelper {
        fn new() -> Self {
            Self {
                url: gurl(HTTPS_URL),
                cert: Some(FakeCert::create()),
                connection_status: (SSLVersion::Tls12 as i32) << SSL_CONNECTION_VERSION_SHIFT,
                cert_status: CERT_STATUS_SHA1_SIGNATURE_PRESENT,
                displayed_mixed_content: false,
                contained_mixed_form: false,
                ran_mixed_content: false,
                malicious_content_status: MaliciousContentStatus::None,
                is_error_page: false,
                is_view_source: false,
                safety_tip_info: SafetyTipInfo {
                    status: SafetyTipStatus::Unknown,
                    safe_url: GURL::default(),
                },
                is_https_only_mode_upgraded: false,
            }
        }

        fn set_certificate(&mut self, cert: Option<Arc<dyn X509Certificate>>) {
            self.cert = cert;
        }

        fn set_connection_status(&mut self, connection_status: i32) {
            self.connection_status = connection_status;
        }

        fn set_cipher_suite(&mut self, ciphersuite: u16) {
            ssl_connection_status_set_cipher_suite(ciphersuite, &mut self.connection_status);
        }

        fn add_cert_status(&mut self, cert_status: CertStatus) {
            self.cert_status |= cert_status;
        }

        fn set_cert_status(&mut self, cert_status: CertStatus) {
            self.cert_status = cert_status;
        }

        fn set_displayed_mixed_content(&mut self, displayed_mixed_content: bool) {
            self.displayed_mixed_content = displayed_mixed_content;
        }

        fn set_contained_mixed_form(&mut self, contained_mixed_form: bool) {
            self.contained_mixed_form = contained_mixed_form;
        }

        fn set_ran_mixed_content(&mut self, ran_mixed_content: bool) {
            self.ran_mixed_content = ran_mixed_content;
        }

        fn set_malicious_content_status(
            &mut self,
            malicious_content_status: MaliciousContentStatus,
        ) {
            self.malicious_content_status = malicious_content_status;
        }

        fn set_is_error_page(&mut self, is_error_page: bool) {
            self.is_error_page = is_error_page;
        }

        fn set_is_view_source(&mut self, is_view_source: bool) {
            self.is_view_source = is_view_source;
        }

        fn set_url(&mut self, url: GURL) {
            self.url = url;
        }

        fn set_safety_tip_status(&mut self, safety_tip_status: SafetyTipStatus) {
            self.safety_tip_info.status = safety_tip_status;
        }

        fn set_is_https_only_mode_upgraded(&mut self, is_https_only_mode_upgraded: bool) {
            self.is_https_only_mode_upgraded = is_https_only_mode_upgraded;
        }

        fn get_visible_security_state(&self) -> VisibleSecurityState {
            VisibleSecurityState {
                connection_info_initialized: true,
                url: self.url.clone(),
                certificate: self.cert.clone(),
                cert_status: self.cert_status,
                connection_status: self.connection_status,
                displayed_mixed_content: self.displayed_mixed_content,
                contained_mixed_form: self.contained_mixed_form,
                ran_mixed_content: self.ran_mixed_content,
                malicious_content_status: self.malicious_content_status,
                is_error_page: self.is_error_page,
                is_view_source: self.is_view_source,
                safety_tip_info: self.safety_tip_info.clone(),
                is_https_only_mode_upgraded: self.is_https_only_mode_upgraded,
                ..VisibleSecurityState::default()
            }
        }

        fn get_security_level(&self) -> SecurityLevel {
            get_security_level(&UrlDeps, &self.get_visible_security_state())
        }

        fn has_major_certificate_error(&self) -> bool {
            has_major_certificate_error(&self.get_visible_security_state())
        }
    }

    /// The IDNA of the tests: none, as in the default `Url`.
    struct NoIdna;

    impl Idna for NoIdna {
        fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
            None
        }
    }

    static NO_IDNA: NoIdna = NoIdna;

    /// The public suffix list of the tests: none.
    fn no_suffixes() -> &'static RuleList {
        static RULES: OnceLock<RuleList> = OnceLock::new();
        RULES.get_or_init(|| RuleList::new(&[], &[]))
    }

    /// The URL functions of the tests, as in `content-browser-s2`. Every call is
    /// the call of `Url::default()`, which is the parser of `url-parse-s1`.
    struct UrlDeps;

    impl TrustworthyDeps for UrlDeps {
        fn idna(&self) -> &dyn Idna {
            &NO_IDNA
        }

        fn suffix_set(&self) -> &dyn SuffixSet {
            no_suffixes()
        }
    }

    impl OtherCanonicalizers for UrlDeps {
        fn canonicalize_path<T: CanonChar>(
            &self,
            path: Option<&[T]>,
            canon_mode: CanonMode,
            output: &mut CanonOutput,
            out_path: &mut Component,
        ) -> bool {
            Url::default().canonicalize_path(path, canon_mode, output, out_path)
        }

        fn canonicalize_file_host<T: CanonChar>(
            &self,
            spec: &[T],
            host: &Component,
            output: &mut CanonOutput,
            out_host: &mut Component,
        ) -> bool {
            Url::default().canonicalize_file_host(spec, host, output, out_host)
        }

        fn canonicalize_non_special_host<T: CanonChar>(
            &self,
            spec: &[T],
            host: &Component,
            output: &mut CanonOutput,
            out_host: &mut Component,
        ) -> bool {
            Url::default().canonicalize_non_special_host(spec, host, output, out_host)
        }

        fn canonicalize_standard_url<T: CanonChar>(
            &self,
            spec: &[T],
            parsed: &Parsed,
            scheme_type: SchemeType,
            query_converter: Option<&mut dyn CharsetConverter>,
            output: &mut CanonOutput,
            new_parsed: &mut Parsed,
        ) -> bool {
            Url::default().canonicalize_standard_url(
                spec,
                parsed,
                scheme_type,
                query_converter,
                output,
                new_parsed,
            )
        }
    }

    impl UrlFunctions for UrlDeps {
        fn extract_scheme<T: CanonChar>(&self, spec: &[T], scheme: &mut Component) -> bool {
            UrlFunctions::extract_scheme(&Url::default(), spec, scheme)
        }

        fn parse_file_url<T: CanonChar>(&self, spec: &[T]) -> Parsed {
            Url::default().parse_file_url(spec)
        }

        fn parse_file_system_url<T: CanonChar>(&self, spec: &[T]) -> Parsed {
            Url::default().parse_file_system_url(spec)
        }

        fn parse_standard_url<T: CanonChar>(&self, spec: &[T]) -> Parsed {
            Url::default().parse_standard_url(spec)
        }

        fn parse_non_special_url_internal<T: CanonChar>(
            &self,
            spec: &[T],
            trim_path_end: bool,
        ) -> Parsed {
            Url::default().parse_non_special_url_internal(spec, trim_path_end)
        }

        fn parse_path_url<T: CanonChar>(&self, spec: &[T], trim_path_end: bool) -> Parsed {
            Url::default().parse_path_url(spec, trim_path_end)
        }

        fn is_relative_url<T: CanonChar>(
            &self,
            base_spec: &[u8],
            base_parsed: &Parsed,
            relative: &[T],
            is_base_hierarchical: bool,
            is_relative: &mut bool,
            relative_component: &mut Component,
        ) -> bool {
            UrlFunctions::is_relative_url(
                &Url::default(),
                base_spec,
                base_parsed,
                relative,
                is_base_hierarchical,
                is_relative,
                relative_component,
            )
        }
        #[allow(clippy::too_many_arguments)]
        fn resolve_relative_url<T: CanonChar>(
            &self,
            base_spec: &[u8],
            base_parsed: &Parsed,
            is_base_file: bool,
            relative: &[T],
            relative_component: Component,
            charset_converter: Option<&mut dyn CharsetConverter>,
            output: &mut CanonOutput,
            output_parsed: &mut Parsed,
        ) -> bool {
            UrlFunctions::resolve_relative_url(
                &Url::default(),
                base_spec,
                base_parsed,
                is_base_file,
                relative,
                relative_component,
                charset_converter,
                output,
                output_parsed,
            )
        }

        fn canonicalize_ip_address<T: CanonChar>(
            &self,
            host_view: &[T],
            output: &mut CanonOutput,
            host_info: &mut CanonHostInfo,
        ) {
            Url::default().canonicalize_ip_address(host_view, output, host_info)
        }

        fn parsed_length(&self, parsed: &Parsed) -> i32 {
            Url::default().parsed_length(parsed)
        }

        fn parsed_count_characters_before_ref(&self, parsed: &Parsed) -> i32 {
            Url::default().parsed_count_characters_before_ref(parsed)
        }

        fn parsed_get_content(&self, parsed: &Parsed) -> Component {
            Url::default().parsed_get_content(parsed)
        }

        fn default_port_for_scheme<T: CanonChar>(&self, scheme: &[T]) -> i32 {
            Url::default().default_port_for_scheme(scheme)
        }

        fn extract_file_name<T: CanonChar>(
            &self,
            spec: &[T],
            path: &Component,
            file_component: &mut Component,
        ) {
            Url::default().extract_file_name(spec, path, file_component)
        }
        #[allow(clippy::too_many_arguments)]
        fn replace_standard_url<T: CanonChar>(
            &self,
            base: &[u8],
            base_parsed: &Parsed,
            replacements: &Replacements<'_, T>,
            scheme_type: SchemeType,
            charset_converter: Option<&mut dyn CharsetConverter>,
            output: &mut CanonOutput,
            new_parsed: &mut Parsed,
        ) -> bool {
            Url::default().replace_standard_url(
                base,
                base_parsed,
                replacements,
                scheme_type,
                charset_converter,
                output,
                new_parsed,
            )
        }
    }

    // Tests that SHA1-signed certificates, when not allowed by policy, downgrade
    // the security state of the page to DANGEROUS.
    #[test]
    fn sha1_blocked() {
        let mut helper = TestSecurityStateHelper::new();
        helper.add_cert_status(CERT_STATUS_WEAK_SIGNATURE_ALGORITHM);
        helper.add_cert_status(CERT_STATUS_SHA1_SIGNATURE_PRESENT);
        assert!(is_sha1_in_chain(&helper.get_visible_security_state()));
        assert_eq!(SecurityLevel::Dangerous, helper.get_security_level());
    }

    // Tests that SHA1-signed certificates, when allowed by policy, downgrade the
    // security state of the page to NONE.
    #[test]
    fn sha1_warning() {
        let helper = TestSecurityStateHelper::new();
        assert!(is_sha1_in_chain(&helper.get_visible_security_state()));
        assert_eq!(SecurityLevel::None, helper.get_security_level());
    }

    // Tests that SHA1-signed certificates, when allowed by policy, don't interfere
    // with the handling of mixed content.
    #[test]
    fn sha1_warning_mixed_content() {
        let mut helper = TestSecurityStateHelper::new();
        helper.set_displayed_mixed_content(true);
        assert!(is_sha1_in_chain(&helper.get_visible_security_state()));
        assert_eq!(SecurityLevel::None, helper.get_security_level());

        helper.set_displayed_mixed_content(false);
        helper.set_ran_mixed_content(true);
        assert!(is_sha1_in_chain(&helper.get_visible_security_state()));
        assert_eq!(SecurityLevel::Dangerous, helper.get_security_level());
    }

    // Tests that SHA1-signed certificates, when allowed by policy, don't interfere
    // with the handling of major cert errors.
    #[test]
    fn sha1_warning_broken_https() {
        let mut helper = TestSecurityStateHelper::new();
        helper.add_cert_status(CERT_STATUS_DATE_INVALID);
        assert!(is_sha1_in_chain(&helper.get_visible_security_state()));
        assert_eq!(SecurityLevel::Dangerous, helper.get_security_level());
    }

    // Tests that the malware/phishing status overrides valid HTTPS.
    #[test]
    fn malware_override() {
        let mut helper = TestSecurityStateHelper::new();
        helper.set_connection_status((SSLVersion::Tls12 as i32) << SSL_CONNECTION_VERSION_SHIFT);
        helper.set_cipher_suite(CIPHERSUITE);

        helper.set_malicious_content_status(MaliciousContentStatus::Malware);

        assert_eq!(SecurityLevel::Dangerous, helper.get_security_level());
    }

    // Tests that the malware/phishing status is set, even if other connection info
    // is not available.
    #[test]
    fn malware_without_connection_state() {
        let mut helper = TestSecurityStateHelper::new();
        helper.set_malicious_content_status(MaliciousContentStatus::SocialEngineering);
        assert_eq!(SecurityLevel::Dangerous, helper.get_security_level());
    }

    // Tests that pseudo URLs always cause an WARNING to be shown.
    #[test]
    fn always_warn_on_data_urls() {
        let mut helper = TestSecurityStateHelper::new();
        helper.set_url(gurl(DATA_URL));
        assert_eq!(SecurityLevel::Warning, helper.get_security_level());
    }

    // Tests that the security level is downgraded to WARNING on pseudo URLs.
    #[test]
    fn warning_on_pseudo_urls() {
        for url in PSEUDO_URLS {
            let mut helper = TestSecurityStateHelper::new();
            helper.set_url(gurl(url));
            assert_eq!(SecurityLevel::Warning, helper.get_security_level());
        }
    }

    // Tests that if |is_view_source| is set, NONE is returned for a secure site.
    #[test]
    fn view_source_removes_secure() {
        let mut helper = TestSecurityStateHelper::new();
        helper.set_cert_status(0);
        assert_eq!(SecurityLevel::Secure, helper.get_security_level());
        helper.set_is_view_source(true);
        assert_eq!(SecurityLevel::None, helper.get_security_level());
    }

    // Tests that if |is_view_source| is set, DANGEROUS is still returned for a site
    // flagged by SafeBrowsing.
    #[test]
    fn view_source_keeps_warning() {
        let mut helper = TestSecurityStateHelper::new();
        helper.set_malicious_content_status(MaliciousContentStatus::SocialEngineering);
        helper.set_is_view_source(true);
        assert_eq!(SecurityLevel::Dangerous, helper.get_security_level());
    }

    // Tests that a mixed form is reflected in the security level.
    #[test]
    fn mixed_form() {
        let mut helper = TestSecurityStateHelper::new();
        helper.set_contained_mixed_form(true);

        // Verify that a mixed form downgrades the security level.
        assert_eq!(SecurityLevel::None, helper.get_security_level());

        // Ensure that active mixed content trumps the mixed form warning.
        helper.set_ran_mixed_content(true);
        assert_eq!(SecurityLevel::Dangerous, helper.get_security_level());
    }

    // Tests that HTTP URLs cause a WARNING security level.
    #[test]
    fn warning_on_http() {
        let mut helper = TestSecurityStateHelper::new();
        helper.set_url(gurl(HTTP_URL));

        assert_eq!(SecurityLevel::Warning, helper.get_security_level());
    }

    // Tests that |safety_tip_status| effects security level appropriately.
    #[test]
    fn safety_tip_sometimes_removes_secure() {
        struct SafetyTipCase {
            safety_tip_status: SafetyTipStatus,
            expected_level: SecurityLevel,
        }

        let test_cases = [
            SafetyTipCase {
                safety_tip_status: SafetyTipStatus::Unknown,
                expected_level: SecurityLevel::Secure,
            },
            SafetyTipCase {
                safety_tip_status: SafetyTipStatus::None,
                expected_level: SecurityLevel::Secure,
            },
            SafetyTipCase {
                safety_tip_status: SafetyTipStatus::Lookalike,
                expected_level: SecurityLevel::Secure,
            },
        ];

        for testcase in test_cases {
            let mut helper = TestSecurityStateHelper::new();
            helper.set_cert_status(0);
            assert_eq!(SecurityLevel::Secure, helper.get_security_level());
            helper.set_safety_tip_status(testcase.safety_tip_status);
            assert_eq!(testcase.expected_level, helper.get_security_level());
        }
    }

    // Tests is_scheme_cryptographic function.
    #[test]
    fn cryptographic_scheme_url() {
        // HTTPS is a cryptographic scheme.
        assert!(is_scheme_cryptographic(&gurl(HTTPS_URL)));
        // WSS is a cryptographic scheme.
        assert!(is_scheme_cryptographic(&gurl(WSS_URL)));
        // HTTP is not a cryptographic scheme.
        assert!(!is_scheme_cryptographic(&gurl(HTTP_URL)));
        // Return true only for valid |url|
        assert!(!is_scheme_cryptographic(&gurl("https://")));
    }

    // Tests is_origin_localhost_or_file function.
    #[test]
    fn localhost_or_file_url() {
        assert!(is_origin_localhost_or_file(&gurl(LOCALHOST_URL)));
        assert!(is_origin_localhost_or_file(&gurl(FILE_ORIGIN)));
        assert!(!is_origin_localhost_or_file(&gurl(HTTPS_URL)));
    }

    // Tests is_ssl_certificate_valid function.
    #[test]
    fn ssl_certificate_valid() {
        assert!(is_ssl_certificate_valid(SecurityLevel::Secure));

        assert!(!is_ssl_certificate_valid(SecurityLevel::None));
        assert!(!is_ssl_certificate_valid(SecurityLevel::Dangerous));
        assert!(!is_ssl_certificate_valid(SecurityLevel::Warning));
    }

    // Tests that WARNING is not set for error pages.
    #[test]
    fn error_page() {
        let mut helper = TestSecurityStateHelper::new();
        helper.set_url(gurl("http://nonexistent.test"));
        helper.set_is_error_page(true);
        assert_eq!(SecurityLevel::None, helper.get_security_level());

        // Sanity-check that if it's not an error page, the security level is
        // downgraded.
        helper.set_is_error_page(false);
        assert_eq!(SecurityLevel::Warning, helper.get_security_level());
    }

    // Tests that the billing status is set, and it overrides valid HTTPS.
    #[test]
    fn billing_overrides_valid_https() {
        let mut helper = TestSecurityStateHelper::new();
        helper.set_connection_status((SSLVersion::Tls12 as i32) << SSL_CONNECTION_VERSION_SHIFT);
        helper.set_cipher_suite(CIPHERSUITE);

        helper.set_malicious_content_status(MaliciousContentStatus::Billing);

        assert_eq!(SecurityLevel::Dangerous, helper.get_security_level());
    }

    // Tests that the billing status overrides HTTP warnings.
    #[test]
    fn billing_overrides_http_warning() {
        let mut helper = TestSecurityStateHelper::new();
        helper.set_url(gurl(HTTP_URL));

        // Expect to see a warning for HTTP first.
        assert_eq!(SecurityLevel::Warning, helper.get_security_level());

        // Now mark the URL as matching the billing list.
        helper.set_malicious_content_status(MaliciousContentStatus::Billing);
        // Expect to see a warning for billing now.
        assert_eq!(SecurityLevel::Dangerous, helper.get_security_level());
    }

    // Tests that non-cryptographic schemes are handled as having no certificate
    // errors.
    #[test]
    fn non_crypto_has_no_certificate_errors() {
        let mut helper = TestSecurityStateHelper::new();
        helper.set_cert_status(CERT_STATUS_SHA1_SIGNATURE_PRESENT | CERT_STATUS_REVOKED);

        helper.set_url(gurl(HTTP_URL));
        assert!(!helper.has_major_certificate_error());

        helper.set_url(gurl(DATA_URL));
        assert!(!helper.has_major_certificate_error());
    }

    // Tests that cryptographic schemes without certificate errors are acceptable.
    #[test]
    fn crypto_with_no_certificate_errors() {
        let mut helper = TestSecurityStateHelper::new();
        assert!(!helper.has_major_certificate_error());

        helper.set_cert_status(0);
        assert!(!helper.has_major_certificate_error());

        helper.set_certificate(None);
        assert!(!helper.has_major_certificate_error());
    }

    // Tests that major certificate errors are detected.
    #[test]
    fn major_certificate_errors() {
        let mut helper = TestSecurityStateHelper::new();
        helper.set_cert_status(
            CERT_STATUS_SHA1_SIGNATURE_PRESENT | CERT_STATUS_UNABLE_TO_CHECK_REVOCATION,
        );
        assert!(helper.has_major_certificate_error());

        helper.set_cert_status(
            CERT_STATUS_SHA1_SIGNATURE_PRESENT | CERT_STATUS_NO_REVOCATION_MECHANISM,
        );
        assert!(helper.has_major_certificate_error());

        helper.set_cert_status(CERT_STATUS_SHA1_SIGNATURE_PRESENT | CERT_STATUS_REVOKED);
        assert!(helper.has_major_certificate_error());

        helper.set_cert_status(
            CERT_STATUS_SHA1_SIGNATURE_PRESENT | CERT_STATUS_WEAK_SIGNATURE_ALGORITHM,
        );
        assert!(helper.has_major_certificate_error());

        helper.set_cert_status(CERT_STATUS_SHA1_SIGNATURE_PRESENT | CERT_STATUS_PINNED_KEY_MISSING);
        assert!(helper.has_major_certificate_error());
    }

    // Tests that if a page was upgraded by HTTPS-Only Mode it takes precedence
    // over net errors where connection info is not set.
    #[test]
    fn https_only_mode_overrides_net_error() {
        let mut helper = TestSecurityStateHelper::new();
        helper.set_url(gurl("https://nonexistent.test"));
        helper.set_is_error_page(true);
        helper.set_is_https_only_mode_upgraded(true);
        assert_eq!(SecurityLevel::Warning, helper.get_security_level());
    }

    // Tests that if a page was upgraded by HTTPS-Only Mode it takes precedence
    // over the page having certificate errors.
    #[test]
    fn https_only_mode_overrides_certificate_error() {
        let mut helper = TestSecurityStateHelper::new();
        helper.set_cert_status(
            CERT_STATUS_SHA1_SIGNATURE_PRESENT | CERT_STATUS_UNABLE_TO_CHECK_REVOCATION,
        );
        assert!(helper.has_major_certificate_error());
        helper.set_is_error_page(true);
        helper.set_is_https_only_mode_upgraded(true);
        assert_eq!(SecurityLevel::Warning, helper.get_security_level());
    }

    // Tests that malicious content status takes precedence over HTTPS-Only Mode.
    #[test]
    fn malicious_content_overrides_https_only_mode() {
        let mut helper = TestSecurityStateHelper::new();
        helper.set_malicious_content_status(MaliciousContentStatus::SocialEngineering);
        helper.set_is_error_page(true);
        helper.set_is_https_only_mode_upgraded(true);
        assert_eq!(SecurityLevel::Dangerous, helper.get_security_level());
    }
}
