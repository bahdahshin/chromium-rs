// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/no_vary_search_header_parser.{h,cc}`.
//!
//! The C++ reads the feature list and records histograms through globals. Here
//! the caller passes a [`FeatureList`] and [`Histograms`] to the functions that
//! parse the header.

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_mojom::services::network::public::mojom::no_vary_search::{
    NoVarySearch, NoVarySearchParseError, NoVarySearchWithParseError, SearchParamsVariance,
};
use content_public_s8::http_no_vary_search_data::{HttpNoVarySearchData, ParseErrorEnum};
use net_http_s1::http_response_headers::HttpResponseHeaders;
use url_s2::gurl::GURL;

const NO_VARY_SEARCH_SPEC_PROPOSAL_URL: &str =
    "https://wicg.github.io/nav-speculation/no-vary-search.html";
const RFC8941_DICTIONARY_DEFINITION_URL: &str =
    "https://www.rfc-editor.org/rfc/rfc8941.html#name-dictionaries";

/// Maps the parse error of `HttpNoVarySearchData` to the mojom enum.
fn map_no_vary_search_error(error: ParseErrorEnum) -> NoVarySearchParseError {
    match error {
        ParseErrorEnum::Ok => NoVarySearchParseError::kOk,
        ParseErrorEnum::DefaultValue => NoVarySearchParseError::kDefaultValue,
        ParseErrorEnum::NotDictionary => NoVarySearchParseError::kNotDictionary,
        ParseErrorEnum::UnknownDictionaryKey => NoVarySearchParseError::kUnknownDictionaryKey,
        ParseErrorEnum::NonBooleanKeyOrder => NoVarySearchParseError::kNonBooleanKeyOrder,
        ParseErrorEnum::ParamsNotStringList => NoVarySearchParseError::kParamsNotStringList,
        ParseErrorEnum::ExceptNotStringList => NoVarySearchParseError::kExceptNotStringList,
        ParseErrorEnum::ExceptWithoutTrueParams => NoVarySearchParseError::kExceptWithoutTrueParams,
    }
}

/// Converts the result of parsing to the mojom type.
fn to_mojom(
    maybe_no_vary_search_data: Result<HttpNoVarySearchData, ParseErrorEnum>,
) -> NoVarySearchWithParseError {
    match maybe_no_vary_search_data {
        Err(error) => NoVarySearchWithParseError::ParseError(map_no_vary_search_error(error)),
        Ok(no_vary_search_data) => {
            let affected_params = no_vary_search_data.get_affected_params();
            let search_variance = if no_vary_search_data.vary_by_default() {
                SearchParamsVariance::NoVaryParams(affected_params)
            } else {
                SearchParamsVariance::VaryParams(affected_params)
            };
            NoVarySearchWithParseError::NoVarySearch(NoVarySearch {
                search_variance,
                vary_on_key_order: no_vary_search_data.vary_on_key_order(),
            })
        }
    }
}

/// Parses the value of a `No-Vary-Search` header.
pub fn parse_no_vary_search_header_value(
    header_value: &[u8],
    features: &FeatureList,
    histograms: &Histograms,
) -> NoVarySearchWithParseError {
    to_mojom(HttpNoVarySearchData::parse_from_header_value(
        header_value,
        features,
        histograms,
    ))
}

/// Parses the `No-Vary-Search` header of `headers`. Without that header the
/// result is `ParseError(kOk)`.
pub fn parse_no_vary_search(
    headers: &HttpResponseHeaders,
    features: &FeatureList,
    histograms: &Histograms,
) -> NoVarySearchWithParseError {
    to_mojom(HttpNoVarySearchData::parse_from_headers(
        headers, features, histograms,
    ))
}

/// Whether the header value has a `params` member with a boolean value.
pub fn no_vary_search_has_boolean_params_member(header_value: &[u8]) -> bool {
    HttpNoVarySearchData::has_boolean_params_member(header_value)
}

