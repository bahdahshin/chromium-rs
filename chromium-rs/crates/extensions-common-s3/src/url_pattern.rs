// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `extensions/common/url_pattern.{h,cc}`: a pattern that matches URLs, such as
//! `http://*.google.com/*`.
//!
//! The C++ class is `URLPattern`, which is `UrlPattern` here. The parts that
//! need other code are parameters:
//!
//! - The URL parser is [`url_parse_s1::Url`] without IDNA, so a host name that
//!   is not ASCII is invalid, unless [`UrlPattern::parse_with_idna`] is given an
//!   IDNA implementation.
//! - The public suffix graph of the registry checks is a
//!   [`SuffixSet`] argument of [`UrlPattern::matches_effective_tld`] and
//!   [`UrlPattern::matches_single_origin`].
//! - Case-insensitive matching of text that is not ASCII needs the ICU
//!   normalizer and case folding, which are a [`CaseCanonicalizer`] argument
//!   of the `_with_case` methods. The methods without it are case-sensitive,
//!   and never use it.

use chromium_base::escape::{unescape_rule, unescape_url_component};
use chromium_base::strings::{match_pattern, string_to_int};
use content_public_s3::url_constants::CHROME_UI_SCHEME;
use extensions_common_s1::constants::EXTENSION_SCHEME;
use net_base_s1::registry_controlled_domain::{
    host_has_registry_controlled_domain, PrivateRegistryFilter, SuffixSet, UnknownRegistryFilter,
};
use net_base_s1::url_util::canonicalize_host;
use std::cmp::Ordering;
use std::fmt;
use third_party_api::icu::Idna;
use url_4::scheme_registry::is_standard;
use url_4::url_constants::{
    DATA_SCHEME, FILE_SCHEME, FILE_SYSTEM_SCHEME, FTP_SCHEME, HTTPS_SCHEME, HTTP_SCHEME,
    STANDARD_SCHEME_SEPARATOR, UUID_IN_PACKAGE_SCHEME, WSS_SCHEME, WS_SCHEME,
};
use url_parse_s1::Url;
use url_s1::parsed::PORT_UNSPECIFIED;
use url_s1::url_canon::CanonHostInfo;
use url_s2::gurl::GURL;
use url_s3::url_canon_stdurl::default_port_for_scheme;

/// `kAllUrlsPattern`.
pub const ALL_URLS_PATTERN: &str = "<all_urls>";

/// The schemes that are valid for extensions, in the order of
/// `kValidSchemes`. The masks are in the same order.
const VALID_SCHEMES: [&str; 11] = [
    HTTP_SCHEME,
    HTTPS_SCHEME,
    FILE_SCHEME,
    FTP_SCHEME,
    CHROME_UI_SCHEME,
    EXTENSION_SCHEME,
    FILE_SYSTEM_SCHEME,
    WS_SCHEME,
    WSS_SCHEME,
    DATA_SCHEME,
    UUID_IN_PACKAGE_SCHEME,
];

/// `kValidSchemeMasks`.
const VALID_SCHEME_MASKS: [i32; 11] = [
    UrlPattern::SCHEME_HTTP,
    UrlPattern::SCHEME_HTTPS,
    UrlPattern::SCHEME_FILE,
    UrlPattern::SCHEME_FTP,
    UrlPattern::SCHEME_CHROMEUI,
    UrlPattern::SCHEME_EXTENSION,
    UrlPattern::SCHEME_FILESYSTEM,
    UrlPattern::SCHEME_WS,
    UrlPattern::SCHEME_WSS,
    UrlPattern::SCHEME_DATA,
    UrlPattern::SCHEME_UUID_IN_PACKAGE,
];

/// `kParseResultMessages`, in the order of [`ParseResult`].
const PARSE_RESULT_MESSAGES: [&str; 9] = [
    "Success.",
    "Missing scheme separator.",
    "Invalid scheme.",
    "Wrong scheme type.",
    "Host can not be empty.",
    "Invalid host wildcard.",
    "Empty path.",
    "Invalid port.",
    "Invalid host.",
];

/// `kPathSeparator`.
const PATH_SEPARATOR: char = '/';

/// The ICU calls that case-insensitive matching needs: the normalization
/// forms and case folding of `base::i18n` and `icubridge`.
pub trait CaseCanonicalizer {
    /// `Normalize(NFD, text)`.
    fn normalize_nfd(&self, text: &str) -> String;
    /// `base::i18n::FoldCase(text)`.
    fn fold_case(&self, text: &str) -> String;
    /// `Normalize(NFC, text)`.
    fn normalize_nfc(&self, text: &str) -> String;
}

/// The canonical caseless form of `text`: NFD, then case folding, then NFC.
/// This is the equivalent of Unicode Standard D145, as in the C++ `canonicalize`.
pub fn canonical_caseless(icu: &dyn CaseCanonicalizer, text: &str) -> String {
    let nfd = icu.normalize_nfd(text);
    let folded = icu.fold_case(&nfd);
    icu.normalize_nfc(&folded)
}

/// An IDNA implementation that maps no name, so a host that is not ASCII is
/// invalid, as in [`url_parse_s1::Url`] without IDNA.
struct NoIdna;

impl Idna for NoIdna {
    fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
        None
    }
}

/// The case canonicalizer for the matches that never need one. A case-sensitive
/// match does not call it.
struct NoCaseCanonicalizer;

impl CaseCanonicalizer for NoCaseCanonicalizer {
    fn normalize_nfd(&self, text: &str) -> String {
        text.to_owned()
    }
    fn fold_case(&self, text: &str) -> String {
        text.to_owned()
    }
    fn normalize_nfc(&self, text: &str) -> String {
        text.to_owned()
    }
}

