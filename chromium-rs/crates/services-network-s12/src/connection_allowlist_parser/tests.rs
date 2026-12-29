// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `connection_allowlist_unittest.cc`. The URL pattern engine is the
//! test engine of `components-sync-device-info-s1`.

use std::sync::Arc;

use components_sync_device_info_s1::simple_url_pattern_matcher::{
    ConstructorStringResult, EncodeKind, Options, UrlPatternEngine,
};
use net_http_s1::http_response_headers::Builder;
use net_http_s1::http_version::HttpVersion;
use services_network_s10::connection_allowlist::{
    connection_allowlist_matches_url, connection_allowlist_subsumes,
};
use url_parse_s1::gurl;

use super::*;

#[path = "../../../components-sync-device-info-s1/src/simple_url_pattern_matcher/test_support.rs"]
mod test_support;

use test_support::FakeEngine;

const SERIALIZED_EXAMPLE_ORIGIN: &str = "https://site.example";

fn example_url() -> GURL {
    gurl("https://site.example/")
}

fn build(headers: &[(&str, Option<&str>)]) -> Arc<HttpResponseHeaders> {
    let mut builder = Builder::new(HttpVersion::new(1, 1), b"200");
    for (name, value) in headers {
        if let Some(value) = value {
            builder.add_header(name.as_bytes(), value.as_bytes());
        }
    }
    builder.build()
}

/// Parses the two headers, as a response of the example URL.
fn parse_headers(enforced: Option<&str>, report_only: Option<&str>) -> ConnectionAllowlists {
    let headers = build(&[
        ("Connection-Allowlist", enforced),
        ("Connection-Allowlist-Report-Only", report_only),
    ]);
    parse_connection_allowlists_from_headers(&FakeEngine, &headers, &example_url())
}

fn parse(value: &str, response_url: Option<&GURL>) -> Option<ConnectionAllowlist> {
    parse_connection_allowlist(&FakeEngine, value.as_bytes(), response_url)
}

fn matches(allowlist: &ConnectionAllowlist, url: &str) -> bool {
    connection_allowlist_matches_url(&FakeEngine, allowlist, &gurl(url))
}

/// Parses `value` as the enforced header, as the report-only header and as
/// both. Each header that is present must give an allowlist that `check`
/// accepts, and each absent one none. All of them block redirects and WebRTC.
fn for_each_header_combination(value: &str, check: &dyn Fn(&ConnectionAllowlist)) {
    for (enforced, report_only) in [(true, false), (false, true), (true, true)] {
        let result = parse_headers(enforced.then_some(value), report_only.then_some(value));
        for (is_present, allowlist) in [
            (enforced, &result.enforced),
            (report_only, &result.report_only),
        ] {
            assert_eq!(is_present, allowlist.is_some(), "{value}");
            if let Some(allowlist) = allowlist {
                check(allowlist);
                assert_eq!(allowlist.redirect_behavior, RedirectBehavior::Block);
                assert_eq!(allowlist.webrtc_behavior, WebRtcBehavior::Block);
            }
        }
    }
}

/// `ConnectionAllowlistParserTest.NoHeaders`.
#[test]
fn no_headers() {
    let result = parse_headers(None, None);
    assert!(result.response_url.is_empty());
    assert!(result.enforced.is_none());
    assert!(result.report_only.is_none());
}

/// `ConnectionAllowlistParserTest.EmptyHeaders`.
#[test]
fn empty_headers() {
    let result = parse_headers(Some(""), Some(""));
    assert_eq!(example_url(), result.response_url);
    assert!(result.enforced.is_none());
    assert!(result.report_only.is_none());
}

