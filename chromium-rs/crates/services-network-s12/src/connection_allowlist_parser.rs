// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/connection_allowlist_parser.h` and
//! `.cc`: parsing of the `Connection-Allowlist`,
//! `Connection-Allowlist-Report-Only` and `Allow-Connection-Allowlist-From`
//! headers, and the reporting of parse issues to DevTools.
//!
//! The C++ `SimpleUrlPatternMatcher::Create` needs the URL pattern parser,
//! which is `liburlpattern` in C++. Here the engine is a parameter, as in
//! [`services_network_s10::connection_allowlist::connection_allowlist_matches_url`].
//! The C++ `base::optional_ref<const GURL>` is an `Option<&GURL>`.

use chromium_base::token::UnguessableToken;
use chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken as MojoToken;
use chromium_mojom::services::network::public::mojom::connection_allowlist::ConnectionAllowlistIssue;
use chromium_mojom::services::network::public::mojom::devtools_observer::DevToolsObserver;
use chromium_mojom::services::network::public::mojom::origin_or_wildcard_header_value::OriginOrWildcardHeaderValue;
use chromium_mojom::url::mojom::origin::Origin as MojoOrigin;
use components_sync_device_info_s1::simple_url_pattern_matcher::{
    SimpleUrlPatternMatcher, UrlPatternEngine,
};
use net_http_s1::http_response_headers::HttpResponseHeaders;
use net_http_s1::structured_headers::{self, BareItem, ParameterizedMember};
use services_network_s10::connection_allowlist::{
    ConnectionAllowlist, ConnectionAllowlists, RedirectBehavior, WebRtcBehavior,
};
use third_party_api::icu::Idna;
use url_parse_s1::Url;
use url_s2::gurl::GURL;
use url_s3::origin::{Nonce, Origin};

use crate::reporting_api_report_mojom_traits::url_to_mojom;

/// `kResponseOriginToken`.
const RESPONSE_ORIGIN_TOKEN: &str = "response-origin";

/// `kReportToParam`.
const REPORT_TO_PARAM: &str = "report-to";
/// `kRedirectsParam`.
const REDIRECTS_PARAM: &str = "redirects";
/// `kWebRtcParam`.
const WEBRTC_PARAM: &str = "webrtc";

/// `base::kWhitespaceASCII`, the characters that `base::TrimWhitespaceASCII`
/// removes.
const WHITESPACE_ASCII: &[u8] = &[0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x20];

/// `ParsePattern`. Returns the token or the string of the pattern, or `None`
/// after it adds an issue for an item that is not a valid pattern.
fn parse_pattern<E: UrlPatternEngine>(
    engine: &E,
    item: &BareItem,
    issues: &mut Vec<ConnectionAllowlistIssue>,
) -> Option<String> {
    match item {
        BareItem::Token(token) if token == RESPONSE_ORIGIN_TOKEN => {
            return Some(token.clone());
        }
        BareItem::String(pattern) if pattern != RESPONSE_ORIGIN_TOKEN => {
            if SimpleUrlPatternMatcher::create(engine, pattern, None).is_err() {
                issues.push(ConnectionAllowlistIssue::kInvalidUrlPattern);
                return None;
            }
            return Some(pattern.clone());
        }
        _ => {}
    }
    issues.push(ConnectionAllowlistIssue::kInvalidAllowlistItemType);
    None
}

