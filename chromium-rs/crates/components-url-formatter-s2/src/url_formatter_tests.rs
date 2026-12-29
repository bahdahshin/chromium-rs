// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `url_formatter_unittest.cc`.
//!
//! The rows of the FormatUrl table whose input has an `xn--` label are not
//! here. Those need the IDN spoof checker and ICU, see the crate documentation.

use std::collections::BTreeSet;

use chromium_base::escape::unescape_rule;
use components_regional_capabilities_s1::url_env::UrlEnv;
use components_sync_s3::idn_spoof_checker_types::{
    IdnSpoofCheckerResult, SkeletonType, TopDomainEntry,
};
use net_base_s1::registry_controlled_domain::RuleList;
use third_party_api::icu::Idna;
use url_4::component::Component;
use url_s1::parsed::Parsed;
use url_s2::gurl::GURL;

use crate::offset_adjuster::{Adjustments, NPOS};
use crate::url_formatter::{
    format_url, format_url_with_adjustments, format_url_with_offsets,
    strip_www_from_host_component, FormatUrlTypes, FormatterEnv, IdnSpoofChecker, Skeletons, Uidna,
    FORMAT_URL_OMIT_DEFAULTS, FORMAT_URL_OMIT_FILE_SCHEME, FORMAT_URL_OMIT_HTTP,
    FORMAT_URL_OMIT_HTTPS, FORMAT_URL_OMIT_MAIL_TO_SCHEME, FORMAT_URL_OMIT_NOTHING,
    FORMAT_URL_OMIT_TRAILING_SLASH_ON_BARE_HOSTNAME, FORMAT_URL_OMIT_TRIVIAL_SUBDOMAINS,
    FORMAT_URL_OMIT_USERNAME_PASSWORD, FORMAT_URL_TRIM_AFTER_HOST,
};

/// The URL parser's IDNA, for ASCII hosts only. The tests that need IDNA are
/// not ported.
struct AsciiIdna;

impl Idna for AsciiIdna {
    fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
        host.iter().all(|&c| c < 0x80).then(|| host.to_vec())
    }
}

/// The IDN spoof checker, which is not ported. The ported rows never reach it,
/// because their hosts have no `xn--` label.
struct NoIdnSpoofChecker;

impl IdnSpoofChecker for NoIdnSpoofChecker {
    fn safe_to_display_as_unicode(
        &self,
        _label: &[u16],
        _top_level_domain: &[u8],
        _top_level_domain_unicode: &[u16],
    ) -> IdnSpoofCheckerResult {
        IdnSpoofCheckerResult::None
    }

    fn get_similar_top_domain(&self, _host: &[u16]) -> TopDomainEntry {
        TopDomainEntry::default()
    }

    fn get_skeletons(&self, _host: &[u16]) -> Skeletons {
        BTreeSet::new()
    }

    fn is_top_domain(&self, _url: &GURL) -> bool {
        false
    }

    fn is_domain_and_registry_a_top_domain(&self, _domain_and_registry: &str) -> bool {
        false
    }

    fn lookup_skeleton_in_top_domains(
        &self,
        _skeleton: &str,
        _skeleton_type: SkeletonType,
    ) -> TopDomainEntry {
        TopDomainEntry::default()
    }

    fn maybe_remove_diacritics(&self, host: &[u16]) -> Vec<u16> {
        host.to_vec()
    }
}

/// ICU's UIDNA, which is not ported. It never converts a label, so an `xn--`
/// label stays as it is.
struct NoUidna;

impl Uidna for NoUidna {
    fn label_to_unicode(&self, _label: &[u16]) -> Option<Vec<u16>> {
        None
    }
}

/// The public suffixes that the tests need.
fn suffixes() -> RuleList {
    RuleList::new(&["com", "org", "uk", "co.uk"], &["appspot.com"])
}

/// A URL from a `&str`, as `GURL(const char*)` does.
fn gurl(env: &UrlEnv<'_>, spec: &str) -> GURL {
    env.gurl(spec.as_bytes())
}

/// `base::UTF8ToUTF16` for the outputs of the tests.
fn utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

struct UrlTestData {
    description: &'static str,
    input: &'static [u8],
    format_types: FormatUrlTypes,
    escape_rules: u32,
    output: &'static str,
    prefix_len: usize,
}