/// The console message for a prefetched URL whose `No-Vary-Search` header has
/// `error`. `None` for `kOk`.
///
/// The spec of a GURL is ASCII, so the conversion to text does not change it.
pub fn get_no_vary_search_console_message(
    error: NoVarySearchParseError,
    prefetched_url: &GURL,
) -> Option<String> {
    let spec = String::from_utf8_lossy(prefetched_url.spec());
    match error {
        NoVarySearchParseError::kOk => None,
        NoVarySearchParseError::kDefaultValue => Some(format!("No-Vary-Search header value received for prefetched url {} is equivalent to the default behavior. No-Vary-Search header can be safely removed. See No-Vary-Search specification for more information: {}.", spec, NO_VARY_SEARCH_SPEC_PROPOSAL_URL)),
        NoVarySearchParseError::kNotDictionary => Some(format!("No-Vary-Search header value received for prefetched url {} is not a dictionary as defined in RFC8941: {}. The header will be ignored. See No-Vary-Search specification for more information: {}.", spec, RFC8941_DICTIONARY_DEFINITION_URL, NO_VARY_SEARCH_SPEC_PROPOSAL_URL)),
        NoVarySearchParseError::kUnknownDictionaryKey => Some(format!("No-Vary-Search header value received for prefetched url {} contains unknown dictionary keys. Valid dictionary keys are: \"params\", \"except\", \"key-order\". The header will be ignored. See No-Vary-Search specification for more information: {}.", spec, NO_VARY_SEARCH_SPEC_PROPOSAL_URL)),
        NoVarySearchParseError::kNonBooleanKeyOrder => Some(format!("No-Vary-Search header value received for prefetched url {} contains a \"key-order\" dictionary value that is not a boolean. The header will be ignored. See No-Vary-Search specification for more information: {}.", spec, NO_VARY_SEARCH_SPEC_PROPOSAL_URL)),
        NoVarySearchParseError::kParamsNotStringList => Some(format!("No-Vary-Search header value received for prefetched url {} contains a \"params\" dictionary value that is not a list of strings or a boolean. The header will be ignored. See No-Vary-Search specification for more information: {}.", spec, NO_VARY_SEARCH_SPEC_PROPOSAL_URL)),
        NoVarySearchParseError::kExceptNotStringList => Some(format!("No-Vary-Search header value received for prefetched url {} contains an \"except\" dictionary value that is not a list of strings. The header will be ignored. See No-Vary-Search specification for more information: {}.", spec, NO_VARY_SEARCH_SPEC_PROPOSAL_URL)),
        NoVarySearchParseError::kExceptWithoutTrueParams => Some(format!("No-Vary-Search header value received for prefetched url {} contains an \"except\" dictionary key, without the \"params\" dictionary key being set to true. The header will be ignored. See No-Vary-Search specification for more information: {}.", spec, NO_VARY_SEARCH_SPEC_PROPOSAL_URL)),
    }
}

