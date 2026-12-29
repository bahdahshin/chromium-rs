// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/mole/mole_configuration.h` and `.cc`:
//! the validated configuration of MOLE moderators.
//!
//! The C++ `base::flat_map` of moderators is a sorted `Vec` of pairs here,
//! with a binary search for lookups. The C++ `std::optional` is an `Option`,
//! and the constructors that the C++ keeps private are private too: the
//! `create` functions are the only way in.

use net_base_s1::url_util::is_localhost;
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `kMinBalanceWidth`.
pub const K_MIN_BALANCE_WIDTH: u8 = 16;
/// `kMaxBalanceWidth`.
pub const K_MAX_BALANCE_WIDTH: u8 = 64;
/// `kMaxMoleUrlLength`.
pub const K_MAX_MOLE_URL_LENGTH: usize = 2048;
/// `kMaxCredentialKeysPerModerator`.
pub const K_MAX_CREDENTIAL_KEYS_PER_MODERATOR: usize = 4;
/// `kMaxConfigurationFieldLength`.
pub const K_MAX_CONFIGURATION_FIELD_LENGTH: usize = 4096;

const HTTPS_SCHEME: &[u8] = b"https";
const HTTP_SCHEME: &[u8] = b"http";

/// `IsValidCiphersuite`.
fn is_valid_ciphersuite(ciphersuite: &str) -> bool {
    !ciphersuite.is_empty()
        && ciphersuite.len() <= K_MAX_CONFIGURATION_FIELD_LENGTH
        && ciphersuite
            .bytes()
            .all(|byte| (0x21..=0x7E).contains(&byte))
}

/// Rejects ASCII control characters and whitespace before GURL parsing,
/// because WHATWG URL canonicalization silently trims leading and trailing C0
/// controls and spaces, deletes embedded TAB, CR and LF, and percent-encodes
/// embedded spaces and path controls.
fn has_control_or_whitespace(value: &str) -> bool {
    value.bytes().any(|byte| byte <= 0x20 || byte == 0x7F)
}

/// `IsValidCredentialKeyFields`.
fn is_valid_credential_key_fields(
    credential_type: u16,
    ciphersuite: &str,
    public_key: &[u8],
    credential_context: &[u8],
    balance_width: u8,
) -> bool {
    if credential_type == 0 {
        return false;
    }
    if !is_valid_ciphersuite(ciphersuite) {
        return false;
    }
    if public_key.is_empty() || public_key.len() > K_MAX_CONFIGURATION_FIELD_LENGTH {
        return false;
    }
    if credential_context.is_empty() || credential_context.len() > K_MAX_CONFIGURATION_FIELD_LENGTH
    {
        return false;
    }
    if !(K_MIN_BALANCE_WIDTH..=K_MAX_BALANCE_WIDTH).contains(&balance_width) {
        return false;
    }
    true
}

/// `IsValidModeratorFields`.
fn is_valid_moderator_fields(
    moderator_origin: &Origin,
    issue_url: &GURL,
    present_url: &GURL,
    finalize_url: &GURL,
    credential_keys: &[MoleCredentialKey],
) -> bool {
    if !is_allowed_mole_origin(moderator_origin)
        || !is_allowed_mole_url(issue_url)
        || !is_allowed_mole_url(present_url)
        || !is_allowed_mole_url(finalize_url)
    {
        return false;
    }
    // An HTTPS moderator must not delegate issuance, presentation, or
    // finalization to a plaintext loopback HTTP endpoint.
    if moderator_origin.scheme() == HTTPS_SCHEME
        && (!issue_url.scheme_is(HTTPS_SCHEME)
            || !present_url.scheme_is(HTTPS_SCHEME)
            || !finalize_url.scheme_is(HTTPS_SCHEME))
    {
        return false;
    }
    if credential_keys.is_empty() || credential_keys.len() > K_MAX_CREDENTIAL_KEYS_PER_MODERATOR {
        return false;
    }
    for (i, key) in credential_keys.iter().enumerate() {
        if !is_valid_credential_key_fields(
            key.credential_type,
            &key.ciphersuite,
            &key.public_key,
            &key.credential_context,
            key.balance_width,
        ) {
            return false;
        }
        for existing in credential_keys.iter().take(i) {
            let same_suite = existing.credential_type == key.credential_type
                && existing.ciphersuite == key.ciphersuite;
            if same_suite
                && existing.public_key == key.public_key
                && existing.credential_context == key.credential_context
            {
                return false;
            }
            // At most one issuance key per `(credential_type, ciphersuite)` pair.
            if same_suite && existing.issuance && key.issuance {
                return false;
            }
        }
    }
    true
}