/// `ConnectionAllowlistParserTest.MalformedHeader`.
#[test]
fn malformed_header() {
    use ConnectionAllowlistIssue::{
        kInvalidAllowlistItemType, kInvalidHeader, kInvalidUrlPattern, kItemNotInnerList,
        kReportingEndpointNotToken,
    };
    let cases = [
        // Non-list
        ("dictionary=value", kInvalidHeader),
        // List with non-Inner List
        ("1", kItemNotInnerList),
        ("1.1", kItemNotInnerList),
        ("\"string\"", kItemNotInnerList),
        ("token", kItemNotInnerList),
        (
            ":lS/LFS0xbMKoQ0JWBZySc9ChRIZMbAuWO69kAVCb12k=:",
            kItemNotInnerList,
        ),
        ("?0", kItemNotInnerList),
        // Invalid allowlist type:
        (" (1)", kInvalidAllowlistItemType),
        (" (1.1)", kInvalidAllowlistItemType),
        (" (invalid-token)", kInvalidAllowlistItemType),
        (
            "( :lS/LFS0xbMKoQ0JWBZySc9ChRIZMbAuWO69kAVCb12k=:)",
            kInvalidAllowlistItemType,
        ),
        (" (?0)", kInvalidAllowlistItemType),
        (" (\"response-origin\")", kInvalidAllowlistItemType),
        // Invalid reporting endpoint type:
        ("(); report-to=1", kReportingEndpointNotToken),
        ("(); report-to=1.1", kReportingEndpointNotToken),
        ("(); report-to=\"string\"", kReportingEndpointNotToken),
        (
            "(); report-to=:lS/LFS0xbMKoQ0JWBZySc9ChRIZMbAuWO69kAVCb12k=:",
            kReportingEndpointNotToken,
        ),
        ("(); report-to", kReportingEndpointNotToken),
        ("(); report-to=?1", kReportingEndpointNotToken),
        ("(); report-to=?0", kReportingEndpointNotToken),
        // Invalid URL Pattern:
        ("(\"*\")", kInvalidUrlPattern),
        ("(\"/(\\\\d+)/\")", kInvalidUrlPattern),
    ];
    for (value, issue) in cases {
        for_each_header_combination(value, &|allowlist| {
            assert!(allowlist.allowlist.is_empty(), "{value}");
            assert_eq!(allowlist.issues, vec![issue], "{value}");
        });
    }
}

/// `ConnectionAllowlistParserTest.ValidAllowlists`.
#[test]
fn valid_allowlists() {
    let cases: &[(&str, &[&str])] = &[
        // Empty:
        ("()", &[]),
        // Single item:
        ("(\"https://site.example\")", &["https://site.example"]),
        ("(\"https://site.example/*\")", &["https://site.example/*"]),
        (
            "(\"https://*.site.example/*\")",
            &["https://*.site.example/*"],
        ),
        ("(response-origin)", &[SERIALIZED_EXAMPLE_ORIGIN]),
        // Multiple items:
        (
            "(\"https://*.site.example/\" \"https://other.example/\")",
            &["https://*.site.example/", "https://other.example/"],
        ),
        (
            "(\"https://other.example/\" \"https://*.site.example/\")",
            &["https://other.example/", "https://*.site.example/"],
        ),
        (
            "(response-origin \"https://other.example/\")",
            &[SERIALIZED_EXAMPLE_ORIGIN, "https://other.example/"],
        ),
        (
            "(\"https://other.example/\" response-origin)",
            &["https://other.example/", SERIALIZED_EXAMPLE_ORIGIN],
        ),
    ];
    for (value, expected) in cases {
        for_each_header_combination(value, &|allowlist| {
            assert!(allowlist.issues.is_empty(), "{value}");
            assert_eq!(allowlist.allowlist, *expected, "{value}");
        });
    }
}

/// `ConnectionAllowlistParserTest.ValidReportToEndpoint`.
#[test]
fn valid_report_to_endpoint() {
    let result = parse_headers(Some("();report-to=endpoint"), None);
    let enforced = result.enforced.expect("the header is present");
    assert!(enforced.issues.is_empty());
    assert!(enforced.allowlist.is_empty());
    assert_eq!(enforced.reporting_endpoint.as_deref(), Some("endpoint"));
    assert!(result.report_only.is_none());
}

fn check_behaviors(cases: &[(&str, RedirectBehavior, WebRtcBehavior)]) {
    for (header, redirects, webrtc) in cases {
        let result = parse_headers(Some(header), None);
        let enforced = result.enforced.expect("the header is present");
        assert_eq!(*redirects, enforced.redirect_behavior, "{header}");
        assert_eq!(*webrtc, enforced.webrtc_behavior, "{header}");
    }
}

/// `ConnectionAllowlistParserTest.RedirectsParam`.
#[test]
fn redirects_param() {
    use RedirectBehavior::{Allow, Block};
    check_behaviors(&[
        ("()", Block, WebRtcBehavior::Block),
        ("();redirects", Block, WebRtcBehavior::Block),
        ("();redirects=block", Block, WebRtcBehavior::Block),
        ("();redirects=\"allow\"", Block, WebRtcBehavior::Block),
        ("();redirects=allow", Allow, WebRtcBehavior::Block),
        ("();redirects=potato", Allow, WebRtcBehavior::Block),
    ]);
}

/// `ConnectionAllowlistParserTest.WebRtcParam`.
#[test]
fn webrtc_param() {
    use WebRtcBehavior::{Allow, Block};
    check_behaviors(&[
        ("()", RedirectBehavior::Block, Block),
        ("();webrtc", RedirectBehavior::Block, Block),
        ("();webrtc=block", RedirectBehavior::Block, Block),
        ("();webrtc=\"allow\"", RedirectBehavior::Block, Block),
        ("();webrtc=allow", RedirectBehavior::Block, Allow),
        ("();webrtc=potato", RedirectBehavior::Block, Allow),
    ]);
}

