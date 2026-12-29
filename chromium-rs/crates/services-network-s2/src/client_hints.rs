// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/client_hints.{h,cc}`.
//!
//! The C++ `base::flat_map` of the delegated third parties is a `BTreeMap`
//! here. Like `flat_map::insert`, the first entry for a hint is kept when a
//! header names the same hint twice.
//!
//! The headers are byte strings, as the C++ `std::string` inputs are. A URL
//! that is not valid UTF-8 is parsed by `GURL::from_bytes` as it is.

use std::collections::BTreeMap;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeTicks};
use chromium_mojom::services::network::public::mojom::web_client_hints_types::WebClientHintsType;
use net_http_s1::structured_headers::parse_list;
use net_nqe_s1::effective_connection_type::EffectiveConnectionType;
use url_parse_s1::Url;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `kPrefersColorSchemeDark`.
pub const PREFERS_COLOR_SCHEME_DARK: &str = "dark";
/// `kPrefersColorSchemeLight`.
pub const PREFERS_COLOR_SCHEME_LIGHT: &str = "light";
/// `kPrefersReducedMotionNoPreference`.
pub const PREFERS_REDUCED_MOTION_NO_PREFERENCE: &str = "no-preference";
/// `kPrefersReducedMotionReduce`.
pub const PREFERS_REDUCED_MOTION_REDUCE: &str = "reduce";
/// `kPrefersReducedTransparencyNoPreference`.
pub const PREFERS_REDUCED_TRANSPARENCY_NO_PREFERENCE: &str = "no-preference";
/// `kPrefersReducedTransparencyReduce`.
pub const PREFERS_REDUCED_TRANSPARENCY_REDUCE: &str = "reduce";

/// `kWebEffectiveConnectionTypeMapping`: the name of each effective connection
/// type, indexed by the enum value up to `4G`.
pub const WEB_EFFECTIVE_CONNECTION_TYPE_MAPPING: [&str; 6] =
    ["4g", "4g", "slow-2g", "2g", "3g", "4g"];

const _: () = assert!(
    WEB_EFFECTIVE_CONNECTION_TYPE_MAPPING.len() == EffectiveConnectionType::FourG as usize + 1
);

/// `kClientHintToNameMap`: the header name of each client hint.
pub const CLIENT_HINT_TO_NAME_MAP: &[(WebClientHintsType, &str)] = &[
    (
        WebClientHintsType::kDeviceMemory_DEPRECATED,
        "device-memory",
    ),
    (WebClientHintsType::kDpr_DEPRECATED, "dpr"),
    (WebClientHintsType::kResourceWidth_DEPRECATED, "width"),
    (
        WebClientHintsType::kViewportWidth_DEPRECATED,
        "viewport-width",
    ),
    (WebClientHintsType::kRtt_DEPRECATED, "rtt"),
    (WebClientHintsType::kDownlink_DEPRECATED, "downlink"),
    (WebClientHintsType::kEct_DEPRECATED, "ect"),
    (WebClientHintsType::kUA, "sec-ch-ua"),
    (WebClientHintsType::kUAArch, "sec-ch-ua-arch"),
    (WebClientHintsType::kUAPlatform, "sec-ch-ua-platform"),
    (WebClientHintsType::kUAModel, "sec-ch-ua-model"),
    (WebClientHintsType::kUAMobile, "sec-ch-ua-mobile"),
    (WebClientHintsType::kUAFullVersion, "sec-ch-ua-full-version"),
    (
        WebClientHintsType::kUAPlatformVersion,
        "sec-ch-ua-platform-version",
    ),
    (
        WebClientHintsType::kPrefersColorScheme,
        "sec-ch-prefers-color-scheme",
    ),
    (WebClientHintsType::kUABitness, "sec-ch-ua-bitness"),
    (
        WebClientHintsType::kViewportHeight,
        "sec-ch-viewport-height",
    ),
    (WebClientHintsType::kDeviceMemory, "sec-ch-device-memory"),
    (WebClientHintsType::kDpr, "sec-ch-dpr"),
    (WebClientHintsType::kResourceWidth, "sec-ch-width"),
    (WebClientHintsType::kViewportWidth, "sec-ch-viewport-width"),
    (
        WebClientHintsType::kUAFullVersionList,
        "sec-ch-ua-full-version-list",
    ),
    (WebClientHintsType::kUAWoW64, "sec-ch-ua-wow64"),
    (WebClientHintsType::kSaveData, "save-data"),
    (
        WebClientHintsType::kPrefersReducedMotion,
        "sec-ch-prefers-reduced-motion",
    ),
    (WebClientHintsType::kUAFormFactors, "sec-ch-ua-form-factors"),
    (
        WebClientHintsType::kPrefersReducedTransparency,
        "sec-ch-prefers-reduced-transparency",
    ),
];