/// `URLPattern::ParseResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ParseResult {
    Success = 0,
    MissingSchemeSeparator,
    InvalidScheme,
    WrongSchemeSeparator,
    EmptyHost,
    InvalidHostWildcard,
    EmptyPath,
    InvalidPort,
    InvalidHost,
}

/// `URLPattern::kNumParseResults`.
pub const NUM_PARSE_RESULTS: usize = 9;

/// A pattern that can be used to match URLs. A `UrlPattern` is a very
/// restricted subset of URL syntax:
///
/// ```text
/// <url-pattern> := <scheme>://<host><port><path> | '<all_urls>'
/// <scheme> := '*' | 'http' | 'https' | 'file' | 'ftp' | 'chrome' |
///             'chrome-extension' | 'filesystem'
/// <host> := '*' | <IPv4 address> | [<IPv6 address>] |
///           '*.' <anychar except '/' and '*'>+
/// <port> := [':' ('*' | <port number between 0 and 65535>)]
/// <path> := '/' <any chars>
/// ```
///
/// See the C++ header for examples of valid and invalid patterns.
#[derive(Clone, Debug)]
pub struct UrlPattern {
    /// A bitmask containing the schemes which are considered valid for this
    /// pattern. `SCHEME_ALL` is -1.
    valid_schemes: i32,
    /// True if this is a special-case "<all_urls>" pattern.
    match_all_urls: bool,
    /// The scheme for the pattern.
    scheme: String,
    /// The host without any leading "*" components.
    host: String,
    /// Whether we should match subdomains of the host.
    match_subdomains: bool,
    /// The port, or "*".
    port: String,
    /// The path to match, with the leading slash.
    path: String,
    /// The path with "?" and "\" escaped for use with `match_pattern` against
    /// raw paths.
    raw_path_for_matching: String,
    /// The raw path with percent-encoded characters unescaped, for matching
    /// unescaped UTF-8 paths. It can hold bytes that are not UTF-8.
    utf8_path_for_matching: Vec<u8>,
}

impl UrlPattern {
    /// `SCHEME_NONE`.
    pub const SCHEME_NONE: i32 = 0;
    /// `SCHEME_HTTP`.
    pub const SCHEME_HTTP: i32 = 1 << 0;
    /// `SCHEME_HTTPS`.
    pub const SCHEME_HTTPS: i32 = 1 << 1;
    /// `SCHEME_FILE`.
    pub const SCHEME_FILE: i32 = 1 << 2;
    /// `SCHEME_FTP`.
    pub const SCHEME_FTP: i32 = 1 << 3;
    /// `SCHEME_CHROMEUI`.
    pub const SCHEME_CHROMEUI: i32 = 1 << 4;
    /// `SCHEME_EXTENSION`.
    pub const SCHEME_EXTENSION: i32 = 1 << 5;
    /// `SCHEME_FILESYSTEM`.
    pub const SCHEME_FILESYSTEM: i32 = 1 << 6;
    /// `SCHEME_WS`.
    pub const SCHEME_WS: i32 = 1 << 7;
    /// `SCHEME_WSS`.
    pub const SCHEME_WSS: i32 = 1 << 8;
    /// `SCHEME_DATA`.
    pub const SCHEME_DATA: i32 = 1 << 9;
    /// `SCHEME_UUID_IN_PACKAGE`.
    pub const SCHEME_UUID_IN_PACKAGE: i32 = 1 << 10;
    /// `SCHEME_ALL`: every scheme, including `chrome://` and `about:`. Third-party
    /// extensions should usually not get patterns made this way.
    pub const SCHEME_ALL: i32 = -1;

    /// `URLPattern::IsValidSchemeForExtensions(scheme)`: true if `scheme` is
    /// one of the schemes that extensions can use.
    pub fn is_valid_scheme_for_extensions(scheme: &str) -> bool {
        VALID_SCHEMES.contains(&scheme)
    }

    /// `URLPattern::GetValidSchemeMaskForExtensions()`: the mask of all the
    /// schemes that are valid for extensions.
    pub fn get_valid_scheme_mask_for_extensions() -> i32 {
        VALID_SCHEME_MASKS
            .iter()
            .fold(0, |result, mask| result | mask)
    }

    /// `URLPattern(valid_schemes)`: an empty pattern that accepts the schemes.
    pub fn new(valid_schemes: i32) -> Self {
        Self {
            valid_schemes,
            match_all_urls: false,
            scheme: String::new(),
            host: String::new(),
            match_subdomains: false,
            port: "*".to_owned(),
            path: String::new(),
            raw_path_for_matching: String::new(),
            utf8_path_for_matching: Vec::new(),
        }
    }

    /// `URLPattern(valid_schemes, pattern)`: parses a pattern that is known to
    /// be valid.
    ///
    /// # Panics
    ///
    /// Debug builds panic if parsing fails, as the C++ `DCHECK_EQ` does.
    pub fn with_pattern(valid_schemes: i32, pattern: &str) -> Self {
        let mut result = Self::new(valid_schemes);
        let parse_result = result.parse(pattern);
        debug_assert_eq!(
            ParseResult::Success,
            parse_result,
            "Parsing unexpectedly failed for pattern: {pattern}: {}",
            Self::get_parse_result_string(parse_result)
        );
        result
    }

    /// `Parse(pattern)`: parses the pattern, with the URL parser and no IDNA.
    pub fn parse(&mut self, pattern: &str) -> ParseResult {
        self.parse_with_idna(pattern, &NoIdna)
    }

