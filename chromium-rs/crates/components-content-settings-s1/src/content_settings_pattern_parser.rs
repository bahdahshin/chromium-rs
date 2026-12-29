// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/content_settings/core/common/content_settings_pattern_parser.h`
//! and `content_settings_pattern_parser.cc`.

use url_4::url_constants::{FILE_SCHEME, HTTPS_SCHEME};
use url_parse_s1::Url;
use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;
use url_s3::url_canon_stdurl::default_port_for_scheme;

use crate::content_settings_pattern::{BuilderInterface, ContentSettingsPattern, PatternParts};

/// The separator between a scheme and the rest of a pattern, `://`.
const STANDARD_SCHEME_SEPARATOR: &str = "://";
const DOMAIN_WILDCARD: &str = "[*.]";
const DOMAIN_WILDCARD_LENGTH: usize = 4;
const HOST_WILDCARD: &str = "*";
const PATH_WILDCARD: &str = "*";
const PORT_WILDCARD: &str = "*";
const SCHEME_WILDCARD: &str = "*";
const URL_PATH_SEPARATOR: char = '/';
const URL_PORT_SEPARATOR: char = ':';

/// Returns `text[start..end]`, or the empty string if the range is not inside
/// `text`.
fn slice(text: &str, start: usize, end: usize) -> &str {
    text.get(start..end).unwrap_or("")
}

/// Parses and prints the pattern specifications of `ContentSettingsPattern`.
pub struct PatternParser;

impl PatternParser {
    /// Parses `pattern_spec` and sets the parts of `builder`. A spec that cannot
    /// be parsed leaves the builder as it is, or makes it invalid.
    pub fn parse(pattern_spec: &str, builder: &mut dyn BuilderInterface) {
        if pattern_spec == "*" {
            builder.with_scheme_wildcard();
            builder.with_domain_wildcard();
            builder.with_port_wildcard();
            return;
        }

        // Initialize components for the individual patterns parts to empty
        // sub-strings.
        let mut scheme_piece = "";
        let mut host_piece = "";
        let mut port_piece = "";
        let mut path_piece = "";

        let mut start: usize = 0;
        let mut current_pos: usize;

        if pattern_spec.is_empty() {
            return;
        }

        // Test if a scheme pattern is in the spec.
        match pattern_spec.find(STANDARD_SCHEME_SEPARATOR) {
            Some(pos) => {
                scheme_piece = slice(pattern_spec, start, pos);
                start = pos + STANDARD_SCHEME_SEPARATOR.len();
                current_pos = start;
            }
            None => {
                current_pos = start;
            }
        }

        if start >= pattern_spec.len() {
            return; // Bad pattern spec.
        }

        // Jump to the end of domain wildcards or an IPv6 addresses. IPv6
        // addresses contain ':'. So first move to the end of an IPv6 address
        // before searching for the ':' that separates the port form the host.
        if pattern_spec.as_bytes().get(current_pos) == Some(&b'[') {
            match slice(pattern_spec, start, pattern_spec.len()).find(']') {
                Some(pos) => current_pos = start + pos,
                None => return, // Bad pattern spec.
            }
        }

        match slice(pattern_spec, current_pos, pattern_spec.len()).find([':', '/']) {
            None => {
                // No port spec found AND no path found.
                current_pos = pattern_spec.len();
                host_piece = slice(pattern_spec, start, current_pos);
                start = current_pos;
            }
            Some(offset) => {
                current_pos += offset;
                let separator = pattern_spec.as_bytes().get(current_pos).copied();
                if separator == Some(b'/') {
                    // Pattern has a path spec.
                    host_piece = slice(pattern_spec, start, current_pos);
                    start = current_pos;
                } else if separator == Some(b':') {
                    // Port spec found.
                    host_piece = slice(pattern_spec, start, current_pos);
                    start = current_pos + 1;
                    if start < pattern_spec.len() {
                        current_pos = match slice(pattern_spec, start, pattern_spec.len())
                            .find(URL_PATH_SEPARATOR)
                        {
                            Some(offset) => start + offset,
                            None => pattern_spec.len(),
                        };
                        port_piece = slice(pattern_spec, start, current_pos);
                        start = current_pos;
                    }
                }
            }
        }

        current_pos = pattern_spec.len();
        if start < current_pos {
            // Pattern has a path spec.
            path_piece = slice(pattern_spec, start, current_pos);
        }

        // Set pattern parts.
        if !scheme_piece.is_empty() {
            if scheme_piece == SCHEME_WILDCARD {
                builder.with_scheme_wildcard();
            } else {
                builder.with_scheme(scheme_piece);
            }
        } else {
            builder.with_scheme_wildcard();
        }

        if !host_piece.is_empty() {
            if host_piece == HOST_WILDCARD {
                if ContentSettingsPattern::is_non_wildcard_domain_non_port_scheme(scheme_piece) {
                    builder.invalid();
                    return;
                }

                builder.with_domain_wildcard();
            } else if let Some(rest) = host_piece.strip_prefix(DOMAIN_WILDCARD) {
                if ContentSettingsPattern::is_non_wildcard_domain_non_port_scheme(scheme_piece) {
                    builder.invalid();
                    return;
                }

                debug_assert_eq!(host_piece.len() - rest.len(), DOMAIN_WILDCARD_LENGTH);
                builder.with_domain_wildcard();
                builder.with_host(rest);
            } else {
                // If the host contains a wildcard symbol then it is invalid.
                if host_piece.contains(HOST_WILDCARD) {
                    builder.invalid();
                    return;
                }
                builder.with_host(host_piece);
            }
        }

        let port_allowed =
            !ContentSettingsPattern::is_non_wildcard_domain_non_port_scheme(scheme_piece)
                && !scheme_piece.eq_ignore_ascii_case(FILE_SCHEME);
        if !port_piece.is_empty() {
            if !port_allowed {
                builder.invalid();
                return;
            }

            if port_piece == PORT_WILDCARD {
                builder.with_port_wildcard();
            } else {
                // Check if the port string represents a valid port.
                if !port_piece.chars().all(|c| c.is_ascii_digit()) {
                    builder.invalid();
                    return;
                }
                // Open item (markusheintz): Check port range.
                builder.with_port(port_piece);
            }
        } else if port_allowed {
            builder.with_port_wildcard();
        }

        if !path_piece.is_empty() {
            if path_piece.get(1..) == Some(PATH_WILDCARD) {
                builder.with_path_wildcard();
            } else {
                builder.with_path(path_piece);
            }
        }
    }