/// The serialization of the origin of `url`, which is ASCII.
fn serialized_origin(url: &GURL) -> String {
    let bytes = Origin::create(&Url::default(), url).serialize();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// `ParseConnectionAllowlistsFromHeaders`.
pub fn parse_connection_allowlists_from_headers<E: UrlPatternEngine>(
    engine: &E,
    headers: &HttpResponseHeaders,
    response_url: &GURL,
) -> ConnectionAllowlists {
    let mut result = ConnectionAllowlists::default();

    let enforced_header = headers.get_normalized_header(b"Connection-Allowlist");
    if let Some(header) = &enforced_header {
        result.enforced = parse_connection_allowlist(engine, header, Some(response_url));
    }

    let report_only_header = headers.get_normalized_header(b"Connection-Allowlist-Report-Only");
    if let Some(header) = &report_only_header {
        result.report_only = parse_connection_allowlist(engine, header, Some(response_url));
    }

    if enforced_header.is_some() || report_only_header.is_some() {
        result.response_url = response_url.clone();
    }

    result
}

/// `ParseConnectionAllowlist`. Returns `None` only when `header_value` is
/// empty.
pub fn parse_connection_allowlist<E: UrlPatternEngine>(
    engine: &E,
    header_value: &[u8],
    response_url: Option<&GURL>,
) -> Option<ConnectionAllowlist> {
    if header_value.is_empty() {
        return None;
    }

    let mut parsed = ConnectionAllowlist::default();

    // Parse the header as a List.
    let list = match structured_headers::parse_list(header_value) {
        Some(list) if !list.is_empty() => list,
        _ => {
            parsed.issues.push(ConnectionAllowlistIssue::kInvalidHeader);
            return Some(parsed);
        }
    };

    // If there is more than one entry, only the first one is processed. The
    // issue is flagged for DevTools, and processing goes on.
    if list.len() > 1 {
        parsed
            .issues
            .push(ConnectionAllowlistIssue::kMoreThanOneList);
    }

    // The single item that is processed must be an InnerList.
    let inner_list = match &list[0] {
        ParameterizedMember::InnerList(inner_list) => inner_list,
        ParameterizedMember::Item(_) => {
            parsed
                .issues
                .push(ConnectionAllowlistIssue::kItemNotInnerList);
            return Some(parsed);
        }
    };

    // Patterns are added to the allowlist in order. An invalid value (not a
    // URLPattern string, and not the `response-origin` token) is ignored.
    for pattern in &inner_list.items {
        let Some(value) = parse_pattern(engine, &pattern.item, &mut parsed.issues) else {
            continue;
        };
        if value == RESPONSE_ORIGIN_TOKEN {
            match response_url {
                Some(url) => parsed.allowlist.push(serialized_origin(url)),
                // The origin to resolve against is not known here. The browser
                // resolves the token against the response origin.
                None => parsed.match_response_origin = true,
            }
        } else {
            parsed.allowlist.push(value);
        }
    }

    // The parameters of the list: only `report-to`, `redirects` and `webrtc`
    // are used. Each occurrence of a parameter replaces the one before.
    for (key, value) in &inner_list.params {
        if key == REPORT_TO_PARAM {
            if let BareItem::Token(token) = value {
                parsed.reporting_endpoint = Some(token.clone());
            } else {
                parsed
                    .issues
                    .push(ConnectionAllowlistIssue::kReportingEndpointNotToken);
            }
        } else if key == REDIRECTS_PARAM {
            parsed.redirect_behavior = match value {
                BareItem::Token(token) if token != "block" => RedirectBehavior::Allow,
                _ => RedirectBehavior::Block,
            };
        } else if key == WEBRTC_PARAM {
            parsed.webrtc_behavior = match value {
                BareItem::Token(token) if token != "block" => WebRtcBehavior::Allow,
                _ => WebRtcBehavior::Block,
            };
        }
    }
    Some(parsed)
}

/// `ParseAllowConnectionAllowlistFromHeader`. Returns `None` when the header
/// is absent.
pub fn parse_allow_connection_allowlist_from_header(
    headers: &HttpResponseHeaders,
) -> Option<OriginOrWildcardHeaderValue> {
    let raw = headers.get_normalized_header(b"Allow-Connection-Allowlist-From")?;
    let trimmed = trim_whitespace_ascii(&raw);

    if trimmed == b"*" {
        return Some(OriginOrWildcardHeaderValue::AllowStar(true));
    }

    // Require an exact origin serialization, not merely a parsable URL: a URL
    // can carry a path, query or userinfo that the origin drops.
    let parsed_origin =
        Origin::create(&Url::default(), &GURL::from_bytes(&Url::default(), trimmed));
    if parsed_origin.serialize() != trimmed {
        return Some(OriginOrWildcardHeaderValue::ErrorMessage(
            "The 'Allow-Connection-Allowlist-From' header contains neither '*' nor \
             a valid origin."
                .to_owned(),
        ));
    }
    Some(OriginOrWildcardHeaderValue::Origin(origin_to_mojom(
        &parsed_origin,
    )))
}

/// `AllowsBlanketEnforcementOfRequiredConnectionAllowlist`.
pub fn allows_blanket_enforcement_of_required_connection_allowlist(
    request_origin: &Origin,
    response_url: &GURL,
    allow_connection_allowlist_from: Option<&OriginOrWildcardHeaderValue>,
) -> bool {
    // Local schemes (about:, blob:, data:, filesystem:) inherit their
    // embedder's policies, so the embedder may always enforce its required
    // allowlist on them. This deliberately excludes file:.
    if response_url.scheme_is_local() {
        return true;
    }

    match allow_connection_allowlist_from {
        None => false,
        Some(OriginOrWildcardHeaderValue::AllowStar(_)) => true,
        Some(OriginOrWildcardHeaderValue::Origin(origin)) => match origin_from_mojom(origin) {
            Some(origin) => request_origin.is_same_origin_with(&origin),
            None => false,
        },
        Some(OriginOrWildcardHeaderValue::ErrorMessage(_)) => false,
    }
}

/// `ReportConnectionAllowlistIssuesToDevtools`. The enforced issues are
/// reported before the report-only issues, each in order.
pub fn report_connection_allowlist_issues_to_devtools(
    allowlists: &ConnectionAllowlists,
    devtools_observer: Option<&dyn DevToolsObserver>,
    devtools_request_id: &str,
    request_url: &GURL,
) {
    let Some(devtools_observer) = devtools_observer else {
        return;
    };
    if devtools_request_id.is_empty() {
        return;
    }

    for allowlist in [&allowlists.enforced, &allowlists.report_only]
        .into_iter()
        .flatten()
    {
        for issue in &allowlist.issues {
            devtools_observer.on_connection_allowlist_issue(
                devtools_request_id.to_owned(),
                url_to_mojom(request_url),
                *issue,
            );
        }
    }
}

/// `base::TrimWhitespaceASCII` with `base::TRIM_ALL`.
fn trim_whitespace_ascii(bytes: &[u8]) -> &[u8] {
    let start = bytes
        .iter()
        .position(|byte| !WHITESPACE_ASCII.contains(byte))
        .unwrap_or(bytes.len());
    let end = bytes
        .iter()
        .rposition(|byte| !WHITESPACE_ASCII.contains(byte))
        .map_or(start, |last| last + 1);
    &bytes[start..end]
}

/// `IDNA` for the origins of the mojom form: they are already canonical, so no
/// conversion is done.
struct NoIdna;

impl Idna for NoIdna {
    fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
        None
    }
}