    /// `Parse(pattern)` with an IDNA implementation for host names that are not
    /// ASCII.
    pub fn parse_with_idna(&mut self, pattern: &str, idna: &dyn Idna) -> ParseResult {
        self.set_match_all_urls(false);
        self.set_match_subdomains(false);
        self.set_port("*");

        // Special case pattern to match every valid URL.
        if pattern == ALL_URLS_PATTERN {
            self.set_match_all_urls(true);
            return ParseResult::Success;
        }

        // Parse out the scheme.
        let mut scheme_end_pos = pattern.find(STANDARD_SCHEME_SEPARATOR);
        let mut has_standard_scheme_separator = true;
        // Some urls also use ':' alone as the scheme separator.
        if scheme_end_pos.is_none() {
            scheme_end_pos = pattern.find(':');
            has_standard_scheme_separator = false;
        }
        let Some(mut scheme_end_pos) = scheme_end_pos else {
            return ParseResult::MissingSchemeSeparator;
        };

        if !self.set_scheme(&pattern[..scheme_end_pos]) {
            return ParseResult::InvalidScheme;
        }

        let standard_scheme = is_standard_scheme(&self.scheme);
        if standard_scheme != has_standard_scheme_separator {
            return ParseResult::WrongSchemeSeparator;
        }

        // Advance past the scheme separator.
        scheme_end_pos += if standard_scheme {
            STANDARD_SCHEME_SEPARATOR.len()
        } else {
            1
        };
        if scheme_end_pos >= pattern.len() {
            return ParseResult::EmptyHost;
        }

        // Parse out the host and path.
        let host_start_pos = scheme_end_pos;
        let path_start_pos;
        if !standard_scheme {
            path_start_pos = host_start_pos;
        } else if self.scheme == FILE_SCHEME {
            match find_from(pattern, host_start_pos, PATH_SEPARATOR) {
                // Allow hostname omission.
                // e.g. file://* is interpreted as file:///*,
                // file://foo* is interpreted as file:///foo*.
                None => path_start_pos = host_start_pos - 1,
                // Ignore hostname if scheme is file://.
                // e.g. file://localhost/foo is equal to file:///foo.
                Some(host_end_pos) => path_start_pos = host_end_pos,
            }
        } else {
            let Some(host_end_pos) = find_from(pattern, host_start_pos, PATH_SEPARATOR) else {
                return ParseResult::EmptyPath;
            };
            // Host is required.
            if host_start_pos == host_end_pos {
                return ParseResult::EmptyHost;
            }
            let host_and_port = &pattern[host_start_pos..host_end_pos];
            let mut port_separator_pos = None;
            if !host_and_port.starts_with('[') {
                // Not IPv6 (either IPv4 or just a normal address).
                port_separator_pos = host_and_port.find(':');
            } else {
                // IPv6.
                let Some(ipv6_host_end_pos) = host_and_port.find(']') else {
                    return ParseResult::InvalidHost;
                };
                if ipv6_host_end_pos == 1 {
                    return ParseResult::EmptyHost;
                }
                if ipv6_host_end_pos < host_and_port.len() - 1 {
                    // The host isn't the only component. Check for a port. This
                    // would require a ':' to follow the closing ']' from the
                    // host.
                    if !host_and_port[ipv6_host_end_pos + 1..].starts_with(':') {
                        return ParseResult::InvalidHost;
                    }
                    port_separator_pos = Some(ipv6_host_end_pos + 1);
                }
            }
            if let Some(separator) = port_separator_pos {
                if !self.set_port(&host_and_port[separator + 1..]) {
                    return ParseResult::InvalidPort;
                }
            }

            // Note: this is the whole string if the port position wasn't found.
            let mut host_piece =
                &host_and_port[..port_separator_pos.unwrap_or(host_and_port.len())];
            if host_piece.is_empty() {
                return ParseResult::EmptyHost;
            }
            if host_piece == "*" {
                self.match_subdomains = true;
                host_piece = "";
            } else if let Some(rest) = host_piece.strip_prefix("*.") {
                if host_piece.len() == 2 {
                    // We don't allow just '*.' as a host.
                    return ParseResult::EmptyHost;
                }
                self.match_subdomains = true;
                host_piece = rest;
            }
            self.host = host_piece.to_owned();
            path_start_pos = host_end_pos;
        }

        self.set_path(&pattern[path_start_pos..]);

        // No other '*' can occur in the host, though. This isn't necessary, but
        // is done as a convenience to developers who might otherwise be confused
        // and think '*' works as a glob in the host.
        if self.host.contains('*') {
            return ParseResult::InvalidHostWildcard;
        }

        if !self.host.is_empty() {
            // If `host` is present (i.e., isn't a wildcard), we need to
            // canonicalize it and strip any trailing dots.
            let mut host_info = CanonHostInfo::default();
            self.host = canonicalize_host(idna, &self.host, &mut host_info);
            if self.host.ends_with('.') {
                self.host = canonicalize_host_for_matching(&self.host).to_owned();
                if self.host.is_empty() {
                    return ParseResult::EmptyHost;
                }
                // Stripping multiple trailing dots can expose an invalid host so
                // we re-canonicalize to catch the failure.
                self.host = canonicalize_host(idna, &self.host, &mut host_info);
            }

            // canonicalize_host() returns an empty string on failure.
            if self.host.is_empty() {
                return ParseResult::InvalidHost;
            }
        }

        // Null characters are not allowed in hosts.
        if self.host.contains('\0') {
            return ParseResult::InvalidHost;
        }

        ParseResult::Success
    }

    /// `valid_schemes()`.
    pub fn valid_schemes(&self) -> i32 {
        self.valid_schemes
    }