/// A credential key of a moderator.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoleCredentialKey {
    credential_type: u16,
    ciphersuite: String,
    public_key: Vec<u8>,
    credential_context: Vec<u8>,
    balance_width: u8,
    issuance: bool,
}

impl MoleCredentialKey {
    /// Creates a key if the fields are valid.
    pub fn create(
        credential_type: u16,
        ciphersuite: String,
        public_key: Vec<u8>,
        credential_context: Vec<u8>,
        balance_width: u8,
        issuance: bool,
    ) -> Option<Self> {
        if !is_valid_credential_key_fields(
            credential_type,
            &ciphersuite,
            &public_key,
            &credential_context,
            balance_width,
        ) {
            return None;
        }
        Some(Self {
            credential_type,
            ciphersuite,
            public_key,
            credential_context,
            balance_width,
            issuance,
        })
    }

    /// The credential type. Zero is never valid.
    pub fn credential_type(&self) -> u16 {
        self.credential_type
    }

    /// The ciphersuite name.
    pub fn ciphersuite(&self) -> &str {
        &self.ciphersuite
    }

    /// The public key.
    pub fn public_key(&self) -> &[u8] {
        &self.public_key
    }

    /// The credential context.
    pub fn credential_context(&self) -> &[u8] {
        &self.credential_context
    }

    /// The balance width.
    pub fn balance_width(&self) -> u8 {
        self.balance_width
    }

    /// Whether the key is used for issuance.
    pub fn issuance(&self) -> bool {
        self.issuance
    }
}

/// The configuration of one moderator.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoleModeratorConfiguration {
    moderator_origin: Origin,
    issue_url: GURL,
    present_url: GURL,
    finalize_url: GURL,
    credential_keys: Vec<MoleCredentialKey>,
}

impl MoleModeratorConfiguration {
    /// Creates a configuration if all fields are valid.
    pub fn create(
        moderator_origin: Origin,
        issue_url: GURL,
        present_url: GURL,
        finalize_url: GURL,
        credential_keys: Vec<MoleCredentialKey>,
    ) -> Option<Self> {
        if !is_valid_moderator_fields(
            &moderator_origin,
            &issue_url,
            &present_url,
            &finalize_url,
            &credential_keys,
        ) {
            return None;
        }
        Some(Self {
            moderator_origin,
            issue_url,
            present_url,
            finalize_url,
            credential_keys,
        })
    }

    /// The moderator origin.
    pub fn moderator_origin(&self) -> &Origin {
        &self.moderator_origin
    }

    /// The issuance URL.
    pub fn issue_url(&self) -> &GURL {
        &self.issue_url
    }

    /// The presentation URL.
    pub fn present_url(&self) -> &GURL {
        &self.present_url
    }

    /// The finalization URL.
    pub fn finalize_url(&self) -> &GURL {
        &self.finalize_url
    }

    /// The credential keys.
    pub fn credential_keys(&self) -> &[MoleCredentialKey] {
        &self.credential_keys
    }

    /// The first key that is used for issuance, if any.
    pub fn find_issuance_key(&self) -> Option<&MoleCredentialKey> {
        self.credential_keys.iter().find(|key| key.issuance)
    }
}

/// The configuration of all moderators, keyed by moderator origin. The
/// entries are sorted by origin and the origins are unique.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MoleConfigurationBundle {
    moderators: Vec<(Origin, MoleModeratorConfiguration)>,
}

impl MoleConfigurationBundle {
    /// Creates a bundle if every moderator is valid and no two moderators have
    /// the same origin.
    pub fn create(moderators: Vec<MoleModeratorConfiguration>) -> Option<Self> {
        let mut entries: Vec<(Origin, MoleModeratorConfiguration)> =
            Vec::with_capacity(moderators.len());
        for moderator in moderators {
            if !is_valid_moderator_fields(
                &moderator.moderator_origin,
                &moderator.issue_url,
                &moderator.present_url,
                &moderator.finalize_url,
                &moderator.credential_keys,
            ) {
                return None;
            }
            entries.push((moderator.moderator_origin.clone(), moderator));
        }
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        if entries.windows(2).any(|pair| pair[0].0 == pair[1].0) {
            return None;
        }
        Some(Self {
            moderators: entries,
        })
    }

