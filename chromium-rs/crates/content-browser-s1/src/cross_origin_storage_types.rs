// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/cross_origin_storage/cross_origin_storage_types.h`
//! and `.cc`.
//!
//! The types of Cross-Origin Storage: a validated content hash, the origins that
//! an entry is shared with, and the parsing of the
//! `Cross-Origin-Storage-Allow-Origin` header.
//!
//! The mojom types `blink::mojom::CrossOriginStorageAlgorithm` and
//! `blink::mojom::CrossOriginStorageOrigins` are not in `chromium-mojom`, so
//! they are defined here with the same meaning.
//!
//! `net::IsOriginPotentiallyTrustworthy` is not called here. Each function that
//! needs it takes it as a closure, which the caller builds from
//! `net_base_s6::is_potentially_trustworthy`.

use net_http_s1::http_response_headers::HttpResponseHeaders;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

/// `content::cos_constants`.
pub mod cos_constants {
    /// `kMaxTargetOriginsLength`: the upper bound on the origins named in a
    /// request or stored per entry.
    pub const MAX_TARGET_ORIGINS_LENGTH: usize = 100;

    /// `kPerOriginDiskSpaceRatio`: the fraction of the total disk space that one
    /// resource may take, `0.8 * 0.75`.
    pub const PER_ORIGIN_DISK_SPACE_RATIO: f64 = 0.6;

    /// `kMaxResourceSizeBytes`: 64 GiB, the size limit when the disk size is
    /// not known.
    pub const MAX_RESOURCE_SIZE_BYTES: i64 = 64 * 1024 * 1024 * 1024;
}

/// `blink::mojom::CrossOriginStorageAlgorithm`, which is not in
/// `chromium-mojom`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CrossOriginStorageAlgorithm {
    Sha256,
}

/// `blink::mojom::CrossOriginStorageOrigins`, a union, which is not in
/// `chromium-mojom`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CrossOriginStorageOrigins {
    AnyOrigin,
    Origins(Vec<Origin>),
}

/// `content::CrossOriginStorageStatus`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CrossOriginStorageStatus {
    #[default]
    Success,
    NotFound,
    DataError,
    QuotaExceeded,
    InvalidArgument,
    OperationFailed,
    OperationAborted,
}

/// `crypto::hash::kSha256Size` of `crypto/hash.h`: the length of a SHA-256
/// digest in bytes.
const SHA256_SIZE: usize = 32;