fn to_mojom_token(token: UnguessableToken) -> MojoToken {
    let token = token.token();
    MojoToken {
        high: token.high,
        low: token.low,
    }
}

/// The mojom form of an origin, as the C++ `StructTraits` writes it: the
/// scheme, host and port of the tuple (or of the precursor tuple of an opaque
/// origin), and the nonce of an opaque origin.
fn origin_to_mojom(origin: &Origin) -> MojoOrigin {
    let tuple = origin.get_tuple_or_precursor_tuple_if_opaque();
    MojoOrigin {
        scheme: String::from_utf8_lossy(tuple.scheme()).into_owned(),
        host: String::from_utf8_lossy(tuple.host()).into_owned(),
        port: tuple.port(),
        nonce_if_opaque: origin.get_nonce_for_testing().map(to_mojom_token),
    }
}

/// The origin of a mojom origin, as the C++ `StructTraits::Read` builds it.
/// `None` where that read fails.
fn origin_from_mojom(origin: &MojoOrigin) -> Option<Origin> {
    let scheme = origin.scheme.as_bytes();
    let host = origin.host.as_bytes();
    match &origin.nonce_if_opaque {
        Some(token) => {
            let token = UnguessableToken::deserialize(token.high, token.low)?;
            Origin::unsafely_create_opaque_origin_without_normalization(
                &NoIdna,
                scheme,
                host,
                origin.port,
                Nonce::from_token(token),
            )
        }
        None => Origin::unsafely_create_tuple_origin_without_normalization(
            &NoIdna,
            scheme,
            host,
            origin.port,
        ),
    }
}