/// `ConnectionAllowlistParserTest.MultipleLists`.
#[test]
fn multiple_lists() {
    let result = parse_headers(
        Some("(\"https://a.example\"), (\"https://b.example\")"),
        None,
    );
    let enforced = result.enforced.expect("the header is present");
    assert_eq!(
        enforced.issues,
        vec![ConnectionAllowlistIssue::kMoreThanOneList]
    );
    assert_eq!(enforced.allowlist, vec!["https://a.example".to_owned()]);
    assert!(result.report_only.is_none());
    assert!(matches(&enforced, "https://a.example"));
    assert!(!matches(&enforced, "https://c.example"));
}

/// `ConnectionAllowlistParserTest.IsAllowlisted`.
#[test]
fn is_allowlisted() {
    let allowlist = ConnectionAllowlist {
        allowlist: vec![
            "https://a.example/".to_owned(),
            "https://*.b.example/*".to_owned(),
        ],
        ..ConnectionAllowlist::default()
    };
    assert!(matches(&allowlist, "https://a.example/"));
    assert!(matches(&allowlist, "https://sub.b.example/path"));
    assert!(!matches(&allowlist, "https://c.example/"));
    assert!(!matches(&allowlist, "http://a.example/"));

    // Local schemes are allowed, even if they're not explicitly listed:
    assert!(matches(&allowlist, "data:text/html,Hello world!"));
    assert!(matches(&allowlist, "filesystem:https://example.site/"));
    assert!(matches(&allowlist, "blob:https://example.site/"));
}

/// `ConnectionAllowlistParserTest.ParseConnectionAllowlistSingleValue`.
#[test]
fn parse_connection_allowlist_single_value() {
    // `response-origin` is resolved against the response URL.
    let url = example_url();
    let result = parse("(\"https://other.example/\" response-origin)", Some(&url))
        .expect("the value is not empty");
    assert_eq!(
        result.allowlist,
        ["https://other.example/", SERIALIZED_EXAMPLE_ORIGIN]
    );
    assert!(result.issues.is_empty());

    // An empty header value yields nothing.
    assert!(parse("", Some(&url)).is_none());

    // A malformed value yields a present allowlist carrying the issue.
    let malformed = parse("dictionary=value", Some(&url)).expect("the value is not empty");
    assert_eq!(
        malformed.issues.first(),
        Some(&ConnectionAllowlistIssue::kInvalidHeader)
    );
}

/// `ConnectionAllowlistParserTest.ParseConnectionAllowlistDeferResponseOrigin`.
#[test]
fn parse_connection_allowlist_defer_response_origin() {
    // Without a response URL, `response-origin` sets `match_response_origin`.
    let result = parse("(\"https://other.example/\" response-origin)", None)
        .expect("the value is not empty");
    assert_eq!(result.allowlist, ["https://other.example/"]);
    assert!(result.match_response_origin);
    assert!(result.issues.is_empty());

    // Without the token, `match_response_origin` stays false when deferring.
    let no_token = parse("(\"https://other.example/\")", None).expect("the value is not empty");
    assert!(!no_token.match_response_origin);
    assert_eq!(no_token.allowlist, ["https://other.example/"]);

    // With a response URL, the token goes to the allowlist.
    let resolved =
        parse("(response-origin)", Some(&example_url())).expect("the value is not empty");
    assert!(!resolved.match_response_origin);
    assert_eq!(resolved.allowlist, [SERIALIZED_EXAMPLE_ORIGIN]);
}

fn list(entries: &[&str]) -> ConnectionAllowlist {
    ConnectionAllowlist {
        allowlist: entries.iter().map(|entry| (*entry).to_owned()).collect(),
        ..ConnectionAllowlist::default()
    }
}

/// `ConnectionAllowlistParserTest.Subsumes`.
#[test]
fn subsumes() {
    let required = list(&["https://a.example/", "https://b.example/"]);
    // A subset, an equal candidate and an empty one are at least as strict.
    assert!(connection_allowlist_subsumes(
        &required,
        &list(&["https://a.example/"])
    ));
    assert!(connection_allowlist_subsumes(&required, &required));
    assert!(connection_allowlist_subsumes(&required, &list(&[])));
    // An endpoint that is not in `required` is not subsumed, and neither is
    // another spelling (no trailing slash).
    let superset = list(&["https://a.example/", "https://c.example/"]);
    assert!(!connection_allowlist_subsumes(&required, &superset));
    assert!(!connection_allowlist_subsumes(
        &required,
        &list(&["https://a.example"])
    ));
}