/// `kDecodeMap`: the hint with a header name, compared without regard to ASCII
/// case, as `ClientHintNameComparator` does.
fn decode_name(token: &[u8]) -> Option<WebClientHintsType> {
    CLIENT_HINT_TO_NAME_MAP
        .iter()
        .find(|(_, name)| name.as_bytes().eq_ignore_ascii_case(token))
        .map(|(hint, _)| *hint)
}

/// The whitespace that `base::TRIM_WHITESPACE` removes from a byte string.
fn is_base_whitespace(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}

/// Removes the whitespace at both ends of `text`.
fn trim_whitespace(mut text: &[u8]) -> &[u8] {
    while let [first, rest @ ..] = text {
        if !is_base_whitespace(*first) {
            break;
        }
        text = rest;
    }
    while let [rest @ .., last] = text {
        if !is_base_whitespace(*last) {
            break;
        }
        text = rest;
    }
    text
}

/// `base::SplitString(text, separator, TRIM_WHITESPACE, SPLIT_WANT_NONEMPTY)`:
/// the pieces are trimmed first, and empty pieces are dropped.
fn split_trimmed(text: &[u8], separator: u8) -> impl Iterator<Item = &[u8]> {
    text.split(move |byte| *byte == separator)
        .map(trim_whitespace)
        .filter(|piece| !piece.is_empty())
}

/// `network::ParseClientHintsHeader`: parses an `Accept-CH` header, which is a
/// structured header list of tokens. Parameters are ignored. Unknown tokens are
/// skipped. Returns `None` if the header is not a list of tokens.
pub fn parse_client_hints_header(header: &[u8]) -> Option<Vec<WebClientHintsType>> {
    // Accept-CH is an sh-list of tokens; see:
    // https://datatracker.ietf.org/doc/html/draft-ietf-httpbis-header-structure-19#section-3.1
    let list = parse_list(header)?;
    let mut result = Vec::new();
    for member in &list {
        // A nested list is not allowed, and neither is anything but a token.
        let token = member.get_if_item()?.item.get_if_token()?;
        if let Some(hint) = decode_name(token.as_bytes()) {
            result.push(hint);
        }
    }
    Some(result)
}

/// `network::ClientHintToDelegatedThirdPartiesHeader`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClientHintToDelegatedThirdPartiesHeader {
    /// The origins that each hint is delegated to. A hint with no origin has
    /// an empty list.
    pub map: BTreeMap<WebClientHintsType, Vec<Origin>>,
    /// Set when an origin is invalid, or is opaque.
    pub had_invalid_origins: bool,
}

/// `network::MetaCHType`: the `<meta>` syntax that a page used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetaCHType {
    /// `<meta http-equiv="accept-ch" content="Sec-CH-DPR">`. It can activate
    /// client hints only for the first party origin.
    HttpEquivAcceptCH,
    /// `<meta http-equiv="delegate-ch" content="Sec-CH-DPR https://foo.com/">`.
    /// It can activate and delegate client hints to any origin.
    HttpEquivDelegateCH,
}

/// `network::ParseClientHintToDelegatedThirdPartiesHeader`.
///
/// # Panics
///
/// Panics for [`MetaCHType::HttpEquivAcceptCH`], which is a `NOTREACHED` in
/// C++: [`parse_client_hints_header`] parses that syntax instead.
pub fn parse_client_hint_to_delegated_third_parties_header(
    header: &[u8],
    type_: MetaCHType,
) -> ClientHintToDelegatedThirdPartiesHeader {
    match type_ {
        MetaCHType::HttpEquivAcceptCH => {
            unreachable!("ParseClientHintsHeader should have been called instead")
        }
        MetaCHType::HttpEquivDelegateCH => {
            // A scoped down version of ParsingContext::ParseFeaturePolicyToIR
            // that supports only client hint features.
            let deps = Url::default();
            let mut result = ClientHintToDelegatedThirdPartiesHeader::default();
            let lowered = header.to_ascii_lowercase();
            for entry in split_trimmed(&lowered, b';') {
                // The entry is not empty, so it has at least one component.
                let mut components = split_trimmed(entry, b' ');
                let Some(name) = components.next() else {
                    continue;
                };
                // Bail early if the token is invalid.
                let Some(hint) = decode_name(name) else {
                    continue;
                };
                let mut delegates = Vec::new();
                for component in components {
                    let gurl = GURL::from_bytes(&deps, component);
                    if !gurl.is_valid() {
                        result.had_invalid_origins = true;
                        continue;
                    }
                    let origin = Origin::create(&deps, &gurl);
                    if origin.opaque() {
                        result.had_invalid_origins = true;
                        continue;
                    }
                    delegates.push(origin);
                }
                // As `flat_map::insert`, a second entry for the same hint is
                // ignored.
                result.map.entry(hint).or_insert(delegates);
            }
            result
        }
    }
}