#[cfg(test)]
#[path = "connection_allowlist_parser/tests.rs"]
mod cpp_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::gurl;

    /// An engine for tests whose patterns are all tokens, which never reach
    /// the URL pattern parser.
    struct TokenOnlyEngine;

    impl UrlPatternEngine for TokenOnlyEngine {
        type Pattern = ();
        type Regex = ();

        fn parse_pattern(
            &self,
            _pattern: &str,
            _encode: components_sync_device_info_s1::simple_url_pattern_matcher::EncodeKind,
            _options: &components_sync_device_info_s1::simple_url_pattern_matcher::Options,
        ) -> Result<(), String> {
            Err("no URL pattern parser in this test".to_owned())
        }

        fn pattern_has_regex_groups(&self, _pattern: &()) -> bool {
            false
        }

        fn pattern_can_direct_match(&self, _pattern: &()) -> bool {
            false
        }

        fn pattern_direct_match(&self, _pattern: &(), _value: &str) -> bool {
            false
        }

        fn pattern_generate_regex_string(&self, _pattern: &()) -> String {
            String::new()
        }

        fn escape_pattern_string(&self, input: &str) -> String {
            input.to_owned()
        }

        fn parse_constructor_string(
            &self,
            _constructor_string: &str,
            _on_protocol: &mut dyn for<'a> FnMut(&'a str) -> Result<bool, String>,
        ) -> Result<
            components_sync_device_info_s1::simple_url_pattern_matcher::ConstructorStringResult,
            String,
        > {
            Err("no URL pattern parser in this test".to_owned())
        }

        fn compile_regex(&self, _pattern: &str) -> Option<()> {
            None
        }

        fn regex_full_match(&self, _regex: &(), _value: &str) -> bool {
            false
        }

        fn encode(
            &self,
            _kind: components_sync_device_info_s1::simple_url_pattern_matcher::EncodeKind,
            value: &str,
        ) -> String {
            value.to_owned()
        }

        fn treat_as_ipv6_hostname(&self, _hostname: &str) -> bool {
            false
        }

        fn default_port_for_scheme(&self, _scheme: &str) -> Option<i32> {
            None
        }
    }

    #[test]
    fn empty_header_value_gives_no_allowlist() {
        assert_eq!(
            parse_connection_allowlist(&TokenOnlyEngine, b"", None),
            None
        );
    }

    #[test]
    fn malformed_header_gives_invalid_header_issue() {
        let parsed = parse_connection_allowlist(&TokenOnlyEngine, b"(", None)
            .expect("the header is present");
        assert_eq!(
            parsed.issues,
            vec![ConnectionAllowlistIssue::kInvalidHeader]
        );
        assert!(parsed.allowlist.is_empty());
    }

    #[test]
    fn item_that_is_not_an_inner_list_gives_issue() {
        let parsed = parse_connection_allowlist(&TokenOnlyEngine, b"a, b", None)
            .expect("the header is present");
        assert_eq!(
            parsed.issues,
            vec![
                ConnectionAllowlistIssue::kMoreThanOneList,
                ConnectionAllowlistIssue::kItemNotInnerList
            ]
        );
    }

    #[test]
    fn response_origin_is_resolved_against_the_response_url() {
        let url = gurl("https://example.test/path");
        let parsed = parse_connection_allowlist(&TokenOnlyEngine, b"(response-origin)", Some(&url))
            .expect("the header is present");
        assert_eq!(parsed.allowlist, vec!["https://example.test".to_owned()]);
        assert!(!parsed.match_response_origin);
    }

    #[test]
    fn response_origin_without_a_url_is_deferred() {
        let parsed = parse_connection_allowlist(&TokenOnlyEngine, b"(response-origin)", None)
            .expect("the header is present");
        assert!(parsed.allowlist.is_empty());
        assert!(parsed.match_response_origin);
    }

    #[test]
    fn string_equal_to_response_origin_is_an_invalid_item() {
        let parsed = parse_connection_allowlist(&TokenOnlyEngine, br#"("response-origin")"#, None)
            .expect("the header is present");
        assert_eq!(
            parsed.issues,
            vec![ConnectionAllowlistIssue::kInvalidAllowlistItemType]
        );
    }

    #[test]
    fn non_token_report_to_gives_issue() {
        let parsed = parse_connection_allowlist(
            &TokenOnlyEngine,
            b"(response-origin);report-to=\"x\"",
            None,
        )
        .expect("the header is present");
        assert_eq!(
            parsed.issues,
            vec![ConnectionAllowlistIssue::kReportingEndpointNotToken]
        );
        assert_eq!(parsed.reporting_endpoint, None);
    }

    #[test]
    fn report_to_redirects_and_webrtc_parameters() {
        let parsed = parse_connection_allowlist(
            &TokenOnlyEngine,
            b"(response-origin);report-to=endpoint;redirects=allow;webrtc=block",
            None,
        )
        .expect("the header is present");
        assert_eq!(parsed.reporting_endpoint.as_deref(), Some("endpoint"));
        assert_eq!(parsed.redirect_behavior, RedirectBehavior::Allow);
        assert_eq!(parsed.webrtc_behavior, WebRtcBehavior::Block);
    }

    #[test]
    fn redirects_defaults_to_block_for_other_values() {
        let parsed = parse_connection_allowlist(
            &TokenOnlyEngine,
            b"(response-origin);redirects=\"allow\"",
            None,
        )
        .expect("the header is present");
        assert_eq!(parsed.redirect_behavior, RedirectBehavior::Block);
        let parsed = parse_connection_allowlist(
            &TokenOnlyEngine,
            b"(response-origin);webrtc=allow;webrtc=block",
            None,
        )
        .expect("the header is present");
        assert_eq!(parsed.webrtc_behavior, WebRtcBehavior::Block);
    }

    #[test]
    fn trim_removes_the_base_whitespace_only() {
        assert_eq!(trim_whitespace_ascii(b" \t*\x0b\x0c\r\n"), b"*");
        assert_eq!(trim_whitespace_ascii(b"\x7f*"), b"\x7f*");
        assert_eq!(trim_whitespace_ascii(b"   "), b"");
    }

    #[test]
    fn blanket_enforcement_for_local_schemes() {
        let origin = Origin::create(&Url::default(), &gurl("https://a.test/"));
        assert!(allows_blanket_enforcement_of_required_connection_allowlist(
            &origin,
            &gurl("about:blank"),
            None,
        ));
        assert!(
            !allows_blanket_enforcement_of_required_connection_allowlist(
                &origin,
                &gurl("https://b.test/"),
                None,
            )
        );
    }

    #[test]
    fn blanket_enforcement_for_star_and_matching_origin() {
        let origin = Origin::create(&Url::default(), &gurl("https://a.test/"));
        let star = OriginOrWildcardHeaderValue::AllowStar(true);
        assert!(allows_blanket_enforcement_of_required_connection_allowlist(
            &origin,
            &gurl("https://b.test/"),
            Some(&star),
        ));
        let same = OriginOrWildcardHeaderValue::Origin(origin_to_mojom(&origin));
        assert!(allows_blanket_enforcement_of_required_connection_allowlist(
            &origin,
            &gurl("https://b.test/"),
            Some(&same),
        ));
        let other = OriginOrWildcardHeaderValue::Origin(origin_to_mojom(&Origin::create(
            &Url::default(),
            &gurl("https://c.test/"),
        )));
        assert!(
            !allows_blanket_enforcement_of_required_connection_allowlist(
                &origin,
                &gurl("https://b.test/"),
                Some(&other),
            )
        );
        let error = OriginOrWildcardHeaderValue::ErrorMessage("bad".to_owned());
        assert!(
            !allows_blanket_enforcement_of_required_connection_allowlist(
                &origin,
                &gurl("https://b.test/"),
                Some(&error),
            )
        );
    }
}