    /// Returns the most compact form of `parts`, as a pattern specification.
    pub fn to_string(parts: &PatternParts) -> String {
        // Return the most compact form to support legacy code and legacy
        // pattern strings.
        if parts.is_scheme_wildcard
            && parts.has_domain_wildcard
            && parts.host.is_empty()
            && parts.is_port_wildcard
        {
            return "*".to_string();
        }

        let mut out = String::new();

        if !parts.is_scheme_wildcard {
            out.push_str(&parts.scheme);
            out.push_str(STANDARD_SCHEME_SEPARATOR);
        }

        if parts.scheme == FILE_SCHEME {
            if parts.is_path_wildcard {
                out.push(URL_PATH_SEPARATOR);
                out.push_str(PATH_WILDCARD);
                return out;
            }
            out.push_str(&parts.path);
            return out;
        }

        if parts.has_domain_wildcard {
            if parts.host.is_empty() {
                out.push_str(HOST_WILDCARD);
            } else {
                out.push_str(DOMAIN_WILDCARD);
            }
        }
        out.push_str(&parts.host);

        if ContentSettingsPattern::is_non_wildcard_domain_non_port_scheme(&parts.scheme) {
            if parts.path.is_empty() {
                out.push(URL_PATH_SEPARATOR);
            } else {
                out.push_str(&parts.path);
            }
            return out;
        }

        if !parts.is_port_wildcard {
            out.push(URL_PORT_SEPARATOR);
            out.push_str(&parts.port);
        }

        out
    }