    /// `SetValidSchemes(valid_schemes)`.
    pub fn set_valid_schemes(&mut self, valid_schemes: i32) {
        self.valid_schemes = valid_schemes;
    }

    /// `host()`: the host the pattern matches. It is empty if the pattern matches
    /// all hosts. `Parse()` strips any trailing dots from it.
    pub fn host(&self) -> &str {
        &self.host
    }

    /// `SetHost(host)`.
    pub fn set_host(&mut self, host: &str) {
        self.host = host.to_owned();
    }

    /// `match_subdomains()`: whether to match subdomains of `host()`.
    pub fn match_subdomains(&self) -> bool {
        self.match_subdomains
    }

    /// `SetMatchSubdomains(val)`.
    pub fn set_match_subdomains(&mut self, val: bool) {
        self.match_subdomains = val;
    }

    /// `path()`: the path with the leading slash. It can have embedded `*`
    /// characters, which are glob wildcards.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// `SetPath(path)`.
    pub fn set_path(&mut self, path: &str) {
        self.path = path.to_owned();
        self.raw_path_for_matching = self.path.replace('\\', "\\\\").replace('?', "\\?");
        self.utf8_path_for_matching =
            unescape_url_component(self.raw_path_for_matching.as_bytes(), unescape_rule::NORMAL);
    }

    /// `match_all_urls()`: true if this pattern matches all valid URLs.
    pub fn match_all_urls(&self) -> bool {
        self.match_all_urls
    }

    /// `SetMatchAllURLs(val)`. Setting it also sets the scheme to `*`, the host to
    /// empty, and the path to `/*`.
    pub fn set_match_all_urls(&mut self, val: bool) {
        self.match_all_urls = val;
        if val {
            self.match_subdomains = true;
            self.scheme = "*".to_owned();
            self.host.clear();
            self.set_path("/*");
        }
    }

    /// `SetScheme(scheme)`: `*` keeps only the HTTP and HTTPS schemes of the
    /// valid schemes. Returns false if the scheme is not valid.
    pub fn set_scheme(&mut self, scheme: &str) -> bool {
        self.scheme = scheme.to_owned();
        if self.scheme == "*" {
            self.valid_schemes &= Self::SCHEME_HTTP | Self::SCHEME_HTTPS;
        } else if !self.is_valid_scheme(&self.scheme) {
            return false;
        }
        true
    }

    /// `scheme()`: the scheme. Use [`UrlPattern::matches_scheme`] to match, unless
    /// the exact scheme is needed.
    pub fn scheme(&self) -> &str {
        &self.scheme
    }

    /// `IsValidScheme(scheme)`: true if `scheme` can be used in this pattern,
    /// according to `valid_schemes`.
    pub fn is_valid_scheme(&self, scheme: &str) -> bool {
        if self.valid_schemes == Self::SCHEME_ALL {
            return true;
        }
        for (valid_scheme, mask) in VALID_SCHEMES.iter().zip(VALID_SCHEME_MASKS) {
            if scheme == *valid_scheme {
                return self.valid_schemes & mask != 0;
            }
        }
        false
    }

    /// `MatchesURL(test)`: case-sensitive.
    pub fn matches_url(&self, test: &GURL) -> bool {
        self.matches_url_with_case(test, true, &NoCaseCanonicalizer)
    }

    /// `MatchesURL(test, case_sensitive)`. When `case_sensitive` is false, path
    /// matching ignores case with Unicode canonical caseless matching, which uses
    /// `icu`.
    pub fn matches_url_with_case(
        &self,
        test: &GURL,
        case_sensitive: bool,
        icu: &dyn CaseCanonicalizer,
    ) -> bool {
        // Invalid URLs can never match.
        if !test.is_valid() {
            return false;
        }
        let mut test_url = test;
        let has_inner_url = test.inner_url().is_some();
        if let Some(inner) = test.inner_url() {
            if !test.scheme_is_file_system() {
                return false; // The only nested URLs we handle are filesystem URLs.
            }
            test_url = inner;
        }

        // Ensure the scheme matches first, since <all_urls> may not match this URL
        // if the scheme is excluded.
        if !self.matches_scheme_bytes(test_url.scheme()) {
            return false;
        }

        if self.match_all_urls {
            return true;
        }

        // Unless `match_all_urls` is true, the grammar only permits matching URLs
        // with nonempty paths.
        if !test.has_path() {
            return false;
        }

        let mut path_for_request = test.path_for_request();
        if has_inner_url {
            let mut joined = test_url.path().to_vec();
            joined.append(&mut path_for_request);
            path_for_request = joined;
        }
        self.matches_security_origin_helper(test_url)
            && self.matches_path_bytes(&path_for_request, case_sensitive, icu)
    }

    /// `MatchesSecurityOrigin(test)`.
    pub fn matches_security_origin(&self, test: &GURL) -> bool {
        let mut test_url = test;
        if let Some(inner) = test.inner_url() {
            if !test.scheme_is_file_system() {
                return false; // The only nested URLs we handle are filesystem URLs.
            }
            test_url = inner;
        }

        if !self.matches_scheme_bytes(test_url.scheme()) {
            return false;
        }

        if self.match_all_urls {
            return true;
        }

        self.matches_security_origin_helper(test_url)
    }

    /// `MatchesScheme(test)`: true if `test` matches the scheme of the pattern.
    pub fn matches_scheme(&self, test: &str) -> bool {
        if !self.is_valid_scheme(test) {
            return false;
        }
        self.scheme == "*" || test == self.scheme
    }