fn with_env<R>(f: impl FnOnce(&FormatterEnv<'_>) -> R) -> R {
    let idna = AsciiIdna;
    let rules = suffixes();
    let url = UrlEnv::new(&idna, &rules);
    let idn = NoIdnSpoofChecker;
    let uidna = NoUidna;
    f(&FormatterEnv {
        url,
        idn: &idn,
        uidna: &uidna,
    })
}

#[test]
fn format_url_table() {
    with_env(|env| {
        let default_format_type = FORMAT_URL_OMIT_USERNAME_PASSWORD;
        let tests = [
        UrlTestData {
            description: "Empty URL",
            input: b"",
            format_types: default_format_type,
            escape_rules: unescape_rule::NORMAL,
            output: "",
            prefix_len: 0,
        },
        UrlTestData {
            description: "Simple URL",
            input: b"http://www.google.com/",
            format_types: default_format_type,
            escape_rules: unescape_rule::NORMAL,
            output: "http://www.google.com/",
            prefix_len: 7,
        },
        UrlTestData {
            description: "With a port number and a reference",
            input: b"http://www.google.com:8080/#\xE3\x82\xB0",
            format_types: default_format_type,
            escape_rules: unescape_rule::NORMAL,
            output: "http://www.google.com:8080/#\u{30B0}",
            prefix_len: 7,
        },
        UrlTestData {
            description: "With username and password, omit_username_password=false",
            input: b"http://user:passwd@example.com/foo",
            format_types: FORMAT_URL_OMIT_NOTHING,
            escape_rules: unescape_rule::NORMAL,
            output: "http://user:passwd@example.com/foo",
            prefix_len: 19,
        },
        UrlTestData {
            description: "With username and password, omit_username_password=true",
            input: b"http://user:passwd@example.com/foo",
            format_types: default_format_type,
            escape_rules: unescape_rule::NORMAL,
            output: "http://example.com/foo",
            prefix_len: 7,
        },
        UrlTestData {
            description: "With username and no password",
            input: b"http://user@example.com/foo",
            format_types: default_format_type,
            escape_rules: unescape_rule::NORMAL,
            output: "http://example.com/foo",
            prefix_len: 7,
        },
        UrlTestData {
            description: "Just '@' without username and password",
            input: b"http://@example.com/foo",
            format_types: default_format_type,
            escape_rules: unescape_rule::NORMAL,
            output: "http://example.com/foo",
            prefix_len: 7,
        },
        UrlTestData {
            description: "mailto:, omit_username_password=true",
            input: b"mailto:foo@example.com",
            format_types: default_format_type,
            escape_rules: unescape_rule::NORMAL,
            output: "mailto:foo@example.com",
            prefix_len: 7,
        },
        UrlTestData {
            description: "Unescape normally with BiDi control character",
            input: b"http://example.com/%E2%80%AEabc?q=%E2%80%8Fxy",
            format_types: default_format_type,
            escape_rules: unescape_rule::NORMAL,
            output: "http://example.com/%E2%80%AEabc?q=%E2%80%8Fxy",
            prefix_len: 7,
        },
        UrlTestData {
            description: "Unescape normally including unescape spaces",
            input: b"http://www.google.com/search?q=Hello%20World",
            format_types: default_format_type,
            escape_rules: unescape_rule::SPACES,
            output: "http://www.google.com/search?q=Hello World",
            prefix_len: 7,
        },
        UrlTestData {
            description: "Preserve %2D in text fragment directive with NORMAL unescaping",
            input: b"https://example.com/some/path/#:~:text=some%2Dterm%20space_value",
            format_types: default_format_type,
            escape_rules: unescape_rule::NORMAL,
            output: "https://example.com/some/path/#:~:text=some%2Dterm%20space_value",
            prefix_len: 8,
        },
        UrlTestData {
            description: "Preserve %2D in text fragment directive with SPACES unescaping",
            input: b"https://example.com/some/path/#:~:text=some%2Dterm%20space_value",
            format_types: default_format_type,
            escape_rules: unescape_rule::NORMAL | unescape_rule::SPACES,
            output: "https://example.com/some/path/#:~:text=some%2Dterm space_value",
            prefix_len: 8,
        },
        UrlTestData {
            description: "Preserve lowercase %2d and multiple escapes in text fragment directive",
            input: b"https://example.com/some/path/#:~:text=a%2db%2Dc%2dd",
            format_types: default_format_type,
            escape_rules: unescape_rule::NORMAL,
            output: "https://example.com/some/path/#:~:text=a%2db%2Dc%2dd",
            prefix_len: 8,
        },
        UrlTestData {
            description: "Preserve %2D next to non-ASCII in text fragment directive with NORMAL",
            input: b"https://example.com/some/path/#:~:text=%E3%82%B0%2D%E3%82%B0",
            format_types: default_format_type,
            escape_rules: unescape_rule::NORMAL,
            output: "https://example.com/some/path/#:~:text=\u{30B0}%2D\u{30B0}",
            prefix_len: 8,
        },
        UrlTestData {
            description: "Unescape %2D before :~: and in non-text directives, preserve in text=",
            input: b"https://example.com/some/path/#sec%2D1:~:other=a%2Db&text=prefix-,some%2Dterm%20space_value,-suffix&other2=c%2Dd&text=second%2D2",
            format_types: default_format_type,
            escape_rules: unescape_rule::NORMAL,
            output: "https://example.com/some/path/#sec-1:~:other=a-b&text=prefix-,some%2Dterm%20space_value,-suffix&other2=c-d&text=second%2D2",
            prefix_len: 8,
        },
        UrlTestData {
            description: "Preserve %2D with empty directives around text= directives",
            input: b"https://example.com/some/path/#:~:&text=a%2Db&&other=c%2Dd&text=e%2Df&",
            format_types: default_format_type,
            escape_rules: unescape_rule::NORMAL,
            output: "https://example.com/some/path/#:~:&text=a%2Db&&other=c-d&text=e%2Df&",
            prefix_len: 8,
        },
        UrlTestData {
            description: "Text fragment directive without %2D still unescapes other sequences",
            input: b"https://example.com/some/path/#:~:text=%E3%82%B0%20z",
            format_types: default_format_type,
            escape_rules: unescape_rule::NORMAL | unescape_rule::SPACES,
            output: "https://example.com/some/path/#:~:text=\u{30B0} z",
            prefix_len: 8,
        },
        UrlTestData {
            description: "unescape=true with some special characters",
            input: b"http://user%3A:%40passwd@example.com/foo%3Fbar?q=b%26z",
            format_types: FORMAT_URL_OMIT_NOTHING,
            escape_rules: unescape_rule::NORMAL,
            output: "http://user%3A:%40passwd@example.com/foo%3Fbar?q=b%26z",
            prefix_len: 25,
        },
        UrlTestData {
            description: "omit http",
            input: b"http://www.google.com/",
            format_types: FORMAT_URL_OMIT_HTTP,
            escape_rules: unescape_rule::NORMAL,
            output: "www.google.com/",
            prefix_len: 0,
        },
        UrlTestData {
            description: "omit http on bare scheme",
            input: b"http://",
            format_types: FORMAT_URL_OMIT_DEFAULTS,
            escape_rules: unescape_rule::NORMAL,
            output: "",
            prefix_len: 0,
        },
        UrlTestData {
            description: "omit http with user name",
            input: b"http://user@example.com/foo",
            format_types: FORMAT_URL_OMIT_DEFAULTS,
            escape_rules: unescape_rule::NORMAL,
            output: "example.com/foo",
            prefix_len: 0,
        },
        UrlTestData {
            description: "omit http with https",
            input: b"https://www.google.com/",
            format_types: FORMAT_URL_OMIT_HTTP,
            escape_rules: unescape_rule::NORMAL,
            output: "https://www.google.com/",
            prefix_len: 8,
        },
        UrlTestData {
            description: "omit http starts with ftp.",
            input: b"http://ftp.google.com/",
            format_types: FORMAT_URL_OMIT_HTTP,
            escape_rules: unescape_rule::NORMAL,
            output: "http://ftp.google.com/",
            prefix_len: 7,
        },
        UrlTestData {
            description: "omit file",
            input: b"file:///Users/homedirname/folder/file.pdf/",
            format_types: FORMAT_URL_OMIT_FILE_SCHEME,
            escape_rules: unescape_rule::NORMAL,
            output: "/Users/homedirname/folder/file.pdf/",
            prefix_len: 0,
        },
        UrlTestData {
            description: "omit mailto",
            input: b"mailto:foo@bar.com",
            format_types: FORMAT_URL_OMIT_MAIL_TO_SCHEME,
            escape_rules: unescape_rule::NORMAL,
            output: "foo@bar.com",
            prefix_len: 0,
        },
        UrlTestData {
            description: "omit slash when it's the entire path",
            input: b"http://www.google.com/",
            format_types: FORMAT_URL_OMIT_TRAILING_SLASH_ON_BARE_HOSTNAME,
            escape_rules: unescape_rule::NORMAL,
            output: "http://www.google.com",
            prefix_len: 7,
        },
        UrlTestData {
            description: "omit slash when there's a ref",
            input: b"http://www.google.com/#ref",
            format_types: FORMAT_URL_OMIT_TRAILING_SLASH_ON_BARE_HOSTNAME,
            escape_rules: unescape_rule::NORMAL,
            output: "http://www.google.com/#ref",
            prefix_len: 7,
        },
        UrlTestData {
            description: "omit slash when there's a query",
            input: b"http://www.google.com/?",
            format_types: FORMAT_URL_OMIT_TRAILING_SLASH_ON_BARE_HOSTNAME,
            escape_rules: unescape_rule::NORMAL,
            output: "http://www.google.com/?",
            prefix_len: 7,
        },
        UrlTestData {
            description: "omit slash when it's not the entire path",
            input: b"http://www.google.com/foo",
            format_types: FORMAT_URL_OMIT_TRAILING_SLASH_ON_BARE_HOSTNAME,
            escape_rules: unescape_rule::NORMAL,
            output: "http://www.google.com/foo",
            prefix_len: 7,
        },
        UrlTestData {
            description: "omit slash for nonstandard URLs",
            input: b"data:/",
            format_types: FORMAT_URL_OMIT_TRAILING_SLASH_ON_BARE_HOSTNAME,
            escape_rules: unescape_rule::NORMAL,
            output: "data:/",
            prefix_len: 5,
        },
        UrlTestData {
            description: "omit slash for file URLs",
            input: b"file:///",
            format_types: FORMAT_URL_OMIT_TRAILING_SLASH_ON_BARE_HOSTNAME,
            escape_rules: unescape_rule::NORMAL,
            output: "file:///",
            prefix_len: 7,
        },
        UrlTestData {
            description: "view-source omit http",
            input: b"view-source:http://a.b/c",
            format_types: FORMAT_URL_OMIT_DEFAULTS,
            escape_rules: unescape_rule::NORMAL,
            output: "view-source:a.b/c",
            prefix_len: 12,
        },
        UrlTestData {
            description: "view-source omit http starts with ftp.",
            input: b"view-source:http://ftp.b/c",
            format_types: FORMAT_URL_OMIT_DEFAULTS,
            escape_rules: unescape_rule::NORMAL,
            output: "view-source:http://ftp.b/c",
            prefix_len: 19,
        },
        UrlTestData {
            description: "view-source omit slash when it's the entire path",
            input: b"view-source:http://a.b/",
            format_types: FORMAT_URL_OMIT_DEFAULTS,
            escape_rules: unescape_rule::NORMAL,
            output: "view-source:a.b",
            prefix_len: 12,
        },
        UrlTestData {
            description: "view-source never applies destructive elisions to its inner URL",
            input: b"view-source:https://www.google.com/foo",
            format_types: FORMAT_URL_OMIT_DEFAULTS | FORMAT_URL_OMIT_HTTPS | FORMAT_URL_OMIT_TRIVIAL_SUBDOMAINS | FORMAT_URL_TRIM_AFTER_HOST,
            escape_rules: unescape_rule::NORMAL,
            output: "view-source:https://www.google.com/foo",
            prefix_len: 20,
        },
        UrlTestData {
            description: "view-source should not omit file",
            input: b"view-source:file:///Users/homedirname/folder/file.pdf/",
            format_types: FORMAT_URL_OMIT_DEFAULTS | FORMAT_URL_OMIT_FILE_SCHEME,
            escape_rules: unescape_rule::NORMAL,
            output: "view-source:file:///Users/homedirname/folder/file.pdf/",
            prefix_len: 19,
        },
        UrlTestData {
            description: "omit https",
            input: b"https://www.google.com/",
            format_types: FORMAT_URL_OMIT_HTTPS,
            escape_rules: unescape_rule::NORMAL,
            output: "www.google.com/",
            prefix_len: 0,
        },
        UrlTestData {
            description: "omit https but do not omit http",
            input: b"http://www.google.com/",
            format_types: FORMAT_URL_OMIT_HTTPS,
            escape_rules: unescape_rule::NORMAL,
            output: "http://www.google.com/",
            prefix_len: 7,
        },
        UrlTestData {
            description: "omit https, username, and password",
            input: b"https://user:password@example.com/foo",
            format_types: FORMAT_URL_OMIT_DEFAULTS | FORMAT_URL_OMIT_HTTPS,
            escape_rules: unescape_rule::NORMAL,
            output: "example.com/foo",
            prefix_len: 0,
        },
        UrlTestData {
            description: "omit https, but preserve user name and password",
            input: b"https://user:password@example.com/foo",
            format_types: FORMAT_URL_OMIT_HTTPS,
            escape_rules: unescape_rule::NORMAL,
            output: "user:password@example.com/foo",
            prefix_len: 14,
        },
        UrlTestData {
            description: "omit https should not affect hosts starting with ftp.",
            input: b"https://ftp.google.com/",
            format_types: FORMAT_URL_OMIT_HTTP | FORMAT_URL_OMIT_HTTPS,
            escape_rules: unescape_rule::NORMAL,
            output: "https://ftp.google.com/",
            prefix_len: 8,
        },
        UrlTestData {
            description: "omit trivial subdomains - trim leading www",
            input: b"http://www.wikipedia.org/",
            format_types: FORMAT_URL_OMIT_TRIVIAL_SUBDOMAINS,
            escape_rules: unescape_rule::NORMAL,
            output: "http://wikipedia.org/",
            prefix_len: 7,
        },
        UrlTestData {
            description: "omit trivial subdomains - don't trim leading m",
            input: b"http://m.google.com/",
            format_types: FORMAT_URL_OMIT_TRIVIAL_SUBDOMAINS,
            escape_rules: unescape_rule::NORMAL,
            output: "http://m.google.com/",
            prefix_len: 7,
        },
        UrlTestData {
            description: "omit trivial subdomains - don't trim www after a leading m",
            input: b"http://m.www.google.com/",
            format_types: FORMAT_URL_OMIT_TRIVIAL_SUBDOMAINS,
            escape_rules: unescape_rule::NORMAL,
            output: "http://m.www.google.com/",
            prefix_len: 7,
        },
        UrlTestData {
            description: "omit trivial subdomains - trim first www only",
            input: b"http://www.www.www.wikipedia.org/",
            format_types: FORMAT_URL_OMIT_TRIVIAL_SUBDOMAINS,
            escape_rules: unescape_rule::NORMAL,
            output: "http://www.www.wikipedia.org/",
            prefix_len: 7,
        },
        UrlTestData {
            description: "omit trivial subdomains - don't trim www from middle",
            input: b"http://en.www.wikipedia.org/",
            format_types: FORMAT_URL_OMIT_TRIVIAL_SUBDOMAINS,
            escape_rules: unescape_rule::NORMAL,
            output: "http://en.www.wikipedia.org/",
            prefix_len: 7,
        },
        UrlTestData {
            description: "omit trivial subdomains - don't do blind substring matches for www",
            input: b"http://foowww.google.com/",
            format_types: FORMAT_URL_OMIT_TRIVIAL_SUBDOMAINS,
            escape_rules: unescape_rule::NORMAL,
            output: "http://foowww.google.com/",
            prefix_len: 7,
        },
        UrlTestData {
            description: "omit trivial subdomains - don't crash on multiple delimiters",
            input: b"http://www....foobar...google.com/",
            format_types: FORMAT_URL_OMIT_TRIVIAL_SUBDOMAINS,
            escape_rules: unescape_rule::NORMAL,
            output: "http://...foobar...google.com/",
            prefix_len: 7,
        },
        UrlTestData {
            description: "omit trivial subdomains - sanity check for ordinary subdomains",
            input: b"http://mail.yahoo.com/",
            format_types: FORMAT_URL_OMIT_TRIVIAL_SUBDOMAINS,
            escape_rules: unescape_rule::NORMAL,
            output: "http://mail.yahoo.com/",
            prefix_len: 7,
        },
        UrlTestData {
            description: "omit trivial subdomains - sanity check for auth",
            input: b"http://www:m@google.com/",
            format_types: FORMAT_URL_OMIT_TRIVIAL_SUBDOMAINS,
            escape_rules: unescape_rule::NORMAL,
            output: "http://www:m@google.com/",
            prefix_len: 13,
        },
        UrlTestData {
            description: "omit trivial subdomains - sanity check for path",
            input: b"http://google.com/www.m.foobar",
            format_types: FORMAT_URL_OMIT_TRIVIAL_SUBDOMAINS,
            escape_rules: unescape_rule::NORMAL,
            output: "http://google.com/www.m.foobar",
            prefix_len: 7,
        },
        UrlTestData {
            description: "omit trivial subdomains but leave registry and domain alone - trivial",
            input: b"http://google.com/",
            format_types: FORMAT_URL_OMIT_TRIVIAL_SUBDOMAINS,
            escape_rules: unescape_rule::NORMAL,
            output: "http://google.com/",
            prefix_len: 7,
        },
        UrlTestData {
            description: "omit trivial subdomains but leave registry and domain alone - www",
            input: b"http://www.com/",
            format_types: FORMAT_URL_OMIT_TRIVIAL_SUBDOMAINS,
            escape_rules: unescape_rule::NORMAL,
            output: "http://www.com/",
            prefix_len: 7,
        },
        UrlTestData {
            description: "omit trivial subdomains but leave registry and domain alone - co.uk",
            input: b"http://m.co.uk/",
            format_types: FORMAT_URL_OMIT_TRIVIAL_SUBDOMAINS,
            escape_rules: unescape_rule::NORMAL,
            output: "http://m.co.uk/",
            prefix_len: 7,
        },
        UrlTestData {
            description: "omit trivial subdomains but leave eTLD (effective TLD) alone",
            input: b"http://www.appspot.com/",
            format_types: FORMAT_URL_OMIT_TRIVIAL_SUBDOMAINS,
            escape_rules: unescape_rule::NORMAL,
            output: "http://www.appspot.com/",
            prefix_len: 7,
        },
        UrlTestData {
            description: "omit trivial subdomains but leave intranet hostnames alone",
            input: b"http://router/",
            format_types: FORMAT_URL_OMIT_TRIVIAL_SUBDOMAINS,
            escape_rules: unescape_rule::NORMAL,
            output: "http://router/",
            prefix_len: 7,
        },
        UrlTestData {
            description: "omit trivial subdomains but leave alone if host itself is a registry",
            input: b"http://co.uk/",
            format_types: FORMAT_URL_OMIT_TRIVIAL_SUBDOMAINS,
            escape_rules: unescape_rule::NORMAL,
            output: "http://co.uk/",
            prefix_len: 7,
        },
        UrlTestData {
            description: "omit the trailing slash when ommitting the path",
            input: b"http://google.com/",
            format_types: FORMAT_URL_OMIT_DEFAULTS | FORMAT_URL_TRIM_AFTER_HOST,
            escape_rules: unescape_rule::NORMAL,
            output: "google.com",
            prefix_len: 0,
        },
        UrlTestData {
            description: "omit the simple file path when ommitting the path",
            input: b"http://google.com/foo",
            format_types: FORMAT_URL_OMIT_DEFAULTS | FORMAT_URL_TRIM_AFTER_HOST,
            escape_rules: unescape_rule::NORMAL,
            output: "google.com",
            prefix_len: 0,
        },
        UrlTestData {
            description: "omit the file and folder path when ommitting the path",
            input: b"http://google.com/ab/cd",
            format_types: FORMAT_URL_OMIT_DEFAULTS | FORMAT_URL_TRIM_AFTER_HOST,
            escape_rules: unescape_rule::NORMAL,
            output: "google.com",
            prefix_len: 0,
        },
        UrlTestData {
            description: "omit everything after host with query only",
            input: b"http://google.com/?foo=bar",
            format_types: FORMAT_URL_OMIT_DEFAULTS | FORMAT_URL_TRIM_AFTER_HOST,
            escape_rules: unescape_rule::NORMAL,
            output: "google.com",
            prefix_len: 0,
        },
        UrlTestData {
            description: "omit everything after host with ref only",
            input: b"http://google.com/#foobar",
            format_types: FORMAT_URL_OMIT_DEFAULTS | FORMAT_URL_TRIM_AFTER_HOST,
            escape_rules: unescape_rule::NORMAL,
            output: "google.com",
            prefix_len: 0,
        },
        UrlTestData {
            description: "omit everything after host with path and query only",
            input: b"http://google.com/foo?a=b",
            format_types: FORMAT_URL_OMIT_DEFAULTS | FORMAT_URL_TRIM_AFTER_HOST,
            escape_rules: unescape_rule::NORMAL,
            output: "google.com",
            prefix_len: 0,
        },
        UrlTestData {
            description: "omit everything after host with path and ref only",
            input: b"http://google.com/foo#c",
            format_types: FORMAT_URL_OMIT_DEFAULTS | FORMAT_URL_TRIM_AFTER_HOST,
            escape_rules: unescape_rule::NORMAL,
            output: "google.com",
            prefix_len: 0,
        },
        UrlTestData {
            description: "omit everything after host with query and ref only",
            input: b"http://google.com/?a=b#c",
            format_types: FORMAT_URL_OMIT_DEFAULTS | FORMAT_URL_TRIM_AFTER_HOST,
            escape_rules: unescape_rule::NORMAL,
            output: "google.com",
            prefix_len: 0,
        },
        UrlTestData {
            description: "omit everything after host with path, query and ref",
            input: b"http://google.com/foo?a=b#c",
            format_types: FORMAT_URL_OMIT_DEFAULTS | FORMAT_URL_TRIM_AFTER_HOST,
            escape_rules: unescape_rule::NORMAL,
            output: "google.com",
            prefix_len: 0,
        },
        UrlTestData {
            description: "omit everything after host with repeated delimiters (sanity check)",
            input: b"http://google.com////???####",
            format_types: FORMAT_URL_OMIT_DEFAULTS | FORMAT_URL_TRIM_AFTER_HOST,
            escape_rules: unescape_rule::NORMAL,
            output: "google.com",
            prefix_len: 0,
        },
        UrlTestData {
            description: "never trim file paths",
            input: b"file:///Users/homedirname/folder/file.pdf/",
            format_types: FORMAT_URL_OMIT_DEFAULTS | FORMAT_URL_TRIM_AFTER_HOST,
            escape_rules: unescape_rule::NORMAL,
            output: "file:///Users/homedirname/folder/file.pdf/",
            prefix_len: 7,
        },
        ];
        for test in tests {
            let mut prefix_len = 0usize;
            let url = env.url.gurl(test.input);
            let formatted = format_url(
                env,
                &url,
                test.format_types,
                test.escape_rules,
                None,
                Some(&mut prefix_len),
                None,
            );
            assert_eq!(utf16(test.output), formatted, "{}", test.description);
            assert_eq!(test.prefix_len, prefix_len, "{}", test.description);
        }
    });
}

/// The C++ test `FormatUrlParsed`, without its IDN cases. Those check the
/// components of `xn--qcka1pmc.jp`, which needs IDNA.
#[test]
fn format_url_parsed() {
    with_env(|env| {
        let mut parsed = Parsed::default();
        let formatted = format_url(
            env,
            &gurl(
                &env.url,
                "view-source:http://user:passwd@host:81/path?query#ref",
            ),
            FORMAT_URL_OMIT_USERNAME_PASSWORD,
            unescape_rule::NORMAL,
            Some(&mut parsed),
            None,
            None,
        );
        assert_eq!(
            utf16("view-source:http://host:81/path?query#ref"),
            formatted
        );
        assert_eq!(
            utf16("view-source:http"),
            formatted[sub(&parsed.scheme)].to_vec()
        );
        assert!(!parsed.username.is_valid());
        assert!(!parsed.password.is_valid());
        assert_eq!(utf16("host"), formatted[sub(&parsed.host)].to_vec());
        assert_eq!(utf16("81"), formatted[sub(&parsed.port)].to_vec());
        assert_eq!(utf16("/path"), formatted[sub(&parsed.path)].to_vec());
        assert_eq!(utf16("query"), formatted[sub(&parsed.query)].to_vec());
        assert_eq!(utf16("ref"), formatted[sub(&parsed.r#ref)].to_vec());

        let formatted = format_url(
            env,
            &gurl(
                &env.url,
                "view-source: view-source:http://user:passwd@host:81/path?query#ref",
            ),
            FORMAT_URL_OMIT_USERNAME_PASSWORD,
            unescape_rule::NORMAL,
            Some(&mut parsed),
            None,
            None,
        );
        assert_eq!(
            utf16("view-source: view-source:http://user:passwd@host:81/path?query#ref"),
            formatted
        );
        assert_eq!(
            utf16("view-source"),
            formatted[sub(&parsed.scheme)].to_vec()
        );
        assert!(!parsed.username.is_valid());
        assert!(!parsed.password.is_valid());
        assert!(!parsed.host.is_valid());
        assert!(!parsed.port.is_valid());
        assert_eq!(
            utf16(" view-source:http://user:passwd@host:81/path"),
            formatted[sub(&parsed.path)].to_vec()
        );
        assert_eq!(utf16("query"), formatted[sub(&parsed.query)].to_vec());
        assert_eq!(utf16("ref"), formatted[sub(&parsed.r#ref)].to_vec());

        let formatted = format_url(
            env,
            &gurl(&env.url, "http://host:8000/a?b=c#d"),
            FORMAT_URL_OMIT_HTTP,
            unescape_rule::NORMAL,
            Some(&mut parsed),
            None,
            None,
        );
        assert_eq!(utf16("host:8000/a?b=c#d"), formatted);
        assert!(!parsed.scheme.is_valid());
        assert!(!parsed.username.is_valid());
        assert!(!parsed.password.is_valid());
        assert_eq!(utf16("host"), formatted[sub(&parsed.host)].to_vec());
        assert_eq!(utf16("8000"), formatted[sub(&parsed.port)].to_vec());
        assert_eq!(utf16("/a"), formatted[sub(&parsed.path)].to_vec());
        assert_eq!(utf16("b=c"), formatted[sub(&parsed.query)].to_vec());
        assert_eq!(utf16("d"), formatted[sub(&parsed.r#ref)].to_vec());

        let formatted = format_url(
            env,
            &gurl(&env.url, "http://ftp.host:8000/a?b=c#d"),
            FORMAT_URL_OMIT_HTTP,
            unescape_rule::NORMAL,
            Some(&mut parsed),
            None,
            None,
        );
        assert_eq!(utf16("http://ftp.host:8000/a?b=c#d"), formatted);
        assert!(parsed.scheme.is_valid());
        assert!(!parsed.username.is_valid());
        assert!(!parsed.password.is_valid());
        assert_eq!(utf16("http"), formatted[sub(&parsed.scheme)].to_vec());
        assert_eq!(utf16("ftp.host"), formatted[sub(&parsed.host)].to_vec());
        assert_eq!(utf16("8000"), formatted[sub(&parsed.port)].to_vec());
        assert_eq!(utf16("/a"), formatted[sub(&parsed.path)].to_vec());
        assert_eq!(utf16("b=c"), formatted[sub(&parsed.query)].to_vec());
        assert_eq!(utf16("d"), formatted[sub(&parsed.r#ref)].to_vec());

        let formatted = format_url(
            env,
            &gurl(&env.url, "http://f/"),
            FORMAT_URL_OMIT_HTTP,
            unescape_rule::NORMAL,
            Some(&mut parsed),
            None,
            None,
        );
        assert_eq!(utf16("f/"), formatted);
        assert!(!parsed.scheme.is_valid());
        assert!(!parsed.username.is_valid());
        assert!(!parsed.password.is_valid());
        assert!(!parsed.port.is_valid());
        assert!(parsed.path.is_valid());
        assert!(!parsed.query.is_valid());
        assert!(!parsed.r#ref.is_valid());
        assert_eq!(utf16("f"), formatted[sub(&parsed.host)].to_vec());
        assert_eq!(utf16("/"), formatted[sub(&parsed.path)].to_vec());
    });
}

/// The range of a component of a string.
fn sub(component: &Component) -> std::ops::Range<usize> {
    let begin = component.begin as usize;
    begin..begin + component.len as usize
}

#[test]
fn format_url_round_trip_path_ascii() {
    with_env(|env| {
        for test_char in 32u8..128 {
            let spec = format!("http://www.google.com/{}", char::from(test_char));
            let url = gurl(&env.url, &spec);
            let mut prefix_len = 0usize;
            let formatted = format_url(
                env,
                &url,
                FORMAT_URL_OMIT_USERNAME_PASSWORD,
                unescape_rule::NORMAL,
                None,
                Some(&mut prefix_len),
                None,
            );
            let reparsed = gurl(&env.url, &String::from_utf16_lossy(&formatted));
            assert_eq!(url.spec(), reparsed.spec(), "char {test_char}");
        }
    });
}

#[test]
fn format_url_round_trip_path_escaped() {
    const UNESCAPED: &str = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz-_~";
    with_env(|env| {
        for test_char in 32u8..128 {
            let spec = format!("http://www.google.com/%{test_char:02X}");
            let url = gurl(&env.url, &spec);
            let mut prefix_len = 0usize;
            let formatted = format_url(
                env,
                &url,
                FORMAT_URL_OMIT_USERNAME_PASSWORD,
                unescape_rule::NORMAL,
                None,
                Some(&mut prefix_len),
                None,
            );
            let reparsed = gurl(&env.url, &String::from_utf16_lossy(&formatted));
            if UNESCAPED.contains(char::from(test_char)) {
                assert_ne!(url.spec(), reparsed.spec(), "char {test_char}");
            } else {
                assert_eq!(url.spec(), reparsed.spec(), "char {test_char}");
            }
        }
    });
}

#[test]
fn format_url_round_trip_query_ascii() {
    with_env(|env| {
        for test_char in 32u8..128 {
            let spec = format!("http://www.google.com/?{}", char::from(test_char));
            let url = gurl(&env.url, &spec);
            let mut prefix_len = 0usize;
            let formatted = format_url(
                env,
                &url,
                FORMAT_URL_OMIT_USERNAME_PASSWORD,
                unescape_rule::NORMAL,
                None,
                Some(&mut prefix_len),
                None,
            );
            let reparsed = gurl(&env.url, &String::from_utf16_lossy(&formatted));
            assert_eq!(url.spec(), reparsed.spec(), "char {test_char}");
        }
    });
}

#[test]
fn format_url_round_trip_query_escaped() {
    const UNESCAPED: &str = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz-_~";
    with_env(|env| {
        for test_char in 0u8..128 {
            let spec = format!("http://www.google.com/?%{test_char:02X}");
            let url = gurl(&env.url, &spec);
            let mut prefix_len = 0usize;
            let formatted = format_url(
                env,
                &url,
                FORMAT_URL_OMIT_USERNAME_PASSWORD,
                unescape_rule::NORMAL,
                None,
                Some(&mut prefix_len),
                None,
            );
            let reparsed = gurl(&env.url, &String::from_utf16_lossy(&formatted));
            if test_char != 0 && UNESCAPED.contains(char::from(test_char)) {
                assert_ne!(url.spec(), reparsed.spec(), "char {test_char}");
            } else {
                assert_eq!(url.spec(), reparsed.spec(), "char {test_char}");
            }
        }
    });
}

#[test]
fn strip_www_from_host_component_cases() {
    with_env(|env| {
        {
            let url = "https://www.google.com/abc";
            let mut host = Component::new(8, 14);
            assert_eq!("www.google.com", &url[sub(&host)]);
            strip_www_from_host_component(env, url, &mut host);
            assert_eq!("google.com", &url[sub(&host)]);
        }
        {
            let url = "https://www.foobar/abc";
            let mut host = Component::new(8, 10);
            assert_eq!("www.foobar", &url[sub(&host)]);
            strip_www_from_host_component(env, url, &mut host);
            assert_eq!("www.foobar", &url[sub(&host)]);
        }
        {
            let url = "https://www.co.uk/abc";
            let mut host = Component::new(8, 9);
            assert_eq!("www.co.uk", &url[sub(&host)]);
            strip_www_from_host_component(env, url, &mut host);
            assert_eq!("www.co.uk", &url[sub(&host)]);
        }
    });
}

/// `CheckAdjustedOffsets` of the C++ test: every position of `url` is adjusted
/// with the formatting, and the expected offsets are checked. The positions
/// after the end are checked too.
fn check_adjusted_offsets(
    env: &FormatterEnv<'_>,
    url_string: &[u8],
    format_types: FormatUrlTypes,
    unescape_rules: u32,
    expected_offsets: &[usize],
) {
    let url = env.url.gurl(url_string);
    let url_length = url_string.len();
    // Every position in the URL, one past the end, and two positions out of
    // bounds.
    let mut offsets: Vec<usize> = (0..=url_length + 1).collect();
    offsets.push(500_000);
    offsets.push(usize::MAX);
    let formatted = format_url_with_offsets(
        env,
        &url,
        format_types,
        unescape_rules,
        None,
        None,
        &mut offsets,
    );
    assert_eq!(
        expected_offsets.len(),
        url_length,
        "expected offsets must match the URL length"
    );
    for (i, &expected) in expected_offsets.iter().enumerate() {
        assert_eq!(
            expected,
            offsets[i],
            "original URL: {} (at char {i}), formatted URL: {}",
            String::from_utf8_lossy(url_string),
            String::from_utf16_lossy(&formatted)
        );
    }
    assert_eq!(formatted.len(), offsets[url_length]);
    assert_eq!(NPOS, offsets[url_length + 1]);
    assert_eq!(NPOS, offsets[url_length + 2]);
}

#[test]
fn format_url_with_offsets_cases() {
    with_env(|env| {
        check_adjusted_offsets(
            env,
            b"",
            FORMAT_URL_OMIT_NOTHING,
            unescape_rule::NORMAL,
            &[],
        );
        check_adjusted_offsets(
            env,
            b"http://www.google.com/foo/",
            FORMAT_URL_OMIT_NOTHING,
            unescape_rule::NORMAL,
            &[
                0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22,
                23, 24, 25,
            ],
        );
        check_adjusted_offsets(
            env,
            b"http://foo:bar@www.google.com/",
            FORMAT_URL_OMIT_USERNAME_PASSWORD,
            unescape_rule::NORMAL,
            &[
                0,
                1,
                2,
                3,
                4,
                5,
                6,
                7,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                7,
                8,
                9,
                10,
                11,
                12,
                13,
                14,
                15,
                16,
                17,
                18,
                19,
                20,
                21,
            ],
        );
        check_adjusted_offsets(
            env,
            b"http://foo@www.google.com/",
            FORMAT_URL_OMIT_USERNAME_PASSWORD,
            unescape_rule::NORMAL,
            &[
                0,
                1,
                2,
                3,
                4,
                5,
                6,
                7,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                7,
                8,
                9,
                10,
                11,
                12,
                13,
                14,
                15,
                16,
                17,
                18,
                19,
                20,
                21,
            ],
        );
        check_adjusted_offsets(
            env,
            b"http://foo%E3%82%B0:%E3%82%B0bar@www.google.com/",
            FORMAT_URL_OMIT_NOTHING,
            unescape_rule::NORMAL,
            &[
                0,
                1,
                2,
                3,
                4,
                5,
                6,
                7,
                8,
                9,
                10,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                11,
                12,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                13,
                14,
                15,
                16,
                17,
                18,
                19,
                20,
                21,
                22,
                23,
                24,
                25,
                26,
                27,
                28,
                29,
                30,
                31,
            ],
        );
        check_adjusted_offsets(
            env,
            b"view-source:http://foo@www.google.com/",
            FORMAT_URL_OMIT_USERNAME_PASSWORD,
            unescape_rule::NORMAL,
            &[
                0,
                1,
                2,
                3,
                4,
                5,
                6,
                7,
                8,
                9,
                10,
                11,
                12,
                13,
                14,
                15,
                16,
                17,
                18,
                19,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                19,
                20,
                21,
                22,
                23,
                24,
                25,
                26,
                27,
                28,
                29,
                30,
                31,
                32,
                33,
            ],
        );
        check_adjusted_offsets(
            env,
            b"http://www.google.com/foo%20bar/%E3%82%B0%E3%83%BC%E3%82%B0%E3%83%AB",
            FORMAT_URL_OMIT_NOTHING,
            unescape_rule::SPACES,
            &[
                0,
                1,
                2,
                3,
                4,
                5,
                6,
                7,
                8,
                9,
                10,
                11,
                12,
                13,
                14,
                15,
                16,
                17,
                18,
                19,
                20,
                21,
                22,
                23,
                24,
                25,
                usize::MAX,
                usize::MAX,
                26,
                27,
                28,
                29,
                30,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                31,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                32,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                33,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
            ],
        );
        check_adjusted_offsets(
            env,
            b"http://www.google.com/foo.html#%E3%82%B0%E3%82%B0z",
            FORMAT_URL_OMIT_NOTHING,
            unescape_rule::NORMAL,
            &[
                0,
                1,
                2,
                3,
                4,
                5,
                6,
                7,
                8,
                9,
                10,
                11,
                12,
                13,
                14,
                15,
                16,
                17,
                18,
                19,
                20,
                21,
                22,
                23,
                24,
                25,
                26,
                27,
                28,
                29,
                30,
                31,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                32,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                33,
            ],
        );
        check_adjusted_offsets(
        env,
        b"http://example.com/some/path/#sec%2D1:~:other=a%2Db&text=%E3%82%B0%2D%20z&other2=c%2Dd&text=e%2df",
        FORMAT_URL_OMIT_NOTHING,
        unescape_rule::SPACES,
        &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, usize::MAX, usize::MAX, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, usize::MAX, usize::MAX, 46, 47, 48, 49, 50, 51, 52, 53, usize::MAX, usize::MAX, usize::MAX, usize::MAX, usize::MAX, usize::MAX, usize::MAX, usize::MAX, 54, 55, 56, 57, usize::MAX, usize::MAX, 58, 59, 60, 61, 62, 63, 64, 65, 66, 67, 68, usize::MAX, usize::MAX, 69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80],
    );
        check_adjusted_offsets(
            env,
            b"http://www.google.com/",
            FORMAT_URL_OMIT_HTTP,
            unescape_rule::NORMAL,
            &[
                0,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                0,
                1,
                2,
                3,
                4,
                5,
                6,
                7,
                8,
                9,
                10,
                11,
                12,
                13,
                14,
            ],
        );
        check_adjusted_offsets(
            env,
            b"http://ftp.google.com/",
            FORMAT_URL_OMIT_HTTP,
            unescape_rule::NORMAL,
            &[
                0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21,
            ],
        );
        check_adjusted_offsets(
            env,
            b"http://user@foo.com/",
            FORMAT_URL_OMIT_DEFAULTS,
            unescape_rule::NORMAL,
            &[
                0,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                0,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                0,
                1,
                2,
                3,
                4,
                5,
                6,
                7,
            ],
        );
        check_adjusted_offsets(
            env,
            b"http://foo.com/abcdefg",
            FORMAT_URL_OMIT_DEFAULTS | FORMAT_URL_TRIM_AFTER_HOST,
            unescape_rule::NORMAL,
            &[
                0,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                0,
                1,
                2,
                3,
                4,
                5,
                6,
                7,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
            ],
        );
        check_adjusted_offsets(
            env,
            b"http://foo.com/abc/def",
            FORMAT_URL_OMIT_DEFAULTS | FORMAT_URL_TRIM_AFTER_HOST,
            unescape_rule::NORMAL,
            &[
                0,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                0,
                1,
                2,
                3,
                4,
                5,
                6,
                7,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
            ],
        );
        check_adjusted_offsets(
            env,
            b"http://foo.com/abc?a=b",
            FORMAT_URL_OMIT_DEFAULTS | FORMAT_URL_TRIM_AFTER_HOST,
            unescape_rule::NORMAL,
            &[
                0,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                0,
                1,
                2,
                3,
                4,
                5,
                6,
                7,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
            ],
        );
        check_adjusted_offsets(
            env,
            b"http://foo.com/abc#def",
            FORMAT_URL_OMIT_DEFAULTS | FORMAT_URL_TRIM_AFTER_HOST,
            unescape_rule::NORMAL,
            &[
                0,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                0,
                1,
                2,
                3,
                4,
                5,
                6,
                7,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
            ],
        );
        check_adjusted_offsets(
            env,
            b"http://foo.com/a?a=b#f",
            FORMAT_URL_OMIT_DEFAULTS | FORMAT_URL_TRIM_AFTER_HOST,
            unescape_rule::NORMAL,
            &[
                0,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                0,
                1,
                2,
                3,
                4,
                5,
                6,
                7,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
            ],
        );
        check_adjusted_offsets(
            env,
            b"http://foo.com//??####",
            FORMAT_URL_OMIT_DEFAULTS | FORMAT_URL_TRIM_AFTER_HOST,
            unescape_rule::NORMAL,
            &[
                0,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                0,
                1,
                2,
                3,
                4,
                5,
                6,
                7,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
            ],
        );
        check_adjusted_offsets(
            env,
            b"https://www.google.com/",
            FORMAT_URL_OMIT_HTTPS,
            unescape_rule::NORMAL,
            &[
                0,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                0,
                1,
                2,
                3,
                4,
                5,
                6,
                7,
                8,
                9,
                10,
                11,
                12,
                13,
                14,
            ],
        );
        check_adjusted_offsets(
            env,
            b"https://u:p@www.google.com/",
            FORMAT_URL_OMIT_DEFAULTS | FORMAT_URL_OMIT_HTTPS,
            unescape_rule::NORMAL,
            &[
                0,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                0,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                0,
                1,
                2,
                3,
                4,
                5,
                6,
                7,
                8,
                9,
                10,
                11,
                12,
                13,
                14,
            ],
        );
        check_adjusted_offsets(
            env,
            b"http://www.google.com/foo/",
            FORMAT_URL_OMIT_TRIVIAL_SUBDOMAINS,
            unescape_rule::NORMAL,
            &[
                0,
                1,
                2,
                3,
                4,
                5,
                6,
                7,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                7,
                8,
                9,
                10,
                11,
                12,
                13,
                14,
                15,
                16,
                17,
                18,
                19,
                20,
                21,
            ],
        );
    });
}

#[test]
fn format_url_long_text_fragment_directive() {
    with_env(|env| {
        const REPEAT_COUNT: usize = 50_000;
        let repeated_dashes = "%2D".repeat(REPEAT_COUNT);
        // Many %2D escapes in a text= directive, and many more in another
        // directive. Both must be handled in linear time.
        let url = gurl(
            &env.url,
            &format!("https://example.com/#:~:text={repeated_dashes}&other={repeated_dashes}"),
        );
        let mut adjustments = Adjustments::new();
        let formatted = format_url_with_adjustments(
            env,
            &url,
            FORMAT_URL_OMIT_NOTHING,
            unescape_rule::NORMAL,
            None,
            None,
            &mut adjustments,
        );
        let expected = format!(
            "https://example.com/#:~:text={}&other={}",
            repeated_dashes,
            "-".repeat(REPEAT_COUNT)
        );
        assert_eq!(utf16(&expected), formatted);
        assert_eq!(REPEAT_COUNT, adjustments.len());
    });
}
