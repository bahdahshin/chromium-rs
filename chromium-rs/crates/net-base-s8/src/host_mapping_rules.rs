// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `HostMappingRules` from `net/base/host_mapping_rules.h` and
//! `net/base/host_mapping_rules.cc`.
//!
//! The rules map host names, as `MAP <pattern> <host>[:<port>]`, or exclude
//! them, as `EXCLUDE <pattern>`. The patterns are matched with
//! `base::MatchPattern`.
//!
//! Hosts are canonicalized with the IDNA of `net_base_s1::url_util`. The C++
//! calls ICU for that, and the caller supplies an [`Idna`] here, as in the
//! other ports. Hosts that are not valid UTF-8 cannot be canonicalized and are
//! treated as hosts that do not match.

use chromium_base::strings::{match_pattern, trim_ascii_whitespace};
use net_base_s1::url_util::{canonicalize_file_host, canonicalize_host, parse_host_and_port};
use net_base_s2::host_port_pair::HostPortPair;
use third_party_api::icu::Idna;
use url_4::scheme_registry::{get_standard_scheme_type, is_standard_scheme, SchemeType};
use url_s1::url_canon::{CanonHostInfo, Family};
use url_s3::scheme_host_port::SchemeHostPort;

/// `HostMappingRules::RewriteResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RewriteResult {
    /// The value was modified.
    Rewritten,
    /// No rule matched, so the value is unchanged.
    NoMatchingRule,
    /// A rule matched, but its replacement is not valid. The value is unchanged.
    InvalidRewrite,
}

/// `HostMappingRules::MapRule`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct MapRule {
    hostname_pattern: String,
    replacement_hostname: String,
    /// -1 when the rule has no replacement port.
    replacement_port: i32,
}

/// `HostMappingRules::ExclusionRule`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct ExclusionRule {
    hostname_pattern: String,
}

/// Maps host names to other host names, and excludes some from the mapping.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostMappingRules {
    map_rules: Vec<MapRule>,
    exclusion_rules: Vec<ExclusionRule>,
}

/// `base::SplitStringPiece` with `SPLIT_WANT_ALL`, where each piece is trimmed
/// of ASCII whitespace. An empty input has no pieces.
fn split_trimmed(text: &str, separator: char) -> Vec<&str> {
    if text.is_empty() {
        return Vec::new();
    }
    text.split(separator).map(trim_ascii_whitespace).collect()
}

impl HostMappingRules {
    /// Creates an empty set of rules.
    pub fn new() -> Self {
        Self::default()
    }

    /// `RewriteHost`: modifies `host_port` by the first map rule that matches
    /// it. Returns true if `host_port` was modified. An exclusion that matches the
    /// host stops the rewrite.
    pub fn rewrite_host(&self, host_port: &mut HostPortPair) -> bool {
        for map_rule in &self.map_rules {
            // The pattern is something like `www.foo.com`, `*.foo.com`,
            // `www.foo.com:1234` or `*.foo.com:1234`. First match on the host
            // name alone. If that fails, match on the host and port.
            if !match_pattern(host_port.host(), &map_rule.hostname_pattern) {
                let host_port_string = host_port.to_string();
                if !match_pattern(&host_port_string, &map_rule.hostname_pattern) {
                    continue; // This rule does not apply.
                }
            }

            // Check whether the host is excluded.
            for exclusion_rule in &self.exclusion_rules {
                if match_pattern(host_port.host(), &exclusion_rule.hostname_pattern) {
                    return false;
                }
            }

            host_port.set_host(&map_rule.replacement_hostname);
            if map_rule.replacement_port != -1 {
                host_port.set_port(map_rule.replacement_port as u16);
            }
            return true;
        }
        false
    }