    /// `MatchesScheme` for a scheme that may not be UTF-8. Such a scheme matches
    /// nothing, since the schemes of GURLs are ASCII.
    fn matches_scheme_bytes(&self, test: &[u8]) -> bool {
        std::str::from_utf8(test).is_ok_and(|test| self.matches_scheme(test))
    }

    /// `MatchesHost(test)` for the text of a host, without IDNA.
    pub fn matches_host(&self, test: &str) -> bool {
        self.matches_host_with_idna(test, &NoIdna)
    }

    /// `MatchesHost(test)` for the text of a host. The host is parsed as a URL,
    /// with `idna` for host names that are not ASCII, so that the test host is
    /// canonicalized as the pattern's host is.
    pub fn matches_host_with_idna(&self, test: &str, idna: &dyn Idna) -> bool {
        let url = GURL::from_bytes(&Url::with_idna(idna), format!("http://{test}/").as_bytes());
        self.matches_host_url(&url)
    }

    /// `MatchesHost(test)` for the host of a URL.
    pub fn matches_host_url(&self, test: &GURL) -> bool {
        // If we're matching subdomains, and we have no host in the match pattern,
        // that means that we're matching all hosts, which means we have a match no
        // matter what the test host is.
        if self.match_subdomains && self.host.is_empty() {
            return true;
        }

        // Strip trailing dots from both the test_host and host_.
        // The canonical host of a GURL is ASCII, so a host that is not UTF-8
        // matches nothing.
        let Ok(test_host_full) = std::str::from_utf8(test.host()) else {
            return false;
        };
        let test_host = canonicalize_host_for_matching(test_host_full);
        let pattern_host = canonicalize_host_for_matching(&self.host);

        // If either host was non-empty before canonicalization but is now empty
        // (e.g., if a host consisted solely of dots), it cannot match.
        if (!self.host.is_empty() && pattern_host.is_empty())
            || (!test_host_full.is_empty() && test_host.is_empty())
        {
            return false;
        }

        // If the hosts are exactly equal, we have a match.
        if test_host == pattern_host {
            return true;
        }

        // Otherwise, we can only match if our match pattern matches subdomains.
        if !self.match_subdomains {
            return false;
        }

        // We don't do subdomain matching against IP addresses, so we can give up
        // now if the test host is an IP address.
        if test.host_is_ip_address(&Url::default()) {
            return false;
        }

        // Check if the test host is a subdomain of our host.
        if test_host.len() <= pattern_host.len() + 1 {
            return false;
        }
        if !test_host.ends_with(pattern_host) {
            return false;
        }
        test_host.as_bytes()[test_host.len() - pattern_host.len() - 1] == b'.'
    }

    /// `MatchesEffectiveTld(private_filter, unknown_filter)`: true if the pattern
    /// matches all the hosts of an effective TLD, such as `*://*.com/*`, or all
    /// hosts. `graph` is the public suffix list.
    ///
    /// This is an expensive method, so use it sparingly.
    pub fn matches_effective_tld(
        &self,
        graph: &dyn SuffixSet,
        private_filter: PrivateRegistryFilter,
        unknown_filter: UnknownRegistryFilter,
    ) -> bool {
        self.matches_effective_tld_with_idna(&NoIdna, graph, private_filter, unknown_filter)
    }

    /// `MatchesEffectiveTld` with an IDNA implementation for the host name.
    pub fn matches_effective_tld_with_idna(
        &self,
        idna: &dyn Idna,
        graph: &dyn SuffixSet,
        private_filter: PrivateRegistryFilter,
        unknown_filter: UnknownRegistryFilter,
    ) -> bool {
        // Check if it matches all urls or is a pattern like http://*/*.
        if self.match_all_urls || (self.match_subdomains && self.host.is_empty()) {
            return true;
        }

        // If this doesn't even match subdomains, it can't possibly be a TLD
        // wildcard.
        if !self.match_subdomains {
            return false;
        }

        let canonical_host = canonicalize_host_for_matching(&self.host);
        if canonical_host.is_empty() {
            return false;
        }

        // If there was more than just a TLD in the host (e.g., *.foobar.com), it
        // doesn't match all hosts in an effective TLD.
        if host_has_registry_controlled_domain(
            idna,
            graph,
            canonical_host,
            unknown_filter,
            private_filter,
        ) {
            return false;
        }

        // At this point the host could either be just a TLD ("com") or some
        // unknown TLD-like string ("notatld"). To disambiguate between them
        // construct a fake URL, and check the registry.
        //
        // If we recognized this TLD, then this is a pattern like *.com, and it
        // matches an effective TLD.
        host_has_registry_controlled_domain(
            idna,
            graph,
            &format!("notatld.{canonical_host}"),
            unknown_filter,
            private_filter,
        )
    }

    /// `MatchesSingleOrigin()`: true if the pattern matches only one origin. The
    /// pattern may have a path. `graph` is the public suffix list.
    pub fn matches_single_origin(&self, graph: &dyn SuffixSet) -> bool {
        // Strictly speaking, the port is part of the origin, but in UrlPattern it
        // defaults to *. It's not very interesting anyway, so leave it out.
        !self.matches_effective_tld(
            graph,
            PrivateRegistryFilter::ExcludePrivateRegistries,
            UnknownRegistryFilter::ExcludeUnknownRegistries,
        ) && self.scheme != "*"
            && !self.match_subdomains
    }

    /// `MatchesPath(test)`: case-sensitive.
    pub fn matches_path(&self, test: &str) -> bool {
        self.matches_path_bytes(test.as_bytes(), true, &NoCaseCanonicalizer)
    }