    /// The moderators, sorted by origin.
    pub fn moderators(&self) -> &[(Origin, MoleModeratorConfiguration)] {
        &self.moderators
    }

    /// The moderator with the given origin, if the origin is allowed.
    pub fn find_moderator(&self, moderator_origin: &Origin) -> Option<&MoleModeratorConfiguration> {
        if !is_allowed_mole_origin(moderator_origin) {
            return None;
        }
        self.moderators
            .binary_search_by(|(origin, _)| origin.cmp(moderator_origin))
            .ok()
            .and_then(|index| self.moderators.get(index))
            .map(|(_, moderator)| moderator)
    }
}

/// `IsAllowedMoleOrigin`: an HTTPS origin, or a loopback HTTP origin, with a
/// port that is not zero and a URL within the length limit.
pub fn is_allowed_mole_origin(origin: &Origin) -> bool {
    if origin.opaque() || origin.port() == 0 {
        return false;
    }
    let deps = Url::default();
    let url = origin.get_url(&deps);
    if !url.is_valid() || url.spec().len() > K_MAX_MOLE_URL_LENGTH {
        return false;
    }
    if origin.scheme() == HTTPS_SCHEME {
        return true;
    }
    origin.scheme() == HTTP_SCHEME && is_localhost(&url)
}

/// `ParseAllowedMoleOrigin`: parses a moderator origin. The raw text must be
/// exactly the origin, with at most a trailing slash.
pub fn parse_allowed_mole_origin(raw_origin: &str) -> Option<Origin> {
    let url = parse_allowed_mole_url(raw_origin)?;
    let scheme_sep = raw_origin.find("://")?;
    let after_scheme = raw_origin.get(scheme_sep + 3..)?;
    if after_scheme.contains(['@', '\\']) {
        return None;
    }
    let slash_pos = after_scheme.find('/');
    if slash_pos.is_some_and(|pos| pos != after_scheme.len() - 1) {
        return None;
    }
    let deps = Url::default();
    let origin = Origin::create(&deps, &url);
    if !is_allowed_mole_origin(&origin) || url.spec() != origin.get_url(&deps).spec() {
        return None;
    }
    Some(origin)
}

/// `IsAllowedMoleUrl`: an HTTP or HTTPS URL with a host, a port that is not
/// zero, no credentials, query or fragment, and at most the length limit. The
/// scheme must be HTTPS, or the host must be loopback.
pub fn is_allowed_mole_url(url: &GURL) -> bool {
    if !url.is_valid() || !url.scheme_is_http_or_https() || !url.has_host() {
        return false;
    }
    let deps = Url::default();
    if url.effective_int_port(&deps) == 0
        || url.has_username()
        || url.has_password()
        || url.has_query()
        || url.has_ref()
        || url.spec().len() > K_MAX_MOLE_URL_LENGTH
    {
        return false;
    }
    url.scheme_is(HTTPS_SCHEME) || is_localhost(url)
}