/// The console message for a hint whose `No-Vary-Search` value has `error`.
/// `None` for `kOk`.
pub fn get_no_vary_search_hint_console_message(error: NoVarySearchParseError) -> Option<String> {
    match error {
        NoVarySearchParseError::kOk => None,
        NoVarySearchParseError::kDefaultValue => Some(format!("No-Vary-Search hint value is equivalent to the default behavior. No-Vary-Search hint can be safely removed. See No-Vary-Search specification for more information: {}.", NO_VARY_SEARCH_SPEC_PROPOSAL_URL)),
        NoVarySearchParseError::kNotDictionary => Some(format!("No-Vary-Search hint value is not a dictionary as defined in RFC8941: {}. See No-Vary-Search specification for more information: {}.", RFC8941_DICTIONARY_DEFINITION_URL, NO_VARY_SEARCH_SPEC_PROPOSAL_URL)),
        NoVarySearchParseError::kUnknownDictionaryKey => Some(format!("No-Vary-Search hint value contains unknown dictionary keys. Valid dictionary keys are: \"params\", \"except\", \"key-order\". See No-Vary-Search specification for more information: {}.", NO_VARY_SEARCH_SPEC_PROPOSAL_URL)),
        NoVarySearchParseError::kNonBooleanKeyOrder => Some(format!("No-Vary-Search hint value contains a \"key-order\" dictionary value that is not a boolean. See No-Vary-Search specification for more information: {}.", NO_VARY_SEARCH_SPEC_PROPOSAL_URL)),
        NoVarySearchParseError::kParamsNotStringList => Some(format!("No-Vary-Search hint value contains a \"params\" dictionary value that is not a list of strings or a boolean. See No-Vary-Search specification for more information: {}.", NO_VARY_SEARCH_SPEC_PROPOSAL_URL)),
        NoVarySearchParseError::kExceptNotStringList => Some(format!("No-Vary-Search hint value contains an \"except\" dictionary value that is not a list of strings. See No-Vary-Search specification for more information: {}.", NO_VARY_SEARCH_SPEC_PROPOSAL_URL)),
        NoVarySearchParseError::kExceptWithoutTrueParams => Some(format!("No-Vary-Search hint value contains an \"except\" dictionary key without the \"params\" dictionary key being set to true. See No-Vary-Search specification for more information: {}.", NO_VARY_SEARCH_SPEC_PROPOSAL_URL)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::gurl;

    #[test]
    fn no_vary_search_has_boolean_params_member_test() {
        assert!(no_vary_search_has_boolean_params_member(b"params"));
        assert!(no_vary_search_has_boolean_params_member(b"params=?1"));
        assert!(no_vary_search_has_boolean_params_member(b"params=?0"));
        assert!(!no_vary_search_has_boolean_params_member(b"params=(\"a\")"));
        assert!(!no_vary_search_has_boolean_params_member(b"key-order"));
        assert!(!no_vary_search_has_boolean_params_member(b""));
    }

    #[test]
    fn empty_header_value_is_default_value_error() {
        let result =
            parse_no_vary_search_header_value(b"", &FeatureList::default(), &Histograms::default());
        assert_eq!(
            result,
            NoVarySearchWithParseError::ParseError(NoVarySearchParseError::kDefaultValue)
        );
    }

    #[test]
    fn key_order_false_keeps_a_non_default_value() {
        let result = parse_no_vary_search_header_value(
            b"key-order=?1",
            &FeatureList::default(),
            &Histograms::default(),
        );
        assert_eq!(
            result,
            NoVarySearchWithParseError::NoVarySearch(NoVarySearch {
                search_variance: SearchParamsVariance::NoVaryParams(vec![]),
                vary_on_key_order: false,
            })
        );
    }

    #[test]
    fn no_vary_search_dictionary_gives_search_variance() {
        let result = parse_no_vary_search_header_value(
            b"params=(\"a\")",
            &FeatureList::default(),
            &Histograms::default(),
        );
        let NoVarySearchWithParseError::NoVarySearch(no_vary_search) = result else {
            panic!("expected a No-Vary-Search value, got {result:?}");
        };
        // The key order varies by default.
        assert!(no_vary_search.vary_on_key_order);
        assert_eq!(
            no_vary_search.search_variance,
            SearchParamsVariance::NoVaryParams(vec!["a".to_string()])
        );
    }

    #[test]
    fn map_covers_every_parse_error() {
        assert_eq!(
            map_no_vary_search_error(ParseErrorEnum::Ok),
            NoVarySearchParseError::kOk
        );
        assert_eq!(
            map_no_vary_search_error(ParseErrorEnum::ExceptWithoutTrueParams),
            NoVarySearchParseError::kExceptWithoutTrueParams
        );
        assert_eq!(
            map_no_vary_search_error(ParseErrorEnum::ParamsNotStringList),
            NoVarySearchParseError::kParamsNotStringList
        );
    }

    #[test]
    fn console_message_is_none_for_ok() {
        assert_eq!(
            get_no_vary_search_console_message(
                NoVarySearchParseError::kOk,
                &gurl("https://a.com/")
            ),
            None
        );
        assert_eq!(
            get_no_vary_search_hint_console_message(NoVarySearchParseError::kOk),
            None
        );
    }

    #[test]
    fn console_message_names_the_url_and_the_spec() {
        let message = get_no_vary_search_console_message(
            NoVarySearchParseError::kNotDictionary,
            &gurl("https://a.com/x?y=1"),
        )
        .unwrap_or_default();
        assert_eq!(
            message,
            "No-Vary-Search header value received for prefetched url https://a.com/x?y=1 is not a dictionary as defined in RFC8941: https://www.rfc-editor.org/rfc/rfc8941.html#name-dictionaries. The header will be ignored. See No-Vary-Search specification for more information: https://wicg.github.io/nav-speculation/no-vary-search.html."
        );
    }

    #[test]
    fn hint_message_for_default_value() {
        assert_eq!(
            get_no_vary_search_hint_console_message(NoVarySearchParseError::kDefaultValue).unwrap_or_default(),
            "No-Vary-Search hint value is equivalent to the default behavior. No-Vary-Search hint can be safely removed. See No-Vary-Search specification for more information: https://wicg.github.io/nav-speculation/no-vary-search.html."
        );
    }
}