    /// `MatchesPath(test, case_sensitive)`. When `case_sensitive` is false, the
    /// path matching ignores case, with `icu` for text that is not ASCII.
    pub fn matches_path_with_case(
        &self,
        test: &str,
        case_sensitive: bool,
        icu: &dyn CaseCanonicalizer,
    ) -> bool {
        self.matches_path_bytes(test.as_bytes(), case_sensitive, icu)
    }

    /// `MatchesPort` for a port that is a pattern, which is `*` or a number.
    fn matches_port_pattern(&self, port: &str) -> bool {
        self.port == "*" || self.port == port
    }

    /// `MatchesSecurityOriginHelper(test)`.
    fn matches_security_origin_helper(&self, test: &GURL) -> bool {
        // Ignore hostname if scheme is file://.
        if self.scheme != FILE_SCHEME && !self.matches_host_url(test) {
            return false;
        }
        if !self.matches_port_pattern(&test.effective_int_port(&Url::default()).to_string()) {
            return false;
        }
        true
    }

    /// `SetPort(port)`. Returns false if the port is invalid for the scheme.
    pub fn set_port(&mut self, port: &str) -> bool {
        if is_valid_port_for_scheme(&self.scheme, port) {
            self.port = port.to_owned();
            return true;
        }
        false
    }

    /// `port()`: the port, or `*`.
    pub fn port(&self) -> &str {
        &self.port
    }

    /// `GetAsString()`: the pattern as text.
    pub fn get_as_string(&self) -> String {
        if self.match_all_urls {
            return ALL_URLS_PATTERN.to_owned();
        }

        let standard_scheme = is_standard_scheme(&self.scheme);
        let mut spec = format!(
            "{}{}",
            self.scheme,
            if standard_scheme {
                STANDARD_SCHEME_SEPARATOR
            } else {
                ":"
            }
        );
        if self.scheme != FILE_SCHEME && standard_scheme {
            if self.match_subdomains {
                spec.push('*');
                if !self.host.is_empty() {
                    spec.push('.');
                }
            }
            if !self.host.is_empty() {
                spec.push_str(&self.host);
            }
            if self.port != "*" {
                spec.push(':');
                spec.push_str(&self.port);
            }
        }
        if !self.path.is_empty() {
            spec.push_str(&self.path);
        }
        spec
    }

    /// `OverlapsWith(other)`: true if some URL matches both patterns. This is
    /// symmetrical.
    pub fn overlaps_with(&self, other: &UrlPattern) -> bool {
        if self.match_all_urls() || other.match_all_urls() {
            return true;
        }
        (self.match_any_scheme(&other.get_explicit_schemes())
            || other.match_any_scheme(&self.get_explicit_schemes()))
            && (self.matches_host(other.host()) || other.matches_host(self.host()))
            && (self.matches_port_pattern(other.port()) || other.matches_port_pattern(self.port()))
            && (self.matches_path(strip_trailing_wildcard(other.path()))
                || other.matches_path(strip_trailing_wildcard(self.path())))
    }

    /// `Contains(other)`: true if this pattern matches every URL that `other`
    /// matches. For example, `http://*.google.com` contains `http://www.google.com`.
    pub fn contains(&self, other: &UrlPattern) -> bool {
        // Important: it's not enough to just check match_all_urls(); we also need
        // to make sure that the schemes in this pattern are a superset of those in
        // `other`.
        if self.match_all_urls()
            && (self.valid_schemes & other.valid_schemes) == other.valid_schemes
        {
            return true;
        }
        self.match_all_schemes(&other.get_explicit_schemes())
            && self.matches_host(other.host())
            && (!other.match_subdomains || self.match_subdomains)
            && self.matches_port_pattern(other.port())
            && self.matches_path(strip_trailing_wildcard(other.path()))
    }