    /// `RewriteSchemeHostPort`: rewrites the host and port of `scheme_host_port`
    /// without a round trip through `GURL`. Non-standard schemes have their host
    /// canonicalized first, so that the lower-case rules match it. A scheme that
    /// does not allow ports keeps the port as 0. Invalid or hostless values
    /// return [`RewriteResult::NoMatchingRule`].
    pub fn rewrite_scheme_host_port(
        &self,
        idna: &dyn Idna,
        scheme_host_port: &mut SchemeHostPort,
    ) -> RewriteResult {
        if !scheme_host_port.is_valid() || scheme_host_port.host().is_empty() {
            return RewriteResult::NoMatchingRule;
        }
        let Ok(scheme) = std::str::from_utf8(scheme_host_port.scheme()) else {
            return RewriteResult::NoMatchingRule;
        };
        let Ok(raw_host) = std::str::from_utf8(scheme_host_port.host()) else {
            return RewriteResult::NoMatchingRule;
        };

        let mut host = raw_host.to_owned();
        if !is_standard_scheme(scheme) {
            // Local non-standard schemes are not network URLs. The value keeps
            // uppercase ASCII and percent-encoded characters that are invalid in
            // network hosts. Canonicalize it as a network host before matching.
            let mut input_host_info = CanonHostInfo::default();
            let canonicalized_input_host = canonicalize_host(idna, raw_host, &mut input_host_info);
            if input_host_info.family == Family::Broken || canonicalized_input_host.is_empty() {
                return RewriteResult::NoMatchingRule;
            }
            host = canonicalized_input_host;
        }

        // An IPv6 literal has brackets in the value, and none in the rules.
        if let Some(inner) = host
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        {
            host = inner.to_owned();
        }

        let mut host_port_pair = HostPortPair::new(host, scheme_host_port.port());
        if !self.rewrite_host(&mut host_port_pair) {
            return RewriteResult::NoMatchingRule;
        }
        if host_port_pair.host() == "^NOTFOUND" {
            return RewriteResult::InvalidRewrite;
        }

        let mut host_info = CanonHostInfo::default();
        let host_for_url = host_port_pair.host_for_url();
        let canonicalized_host = if scheme == "file" {
            canonicalize_file_host(idna, &host_for_url, &mut host_info)
        } else {
            canonicalize_host(idna, &host_for_url, &mut host_info)
        };
        if host_info.family == Family::Broken || canonicalized_host.is_empty() {
            return RewriteResult::InvalidRewrite;
        }

        let mut port = host_port_pair.port();
        if get_standard_scheme_type(Some(scheme)) == Some(SchemeType::WithHost) {
            port = 0;
        }

        let rewritten =
            SchemeHostPort::new(idna, scheme.as_bytes(), canonicalized_host.as_bytes(), port);
        if !rewritten.is_valid() {
            return RewriteResult::InvalidRewrite;
        }
        *scheme_host_port = rewritten;
        RewriteResult::Rewritten
    }

    /// `AddRuleFromString`: adds one rule, given as
    ///
    /// ```text
    /// "MAP" <hostname_pattern> <replacement_host> [":" <replacement_port>]
    /// "EXCLUDE" <hostname_pattern>
    /// ```
    ///
    /// The keywords are not case sensitive. Returns true if the rule was parsed
    /// and added.
    pub fn add_rule_from_string(&mut self, rule_string: &str) -> bool {
        let parts = split_trimmed(trim_ascii_whitespace(rule_string), ' ');
        match parts.as_slice() {
            [keyword, pattern] if keyword.eq_ignore_ascii_case("exclude") => {
                self.exclusion_rules.push(ExclusionRule {
                    hostname_pattern: pattern.to_ascii_lowercase(),
                });
                true
            }
            [keyword, pattern, replacement] if keyword.eq_ignore_ascii_case("map") => {
                // Failed parsing of the host and port.
                let Some((replacement_hostname, replacement_port)) =
                    parse_host_and_port(replacement)
                else {
                    return false;
                };
                self.map_rules.push(MapRule {
                    hostname_pattern: pattern.to_ascii_lowercase(),
                    replacement_hostname,
                    replacement_port,
                });
                true
            }
            _ => false,
        }
    }