/// `IsLowercaseHexOfLength`: whether `value` is exactly `length` characters of
/// lowercase hexadecimal. Uppercase is rejected rather than normalized, so the
/// on-disk name and the lookup name cannot differ.
fn is_lowercase_hex_of_length(value: &[u8], length: usize) -> bool {
    if value.len() != length {
        return false;
    }
    value
        .iter()
        .all(|&c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

/// `base::HexEncodeLower`: two lowercase hexadecimal digits per byte.
fn hex_encode_lower(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// `base::TrimWhitespaceASCII` with `TRIM_WHITESPACE`: removes the six ASCII
/// whitespace bytes at both ends. Vertical tab is one of them.
fn trim_whitespace_ascii(bytes: &[u8]) -> &[u8] {
    let is_space = |byte: &u8| matches!(*byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0B | 0x0C);
    let start = bytes
        .iter()
        .position(|byte| !is_space(byte))
        .unwrap_or(bytes.len());
    let end = bytes
        .iter()
        .rposition(|byte| !is_space(byte))
        .map_or(start, |last| last + 1);
    bytes.get(start..end).unwrap_or(&[])
}

/// A validated Cross-Origin Storage content identifier. The only way to make one
/// is [`CrossOriginStorageHash::create`], so holding one shows that the value is
/// safe to use as a file name component.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CrossOriginStorageHash {
    algorithm: CrossOriginStorageAlgorithm,
    value: String,
}

impl CrossOriginStorageHash {
    /// `CrossOriginStorageHash::Create`. Returns `None` unless `value` is exactly
    /// 64 lowercase hexadecimal characters, for SHA-256.
    pub fn create(algorithm: CrossOriginStorageAlgorithm, value: &[u8]) -> Option<Self> {
        match algorithm {
            CrossOriginStorageAlgorithm::Sha256 => {
                if !is_lowercase_hex_of_length(value, 2 * SHA256_SIZE) {
                    return None;
                }
            }
        }
        // The value is ASCII, so each byte is one character.
        let text: String = value.iter().map(|&byte| char::from(byte)).collect();
        Some(Self::new(algorithm, text))
    }

    /// The private constructor of the C++ class. The caller has validated
    /// `value`.
    fn new(algorithm: CrossOriginStorageAlgorithm, value: String) -> Self {
        Self { algorithm, value }
    }

    /// `CrossOriginStorageHash::algorithm`.
    pub fn algorithm(&self) -> CrossOriginStorageAlgorithm {
        self.algorithm
    }

    /// `CrossOriginStorageHash::value`: the lowercase hexadecimal digest, which
    /// is a safe path component.
    pub fn value(&self) -> &str {
        &self.value
    }

    /// `CrossOriginStorageHash::MatchesDigest`: whether `digest` is the digest
    /// of this hash. Checks the ingested bytes before they are stored.
    pub fn matches_digest(&self, digest: &[u8]) -> bool {
        match self.algorithm {
            CrossOriginStorageAlgorithm::Sha256 => {
                if digest.len() != SHA256_SIZE {
                    return false;
                }
            }
        }
        hex_encode_lower(digest) == self.value
    }
}

/// The set of origins an entry is shared with, as declared by the storing
/// origin. A request cannot name both `any_origin` and a list of origins.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CrossOriginStorageAccessSpec {
    any_origin: bool,
    allowed_origins: Vec<Origin>,
}

impl CrossOriginStorageAccessSpec {
    /// `CrossOriginStorageAccessSpec::AnyOrigin()`.
    pub fn new_any_origin() -> Self {
        Self {
            any_origin: true,
            allowed_origins: Vec::new(),
        }
    }

    /// `CrossOriginStorageAccessSpec::AllowedOrigins(origins)`.
    pub fn new_allowed_origins(origins: Vec<Origin>) -> Self {
        Self {
            any_origin: false,
            allowed_origins: origins,
        }
    }

    /// `CrossOriginStorageAccessSpec::FromMojo`. Returns `None` when the policy
    /// names too many origins, or an origin that is not a potentially
    /// trustworthy HTTP or HTTPS origin. Duplicates are removed, and the order
    /// of the first occurrences is kept.
    pub fn from_mojo(
        origins_union: &CrossOriginStorageOrigins,
        is_trustworthy: impl Fn(&Origin) -> bool,
    ) -> Option<Self> {
        match origins_union {
            CrossOriginStorageOrigins::AnyOrigin => Some(Self::new_any_origin()),
            CrossOriginStorageOrigins::Origins(origins) => {
                if origins.len() > cos_constants::MAX_TARGET_ORIGINS_LENGTH {
                    return None;
                }
                let mut deduplicated: Vec<Origin> = Vec::with_capacity(origins.len());
                for origin in origins {
                    // Only potentially trustworthy http(s) origins can be named
                    // in sharing grants.
                    let scheme = origin.scheme();
                    if (scheme != b"http" && scheme != b"https") || !is_trustworthy(origin) {
                        return None;
                    }
                    if !deduplicated.contains(origin) {
                        deduplicated.push(origin.clone());
                    }
                }
                Some(Self::new_allowed_origins(deduplicated))
            }
        }
    }

    /// `CrossOriginStorageAccessSpec::any_origin`: whether any origin may read
    /// the entry, subject to the Public Hash List.
    pub fn any_origin(&self) -> bool {
        self.any_origin
    }

    /// `CrossOriginStorageAccessSpec::allowed_origins`: origins that may read the
    /// entry. Empty when [`Self::any_origin`] is true.
    pub fn allowed_origins(&self) -> &[Origin] {
        &self.allowed_origins
    }
}

/// `ParseCrossOriginStorageAllowOriginValue`: the origins of a
/// `Cross-Origin-Storage-Allow-Origin` header value, comma-separated.
///
/// The result is sorted and has no duplicates, as a `base::flat_set` keeps it.
/// Returns an empty set when the value is empty, or when any token is not a
/// valid HTTP or HTTPS URL, has an opaque origin, or is not trustworthy as
/// `is_trustworthy` says. Fails closed.
pub fn parse_cross_origin_storage_allow_origin_value<D: UrlFunctions>(
    deps: &D,
    header_value: &[u8],
    is_trustworthy: impl Fn(&Origin) -> bool,
) -> Vec<Origin> {
    if header_value.is_empty() {
        return Vec::new();
    }
    let mut origins: Vec<Origin> = Vec::new();
    for raw in header_value.split(|&byte| byte == b',') {
        let token = trim_whitespace_ascii(raw);
        if token.is_empty() {
            // SPLIT_WANT_NONEMPTY: empty tokens after trimming are dropped.
            continue;
        }
        let url = GURL::from_bytes(deps, token);
        if !url.is_valid() || (!url.scheme_is(b"http") && !url.scheme_is(b"https")) {
            return Vec::new();
        }
        let origin = Origin::create(deps, &url);
        if origin.opaque() || !is_trustworthy(&origin) {
            return Vec::new();
        }
        origins.push(origin);
    }
    origins.sort();
    origins.dedup();
    origins
}

/// `ParseCrossOriginStorageAllowOrigin`: reads the normalized
/// `Cross-Origin-Storage-Allow-Origin` header of `headers`. Empty when there
/// are no headers or no such header.
pub fn parse_cross_origin_storage_allow_origin<D: UrlFunctions>(
    deps: &D,
    headers: Option<&HttpResponseHeaders>,
    is_trustworthy: impl Fn(&Origin) -> bool,
) -> Vec<Origin> {
    let Some(headers) = headers else {
        return Vec::new();
    };
    let Some(value) = headers.get_normalized_header(b"Cross-Origin-Storage-Allow-Origin") else {
        return Vec::new();
    };
    parse_cross_origin_storage_allow_origin_value(deps, &value, is_trustworthy)
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_http_s1::http_response_headers::Builder;
    use net_http_s1::http_version::HttpVersion;
    use url_parse_s1::Url;

    /// The parser with no IDNA support, which is enough for ASCII hosts.
    fn deps() -> Url<'static> {
        Url::default()
    }

    fn origin(spec: &str) -> Origin {
        Origin::create(&deps(), &url_parse_s1::gurl(spec))
    }

    fn digest_hash(byte: u8) -> CrossOriginStorageHash {
        let text = format!("{byte:02x}").repeat(32);
        CrossOriginStorageHash::create(CrossOriginStorageAlgorithm::Sha256, text.as_bytes())
            .expect("64 lowercase hex characters")
    }

    #[test]
    fn hash_needs_64_lowercase_hex_characters() {
        let good = "ab".repeat(32);
        let hash =
            CrossOriginStorageHash::create(CrossOriginStorageAlgorithm::Sha256, good.as_bytes());
        assert_eq!(hash.as_ref().map(|h| h.value()), Some(good.as_str()));
        assert_eq!(
            hash.map(|h| h.algorithm()),
            Some(CrossOriginStorageAlgorithm::Sha256)
        );
        let upper = "AB".repeat(32);
        let short = "ab".repeat(31) + "a";
        let not_hex = "g".to_owned() + &"b".repeat(63);
        for text in [upper, short, not_hex] {
            assert!(CrossOriginStorageHash::create(
                CrossOriginStorageAlgorithm::Sha256,
                text.as_bytes()
            )
            .is_none());
        }
        assert!(
            CrossOriginStorageHash::create(CrossOriginStorageAlgorithm::Sha256, &[0xff; 64])
                .is_none()
        );
    }

    #[test]
    fn digest_must_be_32_bytes_and_equal() {
        let hash = digest_hash(0xab);
        assert!(hash.matches_digest(&[0xab; 32]));
        assert!(!hash.matches_digest(&[0xab; 31]));
        assert!(!hash.matches_digest(&[0xac; 32]));
    }

    #[test]
    fn any_origin_policy_has_no_origins() {
        let spec =
            CrossOriginStorageAccessSpec::from_mojo(&CrossOriginStorageOrigins::AnyOrigin, |_| {
                true
            })
            .expect("any origin is always valid");
        assert!(spec.any_origin());
        assert!(spec.allowed_origins().is_empty());
    }

    #[test]
    fn listed_origins_are_deduplicated_in_order() {
        let a = origin("https://a.example/");
        let b = origin("https://b.example/");
        let spec = CrossOriginStorageAccessSpec::from_mojo(
            &CrossOriginStorageOrigins::Origins(vec![b.clone(), a.clone(), b.clone()]),
            |_| true,
        )
        .expect("trustworthy origins");
        assert!(!spec.any_origin());
        assert_eq!(spec.allowed_origins(), &[b, a]);
    }

    #[test]
    fn listed_origins_must_be_trustworthy_http_origins() {
        let https = CrossOriginStorageOrigins::Origins(vec![origin("https://a.example/")]);
        assert!(CrossOriginStorageAccessSpec::from_mojo(&https, |_| false).is_none());
        let wss = CrossOriginStorageOrigins::Origins(vec![origin("wss://a.example/")]);
        assert!(CrossOriginStorageAccessSpec::from_mojo(&wss, |_| true).is_none());
    }

    #[test]
    fn more_than_100_origins_are_refused() {
        let many = CrossOriginStorageOrigins::Origins(
            (0..101).map(|_| origin("https://a.example/")).collect(),
        );
        assert!(CrossOriginStorageAccessSpec::from_mojo(&many, |_| true).is_none());
    }

    #[test]
    fn header_value_gives_sorted_origins() {
        let origins = parse_cross_origin_storage_allow_origin_value(
            &deps(),
            b"https://b.example:8443, https://a.example",
            |_| true,
        );
        let serialized: Vec<Vec<u8>> = origins.iter().map(Origin::serialize).collect();
        assert_eq!(
            serialized,
            vec![
                b"https://a.example".to_vec(),
                b"https://b.example:8443".to_vec()
            ]
        );
    }

    #[test]
    fn empty_pieces_are_skipped() {
        let origins = parse_cross_origin_storage_allow_origin_value(
            &deps(),
            b"  ,https://a.example, ",
            |_| true,
        );
        assert_eq!(origins.len(), 1);
    }

    #[test]
    fn one_bad_token_fails_the_whole_header() {
        let empty = Vec::<Origin>::new();
        assert_eq!(
            parse_cross_origin_storage_allow_origin_value(&deps(), b"", |_| true),
            empty
        );
        assert_eq!(
            parse_cross_origin_storage_allow_origin_value(
                &deps(),
                b"https://a.example, not a url",
                |_| true
            ),
            empty
        );
        assert_eq!(
            parse_cross_origin_storage_allow_origin_value(&deps(), b"ftp://a.example", |_| true),
            empty
        );
        assert_eq!(
            parse_cross_origin_storage_allow_origin_value(&deps(), b"https://a.example", |_| false),
            empty
        );
    }

    #[test]
    fn missing_headers_give_no_origins() {
        assert!(parse_cross_origin_storage_allow_origin(&deps(), None, |_| true).is_empty());
    }

    /// Decodes lowercase hex, as `base::HexDecode` does for these tests.
    fn hex_to_bytes(hex: &str) -> Vec<u8> {
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("hex digit"))
            .collect()
    }

    /// `ComputeHashForString` of the C++ test, given the digest as lowercase hex.
    fn hash_for_sha256_hex(digest_hex: &str) -> CrossOriginStorageHash {
        CrossOriginStorageHash::create(CrossOriginStorageAlgorithm::Sha256, digest_hex.as_bytes())
            .expect("64 lowercase hex characters")
    }

    /// SHA-256 of "abc".
    const SHA256_ABC_HEX: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    /// SHA-256 of "xyz".
    const SHA256_XYZ_HEX: &str = "3608bca1e44ea6c4d268eb6db02260269892c0b42b86bbf1e77a6fa16c3c9282";

    #[test]
    fn hash_create_validation() {
        let valid_hex = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

        // Valid 64-character lowercase hex succeeds.
        let valid = CrossOriginStorageHash::create(
            CrossOriginStorageAlgorithm::Sha256,
            valid_hex.as_bytes(),
        )
        .expect("valid hash");
        assert_eq!(valid.algorithm(), CrossOriginStorageAlgorithm::Sha256);
        assert_eq!(valid.value(), valid_hex);

        // Wrong length fails (empty, off-by-one short/long, and non-64).
        let create = |value: &[u8]| {
            CrossOriginStorageHash::create(CrossOriginStorageAlgorithm::Sha256, value)
        };
        assert!(create(b"").is_none());
        assert!(create(b"ba7816").is_none());
        assert!(create("a".repeat(63).as_bytes()).is_none());
        assert!(create("a".repeat(65).as_bytes()).is_none());

        // Uppercase hex characters are rejected.
        let mut uppercase_hex = valid_hex.as_bytes().to_vec();
        uppercase_hex[0] = b'B';
        assert!(create(&uppercase_hex).is_none());

        // Non-hex ASCII boundary characters ('/' before '0', ':' after '9',
        // '`' before 'a', 'g' after 'f') are rejected.
        for invalid_char in *b"/:`g" {
            let mut non_hex = valid_hex.as_bytes().to_vec();
            non_hex[63] = invalid_char;
            assert!(create(&non_hex).is_none());
        }
    }

    #[test]
    fn hash_matches_digest() {
        let hash = hash_for_sha256_hex(SHA256_ABC_HEX);
        let matching_digest = hex_to_bytes(SHA256_ABC_HEX);
        assert!(hash.matches_digest(&matching_digest));

        let other_digest = hex_to_bytes(SHA256_XYZ_HEX);
        assert!(!hash.matches_digest(&other_digest));

        // Wrong digest lengths are rejected.
        assert!(!hash.matches_digest(&[]));
        assert!(!hash.matches_digest(&matching_digest[..31]));
        let mut oversized_digest = matching_digest.clone();
        oversized_digest.push(0);
        assert!(!hash.matches_digest(&oversized_digest));
    }

    #[test]
    fn access_spec_from_mojo() {
        // Wildcard target_origins sets any_origin = true.
        let wildcard_spec =
            CrossOriginStorageAccessSpec::from_mojo(&CrossOriginStorageOrigins::AnyOrigin, |_| {
                true
            })
            .expect("any origin is always valid");
        assert!(wildcard_spec.any_origin());
        assert!(wildcard_spec.allowed_origins().is_empty());

        // Empty origin list succeeds with default (same-site only) visibility.
        let empty_spec = CrossOriginStorageAccessSpec::from_mojo(
            &CrossOriginStorageOrigins::Origins(vec![]),
            |_| true,
        )
        .expect("empty list is valid");
        assert!(!empty_spec.any_origin());
        assert!(empty_spec.allowed_origins().is_empty());

        // Explicit potentially trustworthy http(s) origin list succeeds
        // (including loopback http).
        let https_origin = origin("https://cdn.example.com");
        let localhost_origin = origin("http://localhost:8080");
        let list_spec = CrossOriginStorageAccessSpec::from_mojo(
            &CrossOriginStorageOrigins::Origins(vec![
                https_origin.clone(),
                localhost_origin.clone(),
            ]),
            is_potentially_trustworthy,
        )
        .expect("trustworthy origins");
        assert!(!list_spec.any_origin());
        assert_eq!(
            list_spec.allowed_origins(),
            &[https_origin.clone(), localhost_origin]
        );

        // Duplicate origins within the limit succeed and are deduplicated.
        let duplicate_spec = CrossOriginStorageAccessSpec::from_mojo(
            &CrossOriginStorageOrigins::Origins(vec![
                https_origin.clone();
                cos_constants::MAX_TARGET_ORIGINS_LENGTH
            ]),
            is_potentially_trustworthy,
        )
        .expect("duplicates within the limit are valid");
        assert_eq!(
            duplicate_spec.allowed_origins(),
            std::slice::from_ref(&https_origin)
        );

        // The exact upper bound of distinct origins succeeds.
        let max_origins: Vec<Origin> = (0..cos_constants::MAX_TARGET_ORIGINS_LENGTH)
            .map(|i| origin(&format!("https://site-{i}.test/")))
            .collect();
        let max_spec = CrossOriginStorageAccessSpec::from_mojo(
            &CrossOriginStorageOrigins::Origins(max_origins),
            is_potentially_trustworthy,
        )
        .expect("the upper bound is valid");
        assert_eq!(
            max_spec.allowed_origins().len(),
            cos_constants::MAX_TARGET_ORIGINS_LENGTH
        );

        // Opaque, non-http(s) (`wss:`, `file:`) and untrustworthy (`http:` on a
        // non-loopback host) origins are rejected.
        for invalid_origin in [
            Origin::new(),
            origin("http://cdn.example.com"),
            origin("wss://cdn.example.com"),
            origin("file:///tmp/test.txt"),
        ] {
            assert!(CrossOriginStorageAccessSpec::from_mojo(
                &CrossOriginStorageOrigins::Origins(vec![invalid_origin]),
                is_potentially_trustworthy,
            )
            .is_none());
        }

        // Exceeding the limit is rejected.
        let too_many_origins = CrossOriginStorageOrigins::Origins(vec![
            https_origin;
            cos_constants::MAX_TARGET_ORIGINS_LENGTH
                + 1
        ]);
        assert!(CrossOriginStorageAccessSpec::from_mojo(
            &too_many_origins,
            is_potentially_trustworthy
        )
        .is_none());
    }

    /// The origins of the C++ test are compared as sets: the result is sorted.
    fn sorted(mut origins: Vec<Origin>) -> Vec<Origin> {
        origins.sort();
        origins
    }

    /// `IsOriginPotentiallyTrustworthy` for the origins of these tests: HTTPS,
    /// and HTTP on a loopback host.
    fn is_potentially_trustworthy(origin: &Origin) -> bool {
        origin.scheme() == b"https"
            || (origin.scheme() == b"http"
                && (origin.host() == b"localhost" || origin.host() == b"127.0.0.1"))
    }

    fn parse_value(value: &str) -> Vec<Origin> {
        parse_cross_origin_storage_allow_origin_value(
            &deps(),
            value.as_bytes(),
            is_potentially_trustworthy,
        )
    }

    /// `TEST(CrossOriginStorageTypesTest, ParseCrossOriginStorageAllowOrigin)`.
    #[test]
    fn parse_allow_origin() {
        // Single valid HTTPS origin.
        assert_eq!(
            parse_value("https://a.example.com"),
            sorted(vec![origin("https://a.example.com")])
        );
        assert_eq!(
            parse_value("https://a.example.com:8443"),
            sorted(vec![origin("https://a.example.com:8443")])
        );

        // Multiple comma-separated HTTPS origins.
        assert_eq!(
            parse_value("https://a.example.com, https://b.example.com"),
            sorted(vec![
                origin("https://a.example.com"),
                origin("https://b.example.com"),
            ])
        );

        // Duplicate origins are deduplicated.
        assert_eq!(
            parse_value("https://a.example.com, https://a.example.com"),
            sorted(vec![origin("https://a.example.com")])
        );

        // Leading, trailing, and inter-token ASCII whitespace trimming.
        assert_eq!(
            parse_value("  \t https://a.example.com  ,\n  https://b.example.com \t "),
            sorted(vec![
                origin("https://a.example.com"),
                origin("https://b.example.com"),
            ])
        );

        // Potentially trustworthy loopback HTTP origin is permitted.
        assert_eq!(
            parse_value("http://127.0.0.1:8080"),
            sorted(vec![origin("http://127.0.0.1:8080")])
        );
        assert_eq!(
            parse_value("http://localhost:8080"),
            sorted(vec![origin("http://localhost:8080")])
        );

        // Insecure remote HTTP origin fails closed (returns empty set).
        assert!(parse_value("http://insecure.example.com").is_empty());

        // Wildcard '*' is rejected and fails closed.
        assert!(parse_value("*").is_empty());
        assert!(parse_value("https://a.example.com, *").is_empty());

        // Non-HTTP(S) schemes fail closed.
        assert!(parse_value("ftp://a.example.com").is_empty());
        assert!(parse_value("data:text/plain,hello").is_empty());

        // Malformed URLs fail closed.
        assert!(parse_value("not-a-valid-url").is_empty());
        assert!(parse_value("https://valid.com, not_a_url").is_empty());

        // Empty strings and comma-only values return an empty set.
        assert!(parse_value("").is_empty());
        assert!(parse_value("   ").is_empty());
        assert!(parse_value(",").is_empty());
        assert!(parse_value(",,,  ,  ,").is_empty());

        // Empty tokens between valid entries are ignored.
        assert_eq!(
            parse_value("https://a.example.com, , https://b.example.com"),
            sorted(vec![
                origin("https://a.example.com"),
                origin("https://b.example.com"),
            ])
        );

        // No headers, and headers without the header, give no origins.
        assert!(
            parse_cross_origin_storage_allow_origin(&deps(), None, is_potentially_trustworthy)
                .is_empty()
        );
        let empty_headers = Builder::new(HttpVersion::new(1, 1), b"200 OK").build();
        assert!(parse_cross_origin_storage_allow_origin(
            &deps(),
            Some(empty_headers.as_ref()),
            is_potentially_trustworthy
        )
        .is_empty());

        // Two header lines with the same name are joined, as the normalized
        // header of the C++ class is.
        let multi_headers = Builder::new(HttpVersion::new(1, 1), b"200 OK")
            .add_header(
                b"Cross-Origin-Storage-Allow-Origin",
                b"https://a.example.com",
            )
            .add_header(
                b"Cross-Origin-Storage-Allow-Origin",
                b"https://b.example.com",
            )
            .build();
        assert_eq!(
            parse_cross_origin_storage_allow_origin(
                &deps(),
                Some(multi_headers.as_ref()),
                is_potentially_trustworthy
            ),
            sorted(vec![
                origin("https://a.example.com"),
                origin("https://b.example.com"),
            ])
        );
    }
}