    /// `CreateIntersection(other)`: the pattern that matches the URLs that both
    /// patterns match, or `None` if there is none. For example, the intersection
    /// of `http://*.google.com/*` and `*://maps.google.com/*` is
    /// `http://maps.google.com/*`.
    ///
    /// Path intersection is done on a best-effort basis, as in the C++.
    ///
    /// # Panics
    ///
    /// Panics if the intersection cannot be parsed, as the C++ `CHECK_EQ` does.
    pub fn create_intersection(&self, other: &UrlPattern) -> Option<UrlPattern> {
        // Easy case: Schemes don't overlap. Return nullopt.
        let intersection_schemes = if self.valid_schemes == Self::SCHEME_ALL {
            other.valid_schemes
        } else if other.valid_schemes == Self::SCHEME_ALL {
            self.valid_schemes
        } else {
            self.valid_schemes & other.valid_schemes
        };
        if intersection_schemes == Self::SCHEME_NONE {
            return None;
        }

        // In a few cases, we can (mostly) return a copy of one of the patterns.
        // This can happen when either the patterns are identical (possibly
        // excluding valid_schemes), or one of them has match_all_urls() set.
        let copy_source = if self == other || other.match_all_urls() {
            Some(self)
        } else if self.match_all_urls() {
            Some(other)
        } else {
            None
        };
        if let Some(copy_source) = copy_source {
            // Equality checks don't take valid_schemes into account, and schemes
            // can differ in the case of match_all_urls(), so the copy is only
            // returned as it is when the schemes agree.
            if intersection_schemes == copy_source.valid_schemes {
                return Some(copy_source.clone());
            }
            let mut result = UrlPattern::new(intersection_schemes);
            // It is possible for parsing to fail if the intersected scheme mask
            // excludes the scheme present in `copy_source`. In that case the
            // intersection is empty.
            if result.parse(&copy_source.get_as_string()) != ParseResult::Success {
                return None;
            }
            return Some(result);
        }

        // No more easy cases. Go through component by component to find the
        // patterns that intersect.
        let get_intersection = |own_str: &str,
                                other_str: &str,
                                matches_own: fn(&UrlPattern, &str) -> bool,
                                matches_other: fn(&UrlPattern, &str) -> bool|
         -> Option<String> {
            if matches_own(self, other_str) {
                return Some(other_str.to_owned());
            }
            if matches_other(other, own_str) {
                return Some(own_str.to_owned());
            }
            None
        };

        // If any pieces fail to overlap, then there is no intersection.
        let scheme = get_intersection(
            &self.scheme,
            &other.scheme,
            UrlPattern::matches_scheme,
            UrlPattern::matches_scheme,
        )?;
        let host = get_intersection(
            &self.host,
            &other.host,
            UrlPattern::matches_host,
            UrlPattern::matches_host,
        )?;
        let port = get_intersection(
            &self.port,
            &other.port,
            UrlPattern::matches_port_pattern,
            UrlPattern::matches_port_pattern,
        )?;
        let path = get_intersection(
            &self.path,
            &other.path,
            UrlPattern::matches_path,
            UrlPattern::matches_path,
        )?;

        // Only match subdomains if both patterns match subdomains.
        let subdomains = if self.match_subdomains && other.match_subdomains {
            // The host may be empty (e.g., in the case of *://*/*), in which case
            // only '*' is appended instead of '*.'.
            if host.is_empty() {
                "*"
            } else {
                "*."
            }
        } else {
            ""
        };
        let scheme_separator = if is_standard_scheme(&scheme) {
            STANDARD_SCHEME_SEPARATOR
        } else {
            ":"
        };
        let pattern_str = format!("{scheme}{scheme_separator}{subdomains}{host}:{port}{path}");
        let mut pattern = UrlPattern::new(intersection_schemes);
        let result = pattern.parse(&pattern_str);
        // The C++ says this should never fail, and uses a CHECK to find out.
        assert_eq!(ParseResult::Success, result, "{pattern_str}");
        Some(pattern)
    }

    /// `ConvertToExplicitSchemes()`: equivalent patterns that do not use a
    /// wildcard scheme. A pattern with a literal scheme gives one pattern.
    pub fn convert_to_explicit_schemes(&self) -> Vec<UrlPattern> {
        self.get_explicit_schemes()
            .into_iter()
            .map(|explicit_scheme| {
                let mut temp = self.clone();
                temp.set_scheme(&explicit_scheme);
                temp.set_match_all_urls(false);
                temp
            })
            .collect()
    }

    /// `EffectiveHostCompare(a, b)`: true if `a` sorts before `b` by host, with
    /// two `<all_urls>` patterns never before each other.
    pub fn effective_host_compare(a: &UrlPattern, b: &UrlPattern) -> bool {
        if a.match_all_urls && b.match_all_urls {
            return false;
        }
        a.host.as_bytes() < b.host.as_bytes()
    }