/// `ConnectionAllowlistParserTest.SubsumesRedirectAndWebRtcStrictness`.
#[test]
fn subsumes_redirect_and_webrtc_strictness() {
    let required = ConnectionAllowlist::default();
    assert_eq!(required.redirect_behavior, RedirectBehavior::Block);
    assert_eq!(required.webrtc_behavior, WebRtcBehavior::Block);

    let strict = ConnectionAllowlist::default();
    assert!(connection_allowlist_subsumes(&required, &strict));

    let allows_redirects = ConnectionAllowlist {
        redirect_behavior: RedirectBehavior::Allow,
        ..ConnectionAllowlist::default()
    };
    assert!(!connection_allowlist_subsumes(&required, &allows_redirects));

    let allows_webrtc = ConnectionAllowlist {
        webrtc_behavior: WebRtcBehavior::Allow,
        ..ConnectionAllowlist::default()
    };
    assert!(!connection_allowlist_subsumes(&required, &allows_webrtc));

    // The candidate need not be stricter than `required`.
    let lenient = ConnectionAllowlist {
        redirect_behavior: RedirectBehavior::Allow,
        webrtc_behavior: WebRtcBehavior::Allow,
        ..ConnectionAllowlist::default()
    };
    assert!(connection_allowlist_subsumes(&lenient, &allows_redirects));
    assert!(connection_allowlist_subsumes(&lenient, &strict));
}

/// `ConnectionAllowlistParserTest.ParseAllowConnectionAllowlistFrom`.
#[test]
fn parse_allow_connection_allowlist_from() {
    let parse = |value: Option<&str>| {
        parse_allow_connection_allowlist_from_header(&build(&[(
            "Allow-Connection-Allowlist-From",
            value,
        )]))
    };
    // Absent header -> nothing.
    assert!(parse(None).is_none());
    // `*` -> allow-star.
    assert!(matches!(
        parse(Some("*")),
        Some(OriginOrWildcardHeaderValue::AllowStar(_))
    ));
    // A valid origin -> origin.
    match parse(Some("https://embedder.example")) {
        Some(OriginOrWildcardHeaderValue::Origin(origin)) => assert_eq!(
            origin_from_mojom(&origin),
            Some(Origin::create(
                &Url::default(),
                &gurl("https://embedder.example")
            ))
        ),
        other => panic!("not an origin: {other:?}"),
    }
    // An invalid value -> error message. So do values that parse as URLs but
    // are not bare origin serializations.
    for invalid in [
        "not a url",
        "https://embedder.example/",
        "https://embedder.example/path",
        "https://user@embedder.example",
    ] {
        assert!(
            matches!(
                parse(Some(invalid)),
                Some(OriginOrWildcardHeaderValue::ErrorMessage(_))
            ),
            "{invalid}"
        );
    }
}

/// `ConnectionAllowlistParserTest.AllowsBlanketEnforcement`.
#[test]
fn allows_blanket_enforcement() {
    let origin = |url: &str| Origin::create(&Url::default(), &gurl(url));
    let embedder = origin("https://embedder.example");
    let allows = |url: &str, value: Option<&OriginOrWildcardHeaderValue>| {
        allows_blanket_enforcement_of_required_connection_allowlist(&embedder, &gurl(url), value)
    };
    let network_url = "https://widget.example/";
    let evil =
        OriginOrWildcardHeaderValue::Origin(origin_to_mojom(&origin("https://evil.example")));

    // Local schemes always allow blanket enforcement, regardless of header.
    for url in [
        "about:srcdoc",
        "data:text/html,hi",
        "blob:https://x.example/abc",
        "filesystem:https://x.example/temporary/a",
    ] {
        assert!(allows(url, None), "{url}");
    }
    // The scheme is checked before any opt-in header.
    assert!(allows("blob:https://x.example/abc", Some(&evil)));
    // `file:` is not a local scheme (matching Fetch).
    assert!(!allows("file:///etc/passwd", None));
    // A network-scheme response with no opt-in header does not allow it.
    assert!(!allows(network_url, None));
    // `*` allows any embedder.
    let star = OriginOrWildcardHeaderValue::AllowStar(true);
    assert!(allows(network_url, Some(&star)));
    // A matching origin allows that embedder, and no other one.
    let matching = OriginOrWildcardHeaderValue::Origin(origin_to_mojom(&embedder));
    assert!(allows(network_url, Some(&matching)));
    assert!(!allows(network_url, Some(&evil)));
    // An error-message value does not.
    let error = OriginOrWildcardHeaderValue::ErrorMessage("bad".to_owned());
    assert!(!allows(network_url, Some(&error)));
}