/// `ParseAllowedMoleUrl`: parses a moderator URL. Text with control characters
/// or whitespace is refused before parsing.
pub fn parse_allowed_mole_url(raw_url: &str) -> Option<GURL> {
    if raw_url.is_empty()
        || raw_url.len() > K_MAX_MOLE_URL_LENGTH
        || has_control_or_whitespace(raw_url)
    {
        return None;
    }
    let url = gurl(raw_url);
    if !is_allowed_mole_url(&url) {
        return None;
    }
    Some(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn origin_of(spec: &str) -> Origin {
        Origin::create(&Url::default(), &gurl(spec))
    }

    fn url_spec(url: Option<GURL>) -> Option<Vec<u8>> {
        url.map(|url| url.spec().to_vec())
    }

    fn make_valid_key(issuance: bool, public_key: Vec<u8>, context: Vec<u8>) -> MoleCredentialKey {
        MoleCredentialKey::create(
            1,
            "P256-SHA256".to_string(),
            public_key,
            context,
            16,
            issuance,
        )
        .unwrap_or_else(|| panic!("the key is valid"))
    }

    #[test]
    fn configuration_constants_within_expected_bounds() {
        assert_eq!(K_MIN_BALANCE_WIDTH, 16);
        assert_eq!(K_MAX_BALANCE_WIDTH, 64);
    }

    #[test]
    fn canonicalizes_valid_https_and_loopback_origins_and_urls() {
        assert_eq!(
            parse_allowed_mole_origin("HTTPS://MOD.EXAMPLE:443"),
            Some(origin_of("https://mod.example/"))
        );
        assert_eq!(
            parse_allowed_mole_origin("https://mod.example/"),
            Some(origin_of("https://mod.example/"))
        );
        assert_eq!(
            parse_allowed_mole_origin("http://127.0.0.1:8080"),
            Some(origin_of("http://127.0.0.1:8080/"))
        );
        assert_eq!(
            parse_allowed_mole_origin("http://[::1]:9090"),
            Some(origin_of("http://[::1]:9090/"))
        );
        assert!(is_allowed_mole_origin(&origin_of("https://mod.example/")));
        assert!(is_allowed_mole_origin(&origin_of("http://127.0.0.1:8080/")));
        assert_eq!(
            url_spec(parse_allowed_mole_url("HTTPS://MOD.EXAMPLE:443")),
            Some(b"https://mod.example/".to_vec())
        );
        assert_eq!(
            url_spec(parse_allowed_mole_url("https://mod.example/v1")),
            Some(b"https://mod.example/v1".to_vec())
        );
        assert!(is_allowed_mole_url(&gurl("https://mod.example/")));
        assert!(is_allowed_mole_url(&gurl("https://mod.example/v1")));
        // Loopback HTTP URLs are potentially trustworthy per W3C Secure Contexts.
        assert_eq!(
            url_spec(parse_allowed_mole_url("http://127.0.0.1:8080")),
            Some(b"http://127.0.0.1:8080/".to_vec())
        );
        assert_eq!(
            url_spec(parse_allowed_mole_url("http://localhost:8080/mod")),
            Some(b"http://localhost:8080/mod".to_vec())
        );
        assert_eq!(
            url_spec(parse_allowed_mole_url("http://sub.localhost:8080/mod")),
            Some(b"http://sub.localhost:8080/mod".to_vec())
        );
        assert_eq!(
            url_spec(parse_allowed_mole_url("http://[::1]:9090/mod")),
            Some(b"http://[::1]:9090/mod".to_vec())
        );
        assert!(is_allowed_mole_url(&gurl("http://127.0.0.1:8080/")));
        // URLs whose canonicalized spec exceeds the length limit after encoding
        // are rejected even when the raw input is within it.
        let expanded_url = format!("https://mod.example/{}x", "<".repeat(1000));
        assert!(expanded_url.len() <= K_MAX_MOLE_URL_LENGTH);
        assert!(parse_allowed_mole_url(&expanded_url).is_none());
        assert!(!is_allowed_mole_url(&gurl(&expanded_url)));
    }

    #[test]
    fn rejects_disallowed_moderator_origins_and_urls() {
        let bad_urls = [
            "http://mod.example/path",
            "http://192.168.1.1/path",
            "http://localhost.evil.example/path",
            "http://foo.linux.test/path",
            "https://mod.example:0/path",
            "http://127.0.0.1:0/path",
            "file:///etc/passwd",
            "file://localhost/etc/passwd",
            "javascript:alert(1)",
            "data:text/plain,hello",
            "ftp://mod.example/path",
            "https://user:pass@mod.example/path",
            "https://user@mod.example/path",
            "https://mod.example/path#fragment",
            "https://mod.example/path?query=1",
            "https://mod.example/?k=v",
            "not-a-url",
            "",
        ];
        for bad_url in bad_urls {
            assert!(parse_allowed_mole_url(bad_url).is_none(), "{bad_url}");
            assert!(!is_allowed_mole_url(&gurl(bad_url)), "{bad_url}");
            assert!(parse_allowed_mole_origin(bad_url).is_none(), "{bad_url}");
        }
        // Control characters, whitespace, and embedded CR, LF and TAB are
        // rejected before canonicalization can strip them.
        let control_or_whitespace_urls = [
            " https://mod.example/path".to_string(),
            "https://mod.example/path ".to_string(),
            "https://mod\r\n.example/path".to_string(),
            "https://mod.example/pa\tth".to_string(),
            "https://mod.example/\u{1}path".to_string(),
            "https://mod.example/\u{7f}path".to_string(),
            "https://mod.example/\0path".to_string(),
        ];
        for raw in &control_or_whitespace_urls {
            assert!(parse_allowed_mole_url(raw).is_none());
            assert!(parse_allowed_mole_origin(raw).is_none());
        }
        // Non-root paths, empty userinfo markers, backslashes, and dot-segments
        // are rejected for origins even if GURL would normalize them to root.
        assert!(parse_allowed_mole_origin("https://mod.example/api").is_none());
        assert!(parse_allowed_mole_origin("http://127.0.0.1:8080/mod").is_none());
        assert!(parse_allowed_mole_origin("https://@mod.example").is_none());
        assert!(parse_allowed_mole_origin("https://mod.example/a/..").is_none());
        assert!(parse_allowed_mole_origin("https://mod.example\\").is_none());
        assert!(parse_allowed_mole_origin("https://mod.example\\.").is_none());
        assert!(parse_allowed_mole_origin("https://mod.example\\a\\..").is_none());
        assert!(parse_allowed_mole_origin("https://mod.example:0").is_none());
        assert!(!is_allowed_mole_origin(&Origin::default()));
        assert!(!is_allowed_mole_origin(&origin_of("http://mod.example/")));
        assert!(!is_allowed_mole_origin(&origin_of(
            "http://foo.linux.test/"
        )));
        assert!(!is_allowed_mole_origin(&origin_of(
            "https://mod.example:0/"
        )));
        assert!(!is_allowed_mole_origin(&origin_of("file:///etc/passwd")));
        // The origin length cap aligns with the canonical URL spec, which has a
        // trailing slash.
        let mut exact_2048_origin = "https://".to_string();
        while exact_2048_origin.len() + 4 < K_MAX_MOLE_URL_LENGTH {
            exact_2048_origin.push_str("a.");
        }
        exact_2048_origin.truncate(K_MAX_MOLE_URL_LENGTH - 4);
        while exact_2048_origin.len() < K_MAX_MOLE_URL_LENGTH - 4 {
            exact_2048_origin.push('a');
        }
        exact_2048_origin.push_str(".com");
        assert_eq!(exact_2048_origin.len(), K_MAX_MOLE_URL_LENGTH);
        // Adding the canonical trailing slash pushes the spec size to the limit
        // plus one.
        assert!(parse_allowed_mole_origin(&exact_2048_origin).is_none());
        assert!(!is_allowed_mole_origin(&origin_of(&exact_2048_origin)));
        let oversized = format!("https://mod.example/{}", "a".repeat(K_MAX_MOLE_URL_LENGTH));
        assert!(parse_allowed_mole_url(&oversized).is_none());
        assert!(!is_allowed_mole_url(&gurl(&oversized)));
    }

    #[test]
    fn find_moderator_lookup_and_find_issuance_key() {
        let origin = origin_of("https://mod.example/");
        let keys = vec![
            make_valid_key(false, vec![0x01], b"v1".to_vec()),
            make_valid_key(true, vec![0x02], b"v2".to_vec()),
        ];
        let moderator = MoleModeratorConfiguration::create(
            origin.clone(),
            gurl("https://mod.example/issue"),
            gurl("https://mod.example/present"),
            gurl("https://mod.example/finalize"),
            keys,
        );
        let Some(moderator) = moderator else {
            panic!("the moderator is valid");
        };
        let Some(bundle) = MoleConfigurationBundle::create(vec![moderator]) else {
            panic!("the bundle is valid");
        };
        let Some(found) = bundle.find_moderator(&origin) else {
            panic!("the moderator is found");
        };
        let Some(found_again) = bundle.find_moderator(&origin_of("HTTPS://MOD.EXAMPLE:443/path"))
        else {
            panic!("the moderator is found");
        };
        assert!(std::ptr::eq(found, found_again));
        assert_eq!(found.moderator_origin(), &origin);
        assert_eq!(found.issue_url().spec(), b"https://mod.example/issue");
        assert_eq!(found.present_url().spec(), b"https://mod.example/present");
        assert_eq!(found.finalize_url().spec(), b"https://mod.example/finalize");
        assert_eq!(found.credential_keys().len(), 2);
        let Some(issuance_key) = found.find_issuance_key() else {
            panic!("there is an issuance key");
        };
        assert_eq!(issuance_key.public_key(), &[0x02]);
        assert!(issuance_key.issuance());
        assert!(bundle
            .find_moderator(&origin_of("https://unknown.example"))
            .is_none());
        assert!(bundle
            .find_moderator(&origin_of("http://mod.example"))
            .is_none());
        assert!(bundle.find_moderator(&Origin::default()).is_none());
    }

    #[test]
    fn validated_factories_enforce_invariants() {
        // A reserved credential type of zero is rejected.
        assert!(MoleCredentialKey::create(
            0,
            "P256-SHA256".into(),
            vec![0x01],
            b"c".to_vec(),
            16,
            true
        )
        .is_none());
        // Empty fields, non-printable and whitespace ciphersuites, and
        // out-of-bounds balance widths are rejected.
        let key = |suite: &str, pk: Vec<u8>, ctx: Vec<u8>, width: u8| {
            MoleCredentialKey::create(1, suite.to_string(), pk, ctx, width, true)
        };
        assert!(key("", vec![0x01], b"c".to_vec(), 16).is_none());
        assert!(key("P256 SHA256", vec![0x01], b"c".to_vec(), 16).is_none());
        assert!(key("P256\nSHA256", vec![0x01], b"c".to_vec(), 16).is_none());
        assert!(key("P256\0SHA", vec![0x01], b"c".to_vec(), 16).is_none());
        assert!(key("P256-\u{7f}", vec![0x01], b"c".to_vec(), 16).is_none());
        assert!(key("P256-SHA256", vec![], b"c".to_vec(), 16).is_none());
        assert!(key("P256-SHA256", vec![0x01], vec![], 16).is_none());
        assert!(key("P256-SHA256", vec![0x01], b"c".to_vec(), 15).is_none());
        assert!(key("P256-SHA256", vec![0x01], b"c".to_vec(), 65).is_none());

        let origin = origin_of("https://mod.example");
        let present = gurl("https://mod.example/present");
        let finalize = gurl("https://mod.example/finalize");
        // An HTTPS moderator with a loopback HTTP endpoint is rejected.
        assert!(MoleModeratorConfiguration::create(
            origin.clone(),
            gurl("http://127.0.0.1:8080/issue"),
            present.clone(),
            finalize.clone(),
            vec![make_valid_key(true, vec![0x01], b"c".to_vec())],
        )
        .is_none());
        // Two issuance keys for the same credential type and ciphersuite are
        // rejected.
        assert!(MoleModeratorConfiguration::create(
            origin.clone(),
            gurl("https://mod.example/issue"),
            present.clone(),
            finalize.clone(),
            vec![
                make_valid_key(true, vec![0x01], b"a".to_vec()),
                make_valid_key(true, vec![0x02], b"b".to_vec()),
            ],
        )
        .is_none());
        // A set of retiring keys only is valid, and has no issuance key.
        let Some(retiring) = MoleModeratorConfiguration::create(
            origin.clone(),
            gurl("https://mod.example/issue"),
            present.clone(),
            finalize.clone(),
            vec![make_valid_key(false, vec![0x01], b"c".to_vec())],
        ) else {
            panic!("the retiring configuration is valid");
        };
        assert!(retiring.find_issuance_key().is_none());
        // More than the maximum number of keys is rejected.
        let too_many_keys: Vec<MoleCredentialKey> = (0..=K_MAX_CREDENTIAL_KEYS_PER_MODERATOR)
            .map(|i| {
                make_valid_key(
                    i == 0,
                    vec![u8::try_from(i + 1).unwrap_or(u8::MAX)],
                    b"c".to_vec(),
                )
            })
            .collect();
        assert!(MoleModeratorConfiguration::create(
            origin,
            gurl("https://mod.example/issue"),
            present,
            finalize,
            too_many_keys,
        )
        .is_none());
        // Two moderators with the same origin are rejected by the bundle.
        assert!(MoleConfigurationBundle::create(vec![retiring.clone(), retiring]).is_none());
    }
}