/// `network::LogClientHintsPersistenceMetrics`. The histograms are recorded as
/// the C++ `UmaHistogram*` calls record them: the time in milliseconds, and
/// the counts as they are.
pub fn log_client_hints_persistence_metrics(
    clock: &dyn Clock,
    histograms: &Histograms,
    persistence_started: TimeTicks,
    hints_stored: usize,
) {
    let elapsed = clock.now_ticks() - persistence_started;
    histograms.record("ClientHints.StoreLatency", elapsed.in_millis());
    histograms.record("ClientHints.UpdateEventCount", 1);
    histograms.record(
        "ClientHints.UpdateSize",
        i64::try_from(hints_stored).unwrap_or(i64::MAX),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::gurl;

    fn origin(url: &str) -> Origin {
        Origin::create(&Url::default(), &gurl(url))
    }

    /// Sorts the hints, so that the result can be compared as an unordered list.
    fn sorted(mut hints: Vec<WebClientHintsType>) -> Vec<WebClientHintsType> {
        hints.sort();
        hints
    }

    #[test]
    fn parse_client_hints_header() {
        // Empty is OK.
        let result = super::parse_client_hints_header(b" ");
        assert_eq!(result, Some(Vec::new()));

        // Normal case.
        let result = super::parse_client_hints_header(b"device-memory,  rtt ");
        assert_eq!(
            result.map(sorted),
            Some(sorted(vec![
                WebClientHintsType::kDeviceMemory_DEPRECATED,
                WebClientHintsType::kRtt_DEPRECATED,
            ]))
        );

        // Must be a list of tokens, not other things.
        assert_eq!(
            super::parse_client_hints_header(b"\"device-memory\", \"rtt\""),
            None
        );

        // Must not be a single-element inner list of tokens either.
        assert_eq!(super::parse_client_hints_header(b"(device-memory)"), None);

        // Parameters to the tokens are ignored, as encourageed by structured
        // headers spec.
        let result = super::parse_client_hints_header(b"device-memory;resolution=GIB, rtt");
        assert_eq!(
            result.map(sorted),
            Some(sorted(vec![
                WebClientHintsType::kDeviceMemory_DEPRECATED,
                WebClientHintsType::kRtt_DEPRECATED,
            ]))
        );

        // Unknown tokens are fine, since this meant to be extensible.
        let result =
            super::parse_client_hints_header(b"device-memory,  rtt , nosuchtokenwhywhywhy");
        assert_eq!(
            result.map(sorted),
            Some(sorted(vec![
                WebClientHintsType::kDeviceMemory_DEPRECATED,
                WebClientHintsType::kRtt_DEPRECATED,
            ]))
        );

        // Matching is case-insensitive.
        let result = super::parse_client_hints_header(b"Device-meMory,  Rtt ");
        assert_eq!(
            result.map(sorted),
            Some(sorted(vec![
                WebClientHintsType::kDeviceMemory_DEPRECATED,
                WebClientHintsType::kRtt_DEPRECATED,
            ]))
        );
    }

    #[test]
    #[should_panic]
    fn parse_client_hint_to_delegated_third_parties_header_http_equiv_accept_ch() {
        super::parse_client_hint_to_delegated_third_parties_header(
            b"",
            MetaCHType::HttpEquivAcceptCH,
        );
    }

    #[test]
    fn parse_client_hint_to_delegated_third_parties_header_http_equiv_delegate_ch() {
        let parse = |header: &str| {
            super::parse_client_hint_to_delegated_third_parties_header(
                header.as_bytes(),
                MetaCHType::HttpEquivDelegateCH,
            )
        };
        let no_origins = |hint| (hint, Vec::new());

        // Empty is OK.
        let result = parse(" ");
        assert!(result.map.is_empty());
        assert!(!result.had_invalid_origins);

        // Empty with semicolons OK.
        let result = parse(" ; ; ");
        assert!(result.map.is_empty());
        assert!(!result.had_invalid_origins);

        // Normal case.
        let result = parse("device-memory;  rtt ");
        assert_eq!(
            result.map,
            BTreeMap::from([
                no_origins(WebClientHintsType::kDeviceMemory_DEPRECATED),
                no_origins(WebClientHintsType::kRtt_DEPRECATED),
            ])
        );
        assert!(!result.had_invalid_origins);

        // Must be a list of tokens, not other things.
        let result = parse("\"device-memory\"; \"rtt\"");
        assert!(result.map.is_empty());
        assert!(!result.had_invalid_origins);

        // Comma separated tokens won't work
        let result = parse("device-memory,rtt");
        assert!(result.map.is_empty());
        assert!(!result.had_invalid_origins);

        // Unknown tokens are fine, since this meant to be extensible.
        let result = parse("device-memory;  rtt ; nosuchtokenwhywhywhy");
        assert_eq!(
            result.map,
            BTreeMap::from([
                no_origins(WebClientHintsType::kDeviceMemory_DEPRECATED),
                no_origins(WebClientHintsType::kRtt_DEPRECATED),
            ])
        );
        assert!(!result.had_invalid_origins);

        // Matching is case-insensitive.
        let result = parse("Device-meMory;  Rtt ");
        assert_eq!(
            result.map,
            BTreeMap::from([
                no_origins(WebClientHintsType::kDeviceMemory_DEPRECATED),
                no_origins(WebClientHintsType::kRtt_DEPRECATED),
            ])
        );
        assert!(!result.had_invalid_origins);

        // Matching can find a one or more origins.
        let result = parse("device-memory https://foo.bar;  rtt https://foo.bar https://baz.qux ");
        assert_eq!(
            result.map,
            BTreeMap::from([
                (
                    WebClientHintsType::kDeviceMemory_DEPRECATED,
                    vec![origin("https://foo.bar")],
                ),
                (
                    WebClientHintsType::kRtt_DEPRECATED,
                    vec![origin("https://foo.bar"), origin("https://baz.qux")],
                ),
            ])
        );
        assert!(!result.had_invalid_origins);

        // Matching ignores invalid domains
        let result = parse("device-memory 6;  rtt https://foo.bar/wasd self about:blank ");
        assert_eq!(
            result.map,
            BTreeMap::from([
                no_origins(WebClientHintsType::kDeviceMemory_DEPRECATED),
                (
                    WebClientHintsType::kRtt_DEPRECATED,
                    vec![origin("https://foo.bar")],
                ),
            ])
        );
        assert!(result.had_invalid_origins);

        // Matching won't split all ascii whitespace, but will trim if there's a space
        let result = parse(
            "device-memory https://foo.bar/\nhttps://baz.qux/;  \
             rtt\thttps://foo.bar/; ect \rhttps://foo.bar/",
        );
        assert_eq!(
            result.map,
            BTreeMap::from([
                (
                    WebClientHintsType::kDeviceMemory_DEPRECATED,
                    vec![origin("https://foo.bar")],
                ),
                (
                    WebClientHintsType::kEct_DEPRECATED,
                    vec![origin("https://foo.bar")]
                ),
            ])
        );
        assert!(!result.had_invalid_origins);

        // name="accept-ch" syntax won't work.
        let result =
            parse("device-memory=https://foo.bar,  rtt=( https://foo.bar https://baz.qux) ");
        assert!(result.map.is_empty());
        assert!(!result.had_invalid_origins);
    }

    #[test]
    fn repeated_hint_keeps_first_entry() {
        let result = parse_client_hint_to_delegated_third_parties_header(
            b"rtt https://foo.bar; rtt https://baz.qux bad",
            MetaCHType::HttpEquivDelegateCH,
        );
        assert_eq!(
            result.map,
            BTreeMap::from([(
                WebClientHintsType::kRtt_DEPRECATED,
                vec![origin("https://foo.bar")],
            )])
        );
        assert!(result.had_invalid_origins);
    }

    #[test]
    fn log_metrics_records_each_histogram() {
        let clock = chromium_base::time::TestClock::default();
        let histograms = Histograms::default();
        let started = clock.now_ticks();
        clock.advance(chromium_base::time::TimeDelta::from_millis(25));
        log_client_hints_persistence_metrics(&clock, &histograms, started, 3);
        assert_eq!(histograms.samples("ClientHints.StoreLatency"), vec![25]);
        assert_eq!(histograms.samples("ClientHints.UpdateEventCount"), vec![1]);
        assert_eq!(histograms.samples("ClientHints.UpdateSize"), vec![3]);
    }
}