    /// `GetParseResultString(parse_result)`: the message for a parse result.
    pub fn get_parse_result_string(parse_result: ParseResult) -> &'static str {
        PARSE_RESULT_MESSAGES[parse_result as usize]
    }

    /// `MatchesAnyScheme(schemes)`: true if any of `schemes` matches.
    fn match_any_scheme(&self, schemes: &[String]) -> bool {
        schemes.iter().any(|scheme| self.matches_scheme(scheme))
    }

    /// `MatchesAllSchemes(schemes)`: true if all of `schemes` match.
    fn match_all_schemes(&self, schemes: &[String]) -> bool {
        schemes.iter().all(|scheme| self.matches_scheme(scheme))
    }

    /// `GetExplicitSchemes()`: the schemes that the pattern covers, without a
    /// wildcard.
    fn get_explicit_schemes(&self) -> Vec<String> {
        let is_wildcard_scheme = self.scheme == "*";
        if !is_wildcard_scheme && !self.match_all_urls && self.is_valid_scheme(&self.scheme) {
            return vec![self.scheme.clone()];
        }

        let mut result = Vec::with_capacity(VALID_SCHEMES.len());
        for (scheme, mask) in VALID_SCHEMES.iter().zip(VALID_SCHEME_MASKS) {
            let is_valid_scheme =
                self.valid_schemes == Self::SCHEME_ALL || (self.valid_schemes & mask) != 0;
            if !is_valid_scheme {
                continue;
            }
            let scheme_matches = is_wildcard_scheme || *scheme == self.scheme;
            if scheme_matches {
                result.push((*scheme).to_owned());
            }
        }
        result
    }

    /// `MatchesPath(test, case_sensitive)` for bytes, which are the path of a
    /// URL and may not be UTF-8.
    fn matches_path_bytes(
        &self,
        test: &[u8],
        case_sensitive: bool,
        icu: &dyn CaseCanonicalizer,
    ) -> bool {
        // Unescape %-encoding. This is important for processing UTF8 matches,
        // where "café.html" would reach this code as "caf%C3%A9.html", and thus
        // doesn't match the path in the manifest via a simple MatchPattern() test.
        // Percent-encodings are case-insensitive, so the unescaping is done even
        // for ASCII.
        let unescaped_test = unescape_url_component(test, unescape_rule::NORMAL);

        // Make the behaviour of OverlapsWith consistent with MatchesURL, which is
        // needed to ensure hosted apps on e.g. 'google.com' also run on
        // 'google.com/'.
        if self.utf8_path_for_matching.len() == unescaped_test.len() + 2
            && self.utf8_path_for_matching.starts_with(&unescaped_test)
            && self.utf8_path_for_matching.ends_with(b"/*")
        {
            return true;
        }

        if case_sensitive {
            // Match the unescaped strings first to handle UTF-8 sequences. If that
            // fails, fall back to matching the raw strings.
            return match_pattern(&unescaped_test, &self.utf8_path_for_matching)
                || match_pattern(test, self.raw_path_for_matching.as_bytes());
        }

        // Check if the pattern matches in a case-insensitive way.
        // Fast path: if both unescaped strings are pure ASCII, Unicode case folding
        // is identical to ASCII lowercasing.
        if unescaped_test.is_ascii() && self.utf8_path_for_matching.is_ascii() {
            let lower_unescaped_test = unescaped_test.to_ascii_lowercase();
            let lower_utf8_path_for_matching = self.utf8_path_for_matching.to_ascii_lowercase();
            if lower_utf8_path_for_matching.len() == lower_unescaped_test.len() + 2
                && lower_utf8_path_for_matching.starts_with(&lower_unescaped_test)
                && lower_utf8_path_for_matching.ends_with(b"/*")
            {
                return true;
            }
            return match_pattern(&lower_unescaped_test, &lower_utf8_path_for_matching)
                || match_pattern(
                    test.to_ascii_lowercase(),
                    self.raw_path_for_matching.to_ascii_lowercase(),
                );
        }

        // Non-ASCII path: try unescaped UTF-8 matching using Unicode canonical
        // caseless matching, provided both strings are valid UTF-8. If either is
        // not UTF-8, it is not converted, as in the C++.
        if let (Ok(test_text), Ok(pattern_text)) = (
            std::str::from_utf8(&unescaped_test),
            std::str::from_utf8(&self.utf8_path_for_matching),
        ) {
            let test_canonical = canonical_caseless(icu, test_text);
            let pattern_canonical = canonical_caseless(icu, pattern_text);
            // Check again for the /* ending with the unescaped, canonical case
            // variants. The lengths are in UTF-16 code units, as in the C++.
            if pattern_canonical.encode_utf16().count() == test_canonical.encode_utf16().count() + 2
                && pattern_canonical.starts_with(&test_canonical)
                && pattern_canonical.ends_with("/*")
            {
                return true;
            }
            if match_pattern(test_canonical.as_bytes(), pattern_canonical.as_bytes()) {
                return true;
            }
        }

        // Fall back to matching the raw strings case-insensitively. This handles
        // percent-encoded non-UTF-8 bytes (like "%E1"), matching them via their
        // ASCII representations.
        let lower_test = test.to_ascii_lowercase();
        let lower_pattern = self.raw_path_for_matching.as_bytes().to_ascii_lowercase();
        if lower_pattern.len() == lower_test.len() + 2
            && lower_pattern.starts_with(&lower_test)
            && lower_pattern.ends_with(b"/*")
        {
            return true;
        }
        match_pattern(&lower_test, lower_pattern)
    }
}

impl Default for UrlPattern {
    /// `URLPattern()`: a pattern that accepts no scheme.
    fn default() -> Self {
        Self::new(Self::SCHEME_NONE)
    }
}

impl PartialEq for UrlPattern {
    /// `operator==`: compares the texts of the patterns.
    fn eq(&self, other: &Self) -> bool {
        self.get_as_string() == other.get_as_string()
    }
}

impl Eq for UrlPattern {}

impl PartialOrd for UrlPattern {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for UrlPattern {
    /// `operator<=>`: compares the texts of the patterns.
    fn cmp(&self, other: &Self) -> Ordering {
        self.get_as_string().cmp(&other.get_as_string())
    }
}

impl fmt::Display for UrlPattern {
    /// `operator<<`: the pattern text in quotes.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "\"{}\"", self.get_as_string())
    }
}

/// `URLPattern::EffectiveHostCompareFunctor`, for ordering patterns by host.
#[derive(Clone, Copy, Debug, Default)]
pub struct EffectiveHostCompareFunctor;

impl EffectiveHostCompareFunctor {
    /// `operator()(a, b)`.
    pub fn call(&self, a: &UrlPattern, b: &UrlPattern) -> bool {
        UrlPattern::effective_host_compare(a, b)
    }
}

/// `URLPatternList`.
pub type UrlPatternList = Vec<UrlPattern>;

/// `IsStandardScheme(scheme)`: `*` is treated as a standard scheme.
fn is_standard_scheme(scheme: &str) -> bool {
    // "*" gets the same treatment as a standard scheme.
    scheme == "*" || is_standard(Some(scheme))
}

/// `IsValidPortForScheme(scheme, port)`.
fn is_valid_port_for_scheme(scheme: &str, port: &str) -> bool {
    if port == "*" {
        return true;
    }
    // Only accept non-wildcard ports if the scheme uses ports.
    if default_port_for_scheme(scheme.as_bytes()) == PORT_UNSPECIFIED {
        return false;
    }
    let Some(parsed_port) = string_to_int::<i32>(port) else {
        return false;
    };
    (0..65536).contains(&parsed_port)
}

/// `StripTrailingWildcard(path)`: the path without a trailing `*`, if there is one.
fn strip_trailing_wildcard(path: &str) -> &str {
    path.strip_suffix('*').unwrap_or(path)
}

/// `CanonicalizeHostForMatching(host)`: the host without its trailing dots.
fn canonicalize_host_for_matching(host: &str) -> &str {
    host.trim_end_matches('.')
}

/// `text.find(needle, start)`, as a position in `text`.
fn find_from(text: &str, start: usize, needle: char) -> Option<usize> {
    text.get(start..)?.find(needle).map(|index| index + start)
}

#[cfg(test)]
mod tests;
