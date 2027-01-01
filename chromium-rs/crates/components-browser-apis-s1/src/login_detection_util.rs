// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/login_detection/login_detection_util.h` and its `.cc`.
//!
//! The C++ reads the global `FeatureList` and the registry of public suffixes.
//! Here the feature list is passed in, and the suffix set and the IDNA
//! converter are passed in as traits, so nothing is global.

use std::collections::BTreeSet;

use chromium_base::feature::{Feature, FeatureList, ParamValue};
use chromium_base::strings::trim_ascii_whitespace;
use net_base_s1::registry_controlled_domain::{
    get_domain_and_registry_for_url, PrivateRegistryFilter, SuffixSet,
};
use third_party_api::icu::Idna;
use url_parse_s1::Url;
use url_s2::gurl::GURL;
use url_s3::scheme_host_port::SchemeHostPort;
use url_s3::url_canon_stdurl::default_port_for_scheme;

/// `login_detection::kLoginDetection`. It is enabled on every platform.
pub static LOGIN_DETECTION: Feature = Feature {
    name: "LoginDetection",
    enabled_by_default: true,
};

/// Returns the text of the parameter of `LOGIN_DETECTION` in the feature list,
/// or an empty text when it is not set (`GetFieldTrialParamValueByFeature`).
fn field_trial_param_value(features: &FeatureList, name: &str) -> String {
    features
        .param(&LOGIN_DETECTION, name)
        .unwrap_or("")
        .to_owned()
}

/// `base::SplitString(param, ",", TRIM_WHITESPACE, SPLIT_WANT_NONEMPTY)`: each
/// piece is trimmed, and the pieces that are empty after trimming are dropped.
fn split_trimmed_nonempty(text: &str) -> Vec<String> {
    text.split(',')
        .map(trim_ascii_whitespace)
        .filter(|piece| !piece.is_empty())
        .map(str::to_owned)
        .collect()
}

/// `login_detection::IsLoginDetectionFeatureEnabled`.
pub fn is_login_detection_feature_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&LOGIN_DETECTION)
}

/// `login_detection::GetSiteNameForURL`. Returns the scheme and the effective
/// TLD+1 of the URL, with the default port of the scheme. The other parts of
/// the URL are ignored.
///
/// # Panics
///
/// Panics when the URL is not HTTP or HTTPS, as the C++ `CHECK` does.
pub fn get_site_name_for_url(url: &GURL, suffixes: &dyn SuffixSet, idna: &dyn Idna) -> String {
    assert!(
        url.scheme_is_http_or_https(),
        "GetSiteNameForURL needs an HTTP(S) URL"
    );
    let deps = Url::default();
    let domain = get_domain_and_registry_for_url(
        &deps,
        suffixes,
        url,
        PrivateRegistryFilter::IncludePrivateRegistries,
    );
    let scheme = String::from_utf8_lossy(&url.get_scheme()).into_owned();
    let host = if domain.is_empty() {
        url.get_host()
    } else {
        domain.into_bytes()
    };
    // `url::PORT_UNSPECIFIED` is -1, which C++ turns into the 16-bit maximum.
    let port = default_port_for_scheme(scheme.as_bytes()) as u16;
    let serialized = SchemeHostPort::new(idna, scheme.as_bytes(), &host, port).serialize();
    String::from_utf8_lossy(&serialized).into_owned()
}

/// Sets of query parameters are `std::set`, which is sorted, so they are a
/// `BTreeSet`.
fn query_param_set(features: &FeatureList, name: &str, default: &str) -> BTreeSet<String> {
    let mut param = field_trial_param_value(features, name);
    if param.is_empty() {
        param = default.to_owned();
    }
    split_trimmed_nonempty(&param).into_iter().collect()
}

/// `login_detection::GetOAuthLoginStartQueryParams`.
pub fn get_oauth_login_start_query_params(features: &FeatureList) -> BTreeSet<String> {
    query_param_set(features, "oauth_login_start_request_params", "client_id")
}

/// `login_detection::GetOAuthLoginCompleteQueryParams`.
pub fn get_oauth_login_complete_query_params(features: &FeatureList) -> BTreeSet<String> {
    query_param_set(
        features,
        "oauth_login_complete_request_params",
        "code, access_token, id_token",
    )
}

/// `GetFieldTrialParamByFeatureAsInt`: the parameter as an integer, or the
/// default when it is not set or is not an integer. A negative value wraps,
/// as the C++ conversion to `size_t` does.
fn field_trial_param_as_int(features: &FeatureList, name: &str, default: i32) -> i32 {
    features
        .param(&LOGIN_DETECTION, name)
        .and_then(<i32 as ParamValue>::parse_param)
        .unwrap_or(default)
}