    /// Returns a valid URL that matches the pattern described by `parts`, or an
    /// empty `GURL` if there is none.
    pub fn to_representative_url(parts: &PatternParts) -> GURL {
        if parts.scheme == FILE_SCHEME {
            if parts.is_path_wildcard {
                return GURL::default();
            }
            return url_parse_s1::gurl(&format!(
                "{FILE_SCHEME}{STANDARD_SCHEME_SEPARATOR}{}",
                parts.path
            ));
        }

        if parts.host.is_empty() {
            return GURL::default();
        }

        let default_port = if parts.is_scheme_wildcard {
            String::new()
        } else {
            default_port_for_scheme(parts.scheme.as_bytes()).to_string()
        };
        let mut r: Replacements<'_, u8> = Replacements::default();

        r.set_host_str(parts.host.as_bytes());

        if !parts.is_scheme_wildcard {
            r.set_scheme_str(parts.scheme.as_bytes());
            r.set_port_str(default_port.as_bytes());
        }

        if !parts.is_port_wildcard {
            r.set_port_str(parts.port.as_bytes());
        }

        let deps = Url::default();
        let base = url_parse_s1::gurl(&format!(
            "{HTTPS_SCHEME}{STANDARD_SCHEME_SEPARATOR}example.com"
        ));
        let url = base.replace_components(&deps, &r);
        debug_assert!(url.is_valid(), "parts: {}", Self::to_string(parts));
        url
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content_settings_pattern::ContentSettingsPattern as Pattern;

    /// Records the calls of the builder, in place of the gmock `MockBuilder`.
    #[derive(Default)]
    struct Recorder {
        calls: Vec<String>,
    }

    impl Recorder {
        fn record(&mut self, call: String) -> &mut dyn BuilderInterface {
            self.calls.push(call);
            self
        }
    }

    impl BuilderInterface for Recorder {
        fn with_port(&mut self, port: &str) -> &mut dyn BuilderInterface {
            self.record(format!("WithPort({port})"))
        }
        fn with_port_wildcard(&mut self) -> &mut dyn BuilderInterface {
            self.record("WithPortWildcard".to_string())
        }
        fn with_host(&mut self, host: &str) -> &mut dyn BuilderInterface {
            self.record(format!("WithHost({host})"))
        }
        fn with_domain_wildcard(&mut self) -> &mut dyn BuilderInterface {
            self.record("WithDomainWildcard".to_string())
        }
        fn with_scheme(&mut self, scheme: &str) -> &mut dyn BuilderInterface {
            self.record(format!("WithScheme({scheme})"))
        }
        fn with_scheme_wildcard(&mut self) -> &mut dyn BuilderInterface {
            self.record("WithSchemeWildcard".to_string())
        }
        fn with_path(&mut self, path: &str) -> &mut dyn BuilderInterface {
            self.record(format!("WithPath({path})"))
        }
        fn with_path_wildcard(&mut self) -> &mut dyn BuilderInterface {
            self.record("WithPathWildcard".to_string())
        }
        fn invalid(&mut self) -> &mut dyn BuilderInterface {
            self.record("Invalid".to_string())
        }
        fn build(&mut self) -> Pattern {
            Pattern::new()
        }
    }

    /// Checks the calls that parsing `spec` makes. Like the gmock expectations,
    /// the order of the calls does not matter.
    fn expect_calls(spec: &str, expected: &[&str]) {
        let mut recorder = Recorder::default();
        PatternParser::parse(spec, &mut recorder);
        let mut calls = recorder.calls;
        calls.sort();
        let mut wanted: Vec<String> = expected.iter().map(|call| call.to_string()).collect();
        wanted.sort();
        assert_eq!(calls, wanted, "spec: {spec}");
    }

    /// The schemes that `components_test_suite.cc` registers.
    fn set_test_schemes() {
        Pattern::set_non_wildcard_domain_non_port_schemes(&[
            "chrome-extension",
            "chrome-search",
            "chrome",
            "chrome-untrusted",
            "devtools",
            "isolated-app",
        ]);
    }

    #[test]
    fn parse_patterns() {
        expect_calls(
            "*",
            &[
                "WithSchemeWildcard",
                "WithDomainWildcard",
                "WithPortWildcard",
            ],
        );
        expect_calls(
            "http://www.youtube.com:8080",
            &[
                "WithScheme(http)",
                "WithHost(www.youtube.com)",
                "WithPort(8080)",
            ],
        );
        expect_calls(
            "*://www.gmail.com:80",
            &[
                "WithSchemeWildcard",
                "WithHost(www.gmail.com)",
                "WithPort(80)",
            ],
        );
        expect_calls(
            "http://www.gmail.com:*",
            &[
                "WithScheme(http)",
                "WithHost(www.gmail.com)",
                "WithPortWildcard",
            ],
        );
        expect_calls(
            "http://[*.]google.com:80",
            &[
                "WithScheme(http)",
                "WithDomainWildcard",
                "WithHost(google.com)",
                "WithPort(80)",
            ],
        );
        expect_calls(
            "https://[::1]:8080",
            &["WithScheme(https)", "WithHost([::1])", "WithPort(8080)"],
        );
        expect_calls(
            "http://127.0.0.1:8080",
            &["WithScheme(http)", "WithHost(127.0.0.1)", "WithPort(8080)"],
        );
        // Test valid pattern short forms.
        expect_calls(
            "www.youtube.com:8080",
            &[
                "WithSchemeWildcard",
                "WithHost(www.youtube.com)",
                "WithPort(8080)",
            ],
        );
        expect_calls(
            "www.youtube.com",
            &[
                "WithSchemeWildcard",
                "WithHost(www.youtube.com)",
                "WithPortWildcard",
            ],
        );
        expect_calls(
            "[*.]youtube.com",
            &[
                "WithSchemeWildcard",
                "WithDomainWildcard",
                "WithHost(youtube.com)",
                "WithPortWildcard",
            ],
        );
        // Test invalid patterns.
        expect_calls("*youtube.com", &["WithSchemeWildcard", "Invalid"]);
        expect_calls("*.youtube.com", &["WithSchemeWildcard", "Invalid"]);
        expect_calls("www.youtube.com*", &["WithSchemeWildcard", "Invalid"]);
    }

    #[test]
    fn superfluous_dot_after_domain_wildcard_is_invalid() {
        for spec in ["[*.].youtube.com", "[*.]%2Eyoutube.com"] {
            let mut builder = Pattern::create_builder();
            PatternParser::parse(spec, builder.as_mut());
            assert!(!builder.build().is_valid(), "spec: {spec}");
        }
    }

    #[test]
    fn parse_file_patterns() {
        expect_calls(
            "file:///foo/bar/test.html",
            &["WithScheme(file)", "WithPath(/foo/bar/test.html)"],
        );
        expect_calls("file://*", &["WithScheme(file)", "WithDomainWildcard"]);
        expect_calls(
            "file://*/",
            &["WithScheme(file)", "WithDomainWildcard", "WithPath(/)"],
        );
        expect_calls(
            "file://*/*",
            &["WithScheme(file)", "WithDomainWildcard", "WithPathWildcard"],
        );
        expect_calls("file:///*", &["WithScheme(file)", "WithPathWildcard"]);
        // Invalid file patterns.
        expect_calls("file://**", &["WithScheme(file)", "Invalid"]);
        expect_calls(
            "file://foo:123",
            &["WithScheme(file)", "WithHost(foo)", "Invalid"],
        );
        expect_calls(
            "file://foo:*",
            &["WithScheme(file)", "WithHost(foo)", "Invalid"],
        );
    }

    #[test]
    fn parse_chrome_patterns() {
        // chrome-extension://, chrome-search:// and isolated-app:// are
        // non-domain wildcard non-port schemes, and chrome-not-search:// is not.
        set_test_schemes();

        expect_calls(
            "chrome-extension://peoadpeiejnhkmpaakpnompolbglelel/",
            &[
                "WithScheme(chrome-extension)",
                "WithHost(peoadpeiejnhkmpaakpnompolbglelel)",
                "WithPath(/)",
            ],
        );
        expect_calls(
            "chrome-search://local-ntp/local-ntp.html",
            &[
                "WithScheme(chrome-search)",
                "WithHost(local-ntp)",
                "WithPath(/local-ntp.html)",
            ],
        );
        expect_calls(
            "isolated-app://pt2jysa7yu326m2cbu5mce4rrajvguagronrsqwn5dhbaris6eaaaaic/",
            &[
                "WithScheme(isolated-app)",
                "WithHost(pt2jysa7yu326m2cbu5mce4rrajvguagronrsqwn5dhbaris6eaaaaic)",
                "WithPath(/)",
            ],
        );
        // Not a non-domain wildcard non-port scheme implies a port is parsed.
        expect_calls(
            "chrome-not-search://local-ntp/local-ntp.html",
            &[
                "WithScheme(chrome-not-search)",
                "WithHost(local-ntp)",
                "WithPath(/local-ntp.html)",
                "WithPortWildcard",
            ],
        );
    }

    #[test]
    fn parse_invalid_non_domain_wildcard_non_port_patterns() {
        set_test_schemes();

        // Domain wildcard for scheme without domain wildcards.
        expect_calls(
            "chrome-search://*/local-ntp.html",
            &["WithScheme(chrome-search)", "Invalid"],
        );
        // Domain wildcard for scheme without domain wildcards.
        expect_calls(
            "chrome-search://*local-ntp/local-ntp.html",
            &["WithScheme(chrome-search)", "Invalid"],
        );
        // Port for scheme without ports.
        expect_calls(
            "chrome-search://local-ntp:65535/local-ntp.html",
            &[
                "WithScheme(chrome-search)",
                "WithHost(local-ntp)",
                "Invalid",
            ],
        );
        // Port wildcard for scheme without ports.
        expect_calls(
            "chrome-search://local-ntp:*/local-ntp.html",
            &[
                "WithScheme(chrome-search)",
                "WithHost(local-ntp)",
                "Invalid",
            ],
        );
    }

    #[test]
    fn serialize_patterns() {
        set_test_schemes();
        let mut parts = PatternParts {
            scheme: "http".to_string(),
            host: "www.youtube.com".to_string(),
            port: "8080".to_string(),
            ..PatternParts::default()
        };
        assert_eq!(
            "http://www.youtube.com:8080",
            PatternParser::to_string(&parts)
        );

        parts = PatternParts {
            scheme: "file".to_string(),
            path: "/foo/bar/test.html".to_string(),
            ..PatternParts::default()
        };
        assert_eq!(
            "file:///foo/bar/test.html",
            PatternParser::to_string(&parts)
        );

        parts = PatternParts {
            scheme: "file".to_string(),
            path: String::new(),
            is_path_wildcard: true,
            ..PatternParts::default()
        };
        assert_eq!("file:///*", PatternParser::to_string(&parts));

        parts = PatternParts {
            scheme: "chrome-search".to_string(),
            host: "local-ntp".to_string(),
            ..PatternParts::default()
        };
        assert_eq!(
            "chrome-search://local-ntp/",
            PatternParser::to_string(&parts)
        );

        parts = PatternParts {
            scheme: "chrome-extension".to_string(),
            host: "peoadpeiejnhkmpaakpnompolbglelel".to_string(),
            ..PatternParts::default()
        };
        assert_eq!(
            "chrome-extension://peoadpeiejnhkmpaakpnompolbglelel/",
            PatternParser::to_string(&parts)
        );
    }

    #[test]
    fn idempotency_of_canonicalization() {
        set_test_schemes();
        let pattern_specs = [
            "abc",
            "https://chromium.org",
            "file:///foo/",
            "file:///foo/:/bar/:/baz",
            "https://foo/:/bar/:/baz",
            "file://:/path",
            "file://:/:", // crbug.com/1196591
            "file:///C:/Users/a.txt",
            "filE:///foo/", // crbug.com/1323130
        ];

        for spec in pattern_specs {
            let mut builder = Pattern::create_builder();
            PatternParser::parse(spec, builder.as_mut());
            let pattern = builder.build();
            assert!(pattern.is_valid(), "spec: {spec}");
            let canonical = pattern.to_string();

            let mut builder2 = Pattern::create_builder();
            PatternParser::parse(&canonical, builder2.as_mut());
            let pattern2 = builder2.build();
            assert!(pattern2.is_valid(), "spec: {spec}");
            let canonical2 = pattern2.to_string();

            assert_eq!(canonical, canonical2, "spec: {spec}");
            assert_eq!(
                pattern.compare(&pattern2),
                crate::content_settings_pattern::Relation::Identity,
                "spec: {spec}"
            );
        }
    }
}