    /// `SetRulesFromString`: replaces the rules with a comma separated list of
    /// rules. A rule that does not parse is left out.
    pub fn set_rules_from_string(&mut self, rules_string: &str) {
        self.exclusion_rules.clear();
        self.map_rules.clear();
        for rule in split_trimmed(rules_string, ',') {
            // A rule that fails to parse is logged in C++. It is skipped here.
            let _ = self.add_rule_from_string(rule);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_4::scheme_registry::{
        add_local_scheme, add_standard_scheme, enable_non_standard_schemes_for_android_web_view,
        ScopedSchemeRegistryForTests,
    };

    /// An IDNA for hosts of ASCII characters, which lower-cases them as UTS 46
    /// does. ICU is not ported, so a host with other characters has no result.
    struct AsciiIdna;

    impl Idna for AsciiIdna {
        fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
            if host.iter().any(|&unit| unit >= 0x80) {
                return None;
            }
            Some(
                host.iter()
                    .map(|&unit| u16::from((unit as u8).to_ascii_lowercase()))
                    .collect(),
            )
        }
    }

    fn shp(scheme: &str, host: &str, port: u16) -> SchemeHostPort {
        SchemeHostPort::new(&AsciiIdna, scheme.as_bytes(), host.as_bytes(), port)
    }

    fn rules_from(rules: &str) -> HostMappingRules {
        let mut rules_out = HostMappingRules::new();
        rules_out.set_rules_from_string(rules);
        rules_out
    }

    #[test]
    fn set_rules_from_string() {
        let rules = rules_from("map *.com baz , map *.net bar:60, EXCLUDE *.foo.com");

        let mut host_port = HostPortPair::new("test", 1234);
        assert!(!rules.rewrite_host(&mut host_port));
        assert_eq!("test", host_port.host());
        assert_eq!(1234, host_port.port());

        host_port = HostPortPair::new("chrome.net", 80);
        assert!(rules.rewrite_host(&mut host_port));
        assert_eq!("bar", host_port.host());
        assert_eq!(60, host_port.port());

        host_port = HostPortPair::new("crack.com", 80);
        assert!(rules.rewrite_host(&mut host_port));
        assert_eq!("baz", host_port.host());
        assert_eq!(80, host_port.port());

        host_port = HostPortPair::new("wtf.foo.com", 666);
        assert!(!rules.rewrite_host(&mut host_port));
        assert_eq!("wtf.foo.com", host_port.host());
        assert_eq!(666, host_port.port());
    }

    #[test]
    fn port_specific_matching() {
        let rules = rules_from("map *.com:80 baz:111 , map *.com:443 blat:333, EXCLUDE *.foo.com");

        // No match.
        let mut host_port = HostPortPair::new("test.com", 1234);
        assert!(!rules.rewrite_host(&mut host_port));
        assert_eq!("test.com", host_port.host());
        assert_eq!(1234, host_port.port());

        // Match port 80.
        host_port = HostPortPair::new("crack.com", 80);
        assert!(rules.rewrite_host(&mut host_port));
        assert_eq!("baz", host_port.host());
        assert_eq!(111, host_port.port());

        // Match port 443.
        host_port = HostPortPair::new("wtf.com", 443);
        assert!(rules.rewrite_host(&mut host_port));
        assert_eq!("blat", host_port.host());
        assert_eq!(333, host_port.port());

        // Match port 443, but excluded.
        host_port = HostPortPair::new("wtf.foo.com", 443);
        assert!(!rules.rewrite_host(&mut host_port));
        assert_eq!("wtf.foo.com", host_port.host());
        assert_eq!(443, host_port.port());
    }

    #[test]
    fn parse_invalid_rules() {
        let mut rules = HostMappingRules::new();
        assert!(!rules.add_rule_from_string("xyz"));
        assert!(!rules.add_rule_from_string(""));
        assert!(!rules.add_rule_from_string(" "));
        assert!(!rules.add_rule_from_string("EXCLUDE"));
        assert!(!rules.add_rule_from_string("EXCLUDE foo bar"));
        assert!(!rules.add_rule_from_string("INCLUDE"));
        assert!(!rules.add_rule_from_string("INCLUDE x"));
        assert!(!rules.add_rule_from_string("INCLUDE x :10"));
    }

    #[test]
    fn rewrites_scheme_host_port_standard_and_portless_schemes() {
        let mut rules = HostMappingRules::new();
        assert!(rules.add_rule_from_string("MAP initial.test reMapped.TEST:1000"));
        assert!(rules.add_rule_from_string("MAP ipv6.test [1234:5678::000A]"));
        assert!(rules.add_rule_from_string("MAP ipv6port.test [2345:6789::0abc]:1112"));
        assert!(rules.add_rule_from_string("MAP invalid.test invalid/url"));
        assert!(rules.add_rule_from_string("MAP notfound.test ^NOTFOUND"));
        let idna = &AsciiIdna;

        let mut https_shp = shp("https", "initial.test", 443);
        assert_eq!(
            rules.rewrite_scheme_host_port(idna, &mut https_shp),
            RewriteResult::Rewritten
        );
        assert_eq!(https_shp, shp("https", "remapped.test", 1000));

        let mut wss_shp = shp("wss", "initial.test", 222);
        assert_eq!(
            rules.rewrite_scheme_host_port(idna, &mut wss_shp),
            RewriteResult::Rewritten
        );
        assert_eq!(wss_shp, shp("wss", "remapped.test", 1000));

        let mut ipv6_shp = shp("http", "ipv6.test", 80);
        assert_eq!(
            rules.rewrite_scheme_host_port(idna, &mut ipv6_shp),
            RewriteResult::Rewritten
        );
        assert_eq!(ipv6_shp, shp("http", "[1234:5678::a]", 80));

        let mut ipv6_port_shp = shp("http", "ipv6port.test", 111);
        assert_eq!(
            rules.rewrite_scheme_host_port(idna, &mut ipv6_port_shp),
            RewriteResult::Rewritten
        );
        assert_eq!(ipv6_port_shp, shp("http", "[2345:6789::abc]", 1112));

        // Portless standard schemes (for example file://) ignore replacement ports.
        let mut file_shp = shp("file", "initial.test", 0);
        assert_eq!(
            rules.rewrite_scheme_host_port(idna, &mut file_shp),
            RewriteResult::Rewritten
        );
        assert_eq!(file_shp, shp("file", "remapped.test", 0));

        let mut unmapped_shp = shp("https", "other.test", 443);
        assert_eq!(
            rules.rewrite_scheme_host_port(idna, &mut unmapped_shp),
            RewriteResult::NoMatchingRule
        );
        assert_eq!(unmapped_shp, shp("https", "other.test", 443));

        let mut invalid_shp = shp("https", "invalid.test", 443);
        assert_eq!(
            rules.rewrite_scheme_host_port(idna, &mut invalid_shp),
            RewriteResult::InvalidRewrite
        );
        assert_eq!(invalid_shp, shp("https", "invalid.test", 443));

        // Remapping to "^NOTFOUND" is a special case for MappedHostResolver
        // usage. It returns `InvalidRewrite` and leaves the value unmodified.
        let mut notfound_shp = shp("https", "notfound.test", 443);
        assert_eq!(
            rules.rewrite_scheme_host_port(idna, &mut notfound_shp),
            RewriteResult::InvalidRewrite
        );
        assert_eq!(notfound_shp, shp("https", "notfound.test", 443));
    }

    #[test]
    fn rewrites_scheme_host_port_custom_standard_schemes() {
        let _scope = ScopedSchemeRegistryForTests::new();
        add_standard_scheme("customstd", SchemeType::WithHostAndPort).unwrap();
        add_standard_scheme("portlessstd", SchemeType::WithHost).unwrap();

        let mut rules = HostMappingRules::new();
        assert!(rules.add_rule_from_string("MAP initial.test replacement.test"));
        assert!(rules.add_rule_from_string("MAP withport.test replacement.test:1000"));
        let idna = &AsciiIdna;

        // The explicit port on the value must be kept.
        let mut shp_value = shp("customstd", "initial.test", 443);
        assert!(shp_value.is_valid());
        assert_eq!(
            rules.rewrite_scheme_host_port(idna, &mut shp_value),
            RewriteResult::Rewritten
        );
        assert_eq!(shp_value, shp("customstd", "replacement.test", 443));

        let mut with_port_shp = shp("customstd", "withport.test", 100);
        assert!(with_port_shp.is_valid());
        assert_eq!(
            rules.rewrite_scheme_host_port(idna, &mut with_port_shp),
            RewriteResult::Rewritten
        );
        assert_eq!(with_port_shp, shp("customstd", "replacement.test", 1000));

        // Custom standard schemes without ports ignore replacement ports.
        let mut portless_shp = shp("portlessstd", "withport.test", 0);
        assert!(portless_shp.is_valid());
        assert_eq!(
            rules.rewrite_scheme_host_port(idna, &mut portless_shp),
            RewriteResult::Rewritten
        );
        assert_eq!(portless_shp, shp("portlessstd", "replacement.test", 0));
    }

    #[test]
    fn rewrites_local_non_standard_scheme_host_port() {
        let _scope = ScopedSchemeRegistryForTests::new();
        add_local_scheme("localnonstd").unwrap();

        let rules = rules_from(
            "MAP initial.test replacement.test, \
             MAP 1234:5678::a ipv6target.test:9090, \
             MAP notfound.test ^NOTFOUND, \
             MAP *.wild.test wildtarget.test, \
             EXCLUDE skip.wild.test",
        );
        let idna = &AsciiIdna;

        // An unmapped non-standard value must not reach a standard-only path.
        let mut unmapped = shp("localnonstd", "other.test", 80);
        assert!(unmapped.is_valid());
        assert_eq!(
            rules.rewrite_scheme_host_port(idna, &mut unmapped),
            RewriteResult::NoMatchingRule
        );
        assert_eq!(unmapped, shp("localnonstd", "other.test", 80));

        // A mapped non-standard value rewrites the host and keeps the port.
        let mut mapped = shp("localnonstd", "initial.test", 8080);
        assert!(mapped.is_valid());
        assert_eq!(
            rules.rewrite_scheme_host_port(idna, &mut mapped),
            RewriteResult::Rewritten
        );
        assert_eq!(mapped, shp("localnonstd", "replacement.test", 8080));

        // Opaque hosts of non-standard schemes keep uppercase ASCII. It must be
        // canonicalized, so that the lower-case rules match it.
        let mut uppercase_mapped = shp("localnonstd", "Initial.TEST", 8080);
        assert!(uppercase_mapped.is_valid());
        assert_eq!(
            rules.rewrite_scheme_host_port(idna, &mut uppercase_mapped),
            RewriteResult::Rewritten
        );
        assert_eq!(
            uppercase_mapped,
            shp("localnonstd", "replacement.test", 8080)
        );

        let mut uppercase_excluded = shp("localnonstd", "SKIP.WILD.TEST", 8080);
        assert!(uppercase_excluded.is_valid());
        assert_eq!(
            rules.rewrite_scheme_host_port(idna, &mut uppercase_excluded),
            RewriteResult::NoMatchingRule
        );
        assert_eq!(
            uppercase_excluded,
            shp("localnonstd", "SKIP.WILD.TEST", 8080)
        );

        // A canonical IPv6 literal on a local scheme matches the unbracketed rules.
        let mut ipv6_local = shp("localnonstd", "[1234:5678::a]", 80);
        assert!(ipv6_local.is_valid());
        assert_eq!(
            rules.rewrite_scheme_host_port(idna, &mut ipv6_local),
            RewriteResult::Rewritten
        );
        assert_eq!(ipv6_local, shp("localnonstd", "ipv6target.test", 9090));

        let mut notfound = shp("localnonstd", "notfound.test", 80);
        assert!(notfound.is_valid());
        assert_eq!(
            rules.rewrite_scheme_host_port(idna, &mut notfound),
            RewriteResult::InvalidRewrite
        );

        // Hosts that are valid for non-standard schemes but not as network hosts
        // (a percent-encoded '/' or NUL) return `NoMatchingRule`, even under a
        // wildcard rule.
        let wildcard_rules = rules_from("MAP * replacement.test");
        for bad_host in ["foo%2Fbar", "foo%00bar"] {
            let mut broken = shp("localnonstd", bad_host, 80);
            assert!(broken.is_valid());
            assert_eq!(
                wildcard_rules.rewrite_scheme_host_port(idna, &mut broken),
                RewriteResult::NoMatchingRule
            );
            assert_eq!(broken.host(), bad_host.as_bytes());
        }
    }

    #[test]
    fn ignores_invalid_and_hostless_scheme_host_port_with_wildcard_rules() {
        let rules = rules_from("MAP * replacement.test:1000, MAP *:0 replacement.test:1000");
        let idna = &AsciiIdna;

        let mut invalid_shp = SchemeHostPort::default();
        assert!(!invalid_shp.is_valid());
        assert_eq!(
            rules.rewrite_scheme_host_port(idna, &mut invalid_shp),
            RewriteResult::NoMatchingRule
        );
        assert!(!invalid_shp.is_valid());

        // A hostless `file:///` must not gain a network host from a wildcard rule.
        let mut empty_file_shp = shp("file", "", 0);
        assert!(empty_file_shp.is_valid());
        assert!(empty_file_shp.host().is_empty());
        assert_eq!(
            rules.rewrite_scheme_host_port(idna, &mut empty_file_shp),
            RewriteResult::NoMatchingRule
        );
        assert_eq!(empty_file_shp, shp("file", "", 0));

        {
            let _scope = ScopedSchemeRegistryForTests::new();
            add_local_scheme("localnonstd").unwrap();
            let mut empty_local_shp = shp("localnonstd", "", 0);
            assert!(empty_local_shp.is_valid());
            assert!(empty_local_shp.host().is_empty());
            assert_eq!(
                rules.rewrite_scheme_host_port(idna, &mut empty_local_shp),
                RewriteResult::NoMatchingRule
            );
            assert_eq!(empty_local_shp, shp("localnonstd", "", 0));
        }

        {
            // With the Android WebView non-standard schemes enabled, the value
            // drops host and port while it stays valid. A wildcard rule must still
            // return `NoMatchingRule`, not `Rewritten` on an unchanged value.
            let _scope = ScopedSchemeRegistryForTests::new();
            enable_non_standard_schemes_for_android_web_view().unwrap();
            let mut webview_shp = shp("nonstd", "initial.test", 8080);
            assert!(webview_shp.is_valid());
            assert!(webview_shp.host().is_empty());
            assert_eq!(
                rules.rewrite_scheme_host_port(idna, &mut webview_shp),
                RewriteResult::NoMatchingRule
            );
            assert!(webview_shp.host().is_empty());
        }
    }
}