/// `login_detection::GetOAuthLoginFlowStartToCompleteLimit`. Allows 4
/// navigations, the OAuth start navigation included, by default.
pub fn get_oauth_login_flow_start_to_complete_limit(features: &FeatureList) -> usize {
    field_trial_param_as_int(features, "oauth_login_start_to_complete_limit", 4) as usize
}

/// `login_detection::GetOauthLoggedInSitesMaxSize`.
pub fn get_oauth_logged_in_sites_max_size(features: &FeatureList) -> usize {
    field_trial_param_as_int(features, "oauth_loggedin_sites_max_size", 100) as usize
}

/// `login_detection::GetLoggedInSitesFromFieldTrial`. The parameter is a comma
/// separated list of sites.
pub fn get_logged_in_sites_from_field_trial(features: &FeatureList) -> Vec<String> {
    let param = field_trial_param_value(features, "logged_in_sites");
    if param.is_empty() {
        return Vec::new();
    }
    split_trimmed_nonempty(&param)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An IDNA mapping that returns every host as it is. The hosts of these
    /// tests are already ASCII.
    struct PassThroughIdna;

    impl Idna for PassThroughIdna {
        fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
            Some(host.to_vec())
        }
    }

    fn rules() -> net_base_s1::registry_controlled_domain::RuleList {
        net_base_s1::registry_controlled_domain::RuleList::new(&["com", "co.uk"], &[])
    }

    fn url(spec: &str) -> GURL {
        url_parse_s1::gurl(spec)
    }

    #[test]
    fn feature_is_enabled_by_default() {
        let features = FeatureList::default();
        assert!(is_login_detection_feature_enabled(&features));
        let mut features = FeatureList::default();
        features.set_enabled(&LOGIN_DETECTION, false);
        assert!(!is_login_detection_feature_enabled(&features));
    }

    #[test]
    fn site_name_is_scheme_and_registrable_domain() {
        let suffixes = rules();
        let idna = PassThroughIdna;
        assert_eq!(
            get_site_name_for_url(&url("https://www.foo.com:1000/page.html"), &suffixes, &idna),
            "https://foo.com"
        );
        assert_eq!(
            get_site_name_for_url(&url("http://a.b.example.co.uk/x"), &suffixes, &idna),
            "http://example.co.uk"
        );
    }

    #[test]
    fn site_name_keeps_host_without_registry() {
        let suffixes = rules();
        let idna = PassThroughIdna;
        assert_eq!(
            get_site_name_for_url(&url("https://localhost:8443/"), &suffixes, &idna),
            "https://localhost"
        );
    }

    #[test]
    #[should_panic]
    fn site_name_rejects_non_http_urls() {
        let suffixes = rules();
        let idna = PassThroughIdna;
        let _ = get_site_name_for_url(&url("ftp://foo.com/"), &suffixes, &idna);
    }

    #[test]
    fn oauth_query_params_use_defaults() {
        let features = FeatureList::default();
        assert_eq!(
            get_oauth_login_start_query_params(&features),
            BTreeSet::from(["client_id".to_string()])
        );
        assert_eq!(
            get_oauth_login_complete_query_params(&features),
            BTreeSet::from([
                "access_token".to_string(),
                "code".to_string(),
                "id_token".to_string(),
            ])
        );
    }

    #[test]
    fn oauth_query_params_come_from_feature_params() {
        let mut features = FeatureList::default();
        features.set_param(
            &LOGIN_DETECTION,
            "oauth_login_start_request_params",
            " state , ,redirect_uri,",
        );
        assert_eq!(
            get_oauth_login_start_query_params(&features),
            BTreeSet::from(["redirect_uri".to_string(), "state".to_string()])
        );
    }

    #[test]
    fn numeric_limits_use_defaults_and_parameters() {
        let mut features = FeatureList::default();
        assert_eq!(get_oauth_login_flow_start_to_complete_limit(&features), 4);
        assert_eq!(get_oauth_logged_in_sites_max_size(&features), 100);
        features.set_param(&LOGIN_DETECTION, "oauth_login_start_to_complete_limit", "7");
        features.set_param(
            &LOGIN_DETECTION,
            "oauth_loggedin_sites_max_size",
            "not a number",
        );
        assert_eq!(get_oauth_login_flow_start_to_complete_limit(&features), 7);
        assert_eq!(get_oauth_logged_in_sites_max_size(&features), 100);
    }

    #[test]
    fn logged_in_sites_are_split() {
        let mut features = FeatureList::default();
        assert!(get_logged_in_sites_from_field_trial(&features).is_empty());
        features.set_param(&LOGIN_DETECTION, "logged_in_sites", "a.com, b.com ,,");
        assert_eq!(
            get_logged_in_sites_from_field_trial(&features),
            vec!["a.com".to_string(), "b.com".to_string()]
        );
    }
}
