// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `oauth_login_detector_unittest.cc`.

use chromium_base::feature::FeatureList;
use components_browser_apis_s1::login_detection_util::LOGIN_DETECTION;
use net_base_s1::registry_controlled_domain::RuleList;
use third_party_api::icu::Idna;
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

use super::OAuthLoginDetector;

/// The IDNA converter of the tests: ASCII hosts are kept as they are.
struct AsciiIdna;

impl Idna for AsciiIdna {
    fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
        host.iter().all(|&c| c < 0x80).then(|| host.to_vec())
    }
}

/// The feature list of the tests: login detection is enabled, with the given
/// parameters.
fn features_with_params(params: &[(&str, &str)]) -> FeatureList {
    let mut features = FeatureList::default();
    features.set_enabled(&LOGIN_DETECTION, true);
    for (name, value) in params {
        features.set_param(&LOGIN_DETECTION, name, value);
    }
    features
}

/// A public suffix list with `com`, so that `foo.com` is a registrable domain.
fn suffixes() -> RuleList {
    RuleList::new(&["com"], &[])
}

fn url(spec: &str) -> GURL {
    gurl(spec)
}

#[test]
fn simple_oauth_login() {
    let features = features_with_params(&[]);
    let suffixes = suffixes();
    let idna = AsciiIdna;
    let mut detector = OAuthLoginDetector::new(&features, &suffixes, &idna);

    let login_info = detector
        .get_successful_login_flow_site(
            &url("https://foo.com/login.html"),
            &[
                url("https://oauth.com/authenticate?client_id=123"),
                url("https://foo.com/redirect?code=secret"),
            ],
        )
        .expect("login info");
    assert_eq!(login_info.oauth_provider_site, url("https://oauth.com/"));
    assert_eq!(login_info.oauth_requestor_site, url("https://foo.com"));
    assert!(detector.get_pop_up_login_flow_site().is_none());
}

#[test]
fn oauth_login_with_multiple_query_params() {
    let features = features_with_params(&[]);
    let suffixes = suffixes();
    let idna = AsciiIdna;
    let mut detector = OAuthLoginDetector::new(&features, &suffixes, &idna);

    let login_info = detector
        .get_successful_login_flow_site(
            &url("https://foo.com/login.html"),
            &[
                url("https://oauth.com/authenticate?client_id=123&redirect_uri=foo.com"),
                url("https://foo.com/redirect?scope=userinfo&code=secret"),
            ],
        )
        .expect("login info");
    assert_eq!(login_info.oauth_provider_site, url("https://oauth.com/"));
    assert_eq!(login_info.oauth_requestor_site, url("https://foo.com"));
    assert!(detector.get_pop_up_login_flow_site().is_none());
}

#[test]
fn oauth_login_with_param_in_ref() {
    // OAuth start with client_id in ref. This is no longer detected as an OAuth
    // start, because start params are not checked in the ref.
    let features = features_with_params(&[]);
    let suffixes = suffixes();
    let idna = AsciiIdna;
    let mut detector = OAuthLoginDetector::new(&features, &suffixes, &idna);

    assert!(detector
        .get_successful_login_flow_site(
            &url("https://foo.com/login.html"),
            &[
                url("https://oauth.com/authenticate#client_id=123"),
                url("https://foo.com/redirect?code=secret"),
            ],
        )
        .is_none());
    assert!(detector.get_pop_up_login_flow_site().is_none());
}

#[test]
fn oauth_login_with_complete_param_in_ref() {
    // OAuth completion with code, access_token or id_token in the ref.
    let features = features_with_params(&[]);
    let suffixes = suffixes();
    let idna = AsciiIdna;
    let mut detector = OAuthLoginDetector::new(&features, &suffixes, &idna);

    let login_info = detector
        .get_successful_login_flow_site(
            &url("https://foo.com/login.html"),
            &[
                url("https://oauth.com/authenticate?client_id=123"),
                url("https://foo.com/redirect#code=secret"),
            ],
        )
        .expect("login info");
    assert_eq!(login_info.oauth_provider_site, url("https://oauth.com/"));
    assert_eq!(login_info.oauth_requestor_site, url("https://foo.com"));

    let login_info = detector
        .get_successful_login_flow_site(
            &url("https://foo.com/login.html"),
            &[
                url("https://oauth.com/authenticate?client_id=123"),
                url("https://foo.com/redirect#access_token=token"),
            ],
        )
        .expect("login info");
    assert_eq!(login_info.oauth_provider_site, url("https://oauth.com/"));
    assert_eq!(login_info.oauth_requestor_site, url("https://foo.com"));

    let login_info = detector
        .get_successful_login_flow_site(
            &url("https://foo.com/login.html"),
            &[
                url("https://oauth.com/authenticate?client_id=123"),
                url("https://foo.com/redirect#id_token=token"),
            ],
        )
        .expect("login info");
    assert_eq!(login_info.oauth_provider_site, url("https://oauth.com/"));
    assert_eq!(login_info.oauth_requestor_site, url("https://foo.com"));
    assert!(detector.get_pop_up_login_flow_site().is_none());
}

#[test]
fn oauth_login_with_all_params_in_ref() {
    // OAuth start and completion with params in the ref. The start is not
    // detected, because start params are not checked in the ref. Completion
    // params in the ref are still checked.
    let features = features_with_params(&[]);
    let suffixes = suffixes();
    let idna = AsciiIdna;
    let mut detector = OAuthLoginDetector::new(&features, &suffixes, &idna);

    assert!(detector
        .get_successful_login_flow_site(
            &url("https://foo.com/login.html"),
            &[
                url("https://oauth.com/authenticate#client_id=123"),
                url("https://foo.com/redirect#code=secret"),
            ],
        )
        .is_none());
    assert!(detector.get_pop_up_login_flow_site().is_none());
}

#[test]
fn oauth_login_with_non_key_value_ref_at_start() {
    // OAuth start with a non-key-value ref. This is not an OAuth start.
    let features = features_with_params(&[]);
    let suffixes = suffixes();
    let idna = AsciiIdna;
    let mut detector = OAuthLoginDetector::new(&features, &suffixes, &idna);

    assert!(detector
        .get_successful_login_flow_site(
            &url("https://foo.com/login.html"),
            &[
                url("https://oauth.com/authenticate#randomstring"),
                url("https://foo.com/redirect?code=secret"),
            ],
        )
        .is_none());
    assert!(detector.get_pop_up_login_flow_site().is_none());
}

#[test]
fn oauth_login_with_non_key_value_ref_at_complete() {
    // OAuth completion with a non-key-value ref. This is not a completion.
    let features = features_with_params(&[]);
    let suffixes = suffixes();
    let idna = AsciiIdna;
    let mut detector = OAuthLoginDetector::new(&features, &suffixes, &idna);

    assert!(detector
        .get_successful_login_flow_site(
            &url("https://foo.com/login.html"),
            &[
                url("https://oauth.com/authenticate?client_id=123"),
                url("https://foo.com/redirect#randomstring"),
            ],
        )
        .is_none());
    assert!(detector.get_pop_up_login_flow_site().is_none());
}

#[test]
fn oauth_login_with_non_key_value_ref_at_start_and_complete() {
    // OAuth start and completion with non-key-value refs. This is not a flow.
    let features = features_with_params(&[]);
    let suffixes = suffixes();
    let idna = AsciiIdna;
    let mut detector = OAuthLoginDetector::new(&features, &suffixes, &idna);

    assert!(detector
        .get_successful_login_flow_site(
            &url("https://foo.com/login.html"),
            &[
                url("https://oauth.com/authenticate#randomstring1"),
                url("https://foo.com/redirect#randomstring2"),
            ],
        )
        .is_none());
    assert!(detector.get_pop_up_login_flow_site().is_none());
}

#[test]
fn oauth_login_with_mixed_ref_at_start() {
    // A start ref with a valid param and a non-key-value part. The start is not
    // detected, because start params are not checked in the ref.
    let features = features_with_params(&[]);
    let suffixes = suffixes();
    let idna = AsciiIdna;
    let mut detector = OAuthLoginDetector::new(&features, &suffixes, &idna);

    assert!(detector
        .get_successful_login_flow_site(
            &url("https://foo.com/login.html"),
            &[
                url("https://oauth.com/authenticate#client_id=123&random"),
                url("https://foo.com/redirect?code=secret"),
            ],
        )
        .is_none());
    assert!(detector.get_pop_up_login_flow_site().is_none());
}

#[test]
fn oauth_login_requiring_multiple_query_params() {
    let features = features_with_params(&[
        ("oauth_login_start_request_params", "client_id,redirect_uri"),
        ("oauth_login_complete_request_params", "scope,code"),
    ]);
    let suffixes = suffixes();
    let idna = AsciiIdna;
    let mut detector = OAuthLoginDetector::new(&features, &suffixes, &idna);

    let login_info = detector
        .get_successful_login_flow_site(
            &url("https://foo.com/login.html"),
            &[
                url("https://oauth.com/authenticate?client_id=123&redirect_uri=foo.com"),
                url("https://foo.com/redirect?scope=userinfo&code=secret"),
            ],
        )
        .expect("login info");
    assert_eq!(login_info.oauth_provider_site, url("https://oauth.com/"));
    assert_eq!(login_info.oauth_requestor_site, url("https://foo.com"));
    assert!(detector.get_pop_up_login_flow_site().is_none());
}

#[test]
fn oauth_login_missing_multiple_query_params() {
    let features = features_with_params(&[
        ("oauth_login_start_request_params", "client_id,redirect_uri"),
        ("oauth_login_complete_request_params", "scope,code"),
    ]);
    let suffixes = suffixes();
    let idna = AsciiIdna;
    let mut detector = OAuthLoginDetector::new(&features, &suffixes, &idna);

    // Success if any of the params exist in the URL.
    assert!(detector
        .get_successful_login_flow_site(
            &url("https://foo.com/login.html"),
            &[
                url("https://oauth.com/authenticate?client_id=123"),
                url("https://foo.com/redirect?code=secret"),
            ],
        )
        .is_some());
    assert!(detector.get_pop_up_login_flow_site().is_none());
}

#[test]
fn login_not_detected_for_http() {
    let features = features_with_params(&[]);
    let suffixes = suffixes();
    let idna = AsciiIdna;
    let mut detector = OAuthLoginDetector::new(&features, &suffixes, &idna);

    assert!(detector
        .get_successful_login_flow_site(
            &url("https://foo.com/login.html"),
            &[
                url("http://oauth.com/authenticate?client_id=123"),
                url("http://foo.com/redirect?code=secret"),
            ],
        )
        .is_none());
    assert!(detector.get_pop_up_login_flow_site().is_none());
}

#[test]
fn intermediate_navigations_after_oauth_start() {
    let features = features_with_params(&[]);
    let suffixes = suffixes();
    let idna = AsciiIdna;
    let mut detector = OAuthLoginDetector::new(&features, &suffixes, &idna);

    assert!(detector
        .get_successful_login_flow_site(
            &url("https://foo.com/login.html"),
            &[
                url("https://oauth.com/authenticate?client_id=123"),
                url("https://oauth.com/login"),
            ],
        )
        .is_none());
    assert!(detector
        .get_successful_login_flow_site(
            &url("https://oauth.com/login"),
            &[
                url("https://oauth.com/login?username=123&password=123"),
                url("https://oauth.com/relogin"),
            ],
        )
        .is_none());
    assert!(detector
        .get_successful_login_flow_site(
            &url("https://oauth.com/relogin"),
            &[
                url("https://oauth.com/login?username=123&password=123"),
                url("https://oauth.com/relogin"),
            ],
        )
        .is_none());
    assert!(detector
        .get_successful_login_flow_site(
            &url("https://oauth.com/relogin"),
            &[
                url("https://oauth.com/login?username=123&password=123"),
                url("https://oauth.com/loginsuccess"),
                url("https://foo.com/redirect?code=secret"),
            ],
        )
        .is_some());
    assert!(detector.get_pop_up_login_flow_site().is_none());
}

#[test]
fn too_many_intermediate_navigations_after_oauth_start() {
    let features = features_with_params(&[]);
    let suffixes = suffixes();
    let idna = AsciiIdna;
    let mut detector = OAuthLoginDetector::new(&features, &suffixes, &idna);

    assert!(detector
        .get_successful_login_flow_site(
            &url("https://foo.com/login.html"),
            &[
                url("https://oauth.com/authenticate?client_id=123"),
                url("https://oauth.com/login"),
            ],
        )
        .is_none());
    assert!(detector
        .get_successful_login_flow_site(
            &url("https://oauth.com/login"),
            &[
                url("https://oauth.com/login?username=123&password=123"),
                url("https://oauth.com/relogin"),
            ],
        )
        .is_none());
    assert!(detector
        .get_successful_login_flow_site(
            &url("https://oauth.com/relogin"),
            &[
                url("https://oauth.com/login?username=123&password=123"),
                url("https://oauth.com/relogin"),
            ],
        )
        .is_none());
    assert!(detector
        .get_successful_login_flow_site(
            &url("https://oauth.com/relogin"),
            &[
                url("https://oauth.com/login?username=123&password=123"),
                url("https://oauth.com/relogin"),
            ],
        )
        .is_none());
    assert!(detector
        .get_successful_login_flow_site(
            &url("https://oauth.com/relogin"),
            &[
                url("https://oauth.com/login?username=123&password=123"),
                url("https://oauth.com/loginsuccess"),
                url("https://foo.com/redirect?code=secret"),
            ],
        )
        .is_none());
    assert!(detector.get_pop_up_login_flow_site().is_none());
}

#[test]
fn redirect_navigations_after_oauth_start() {
    let features = features_with_params(&[]);
    let suffixes = suffixes();
    let idna = AsciiIdna;
    let mut detector = OAuthLoginDetector::new(&features, &suffixes, &idna);

    let _login_info = detector.get_successful_login_flow_site(
        &url("https://foo.com/login.html"),
        &[
            url("https://oauth.com/authenticate?client_id=123"),
            url("https://oauth.com/login"),
            url("https://oauth.com/loginfailed"),
            url("https://oauth.com/relogin"),
            url("https://oauth.com/loginsuccess"),
            url("https://foo.com/redirect?code=secret"),
        ],
    );
    assert!(detector.get_pop_up_login_flow_site().is_none());
}

#[test]
fn intermediate_navigations_to_other_sites() {
    let features = features_with_params(&[]);
    let suffixes = suffixes();
    let idna = AsciiIdna;
    let mut detector = OAuthLoginDetector::new(&features, &suffixes, &idna);

    let login_info = detector
        .get_successful_login_flow_site(
            &url("https://foo.com/login.html"),
            &[
                url("https://oauth.com/authenticate?client_id=123"),
                url("https://bar.com/page.html"),
                url("https://foo.com/redirect?code=secret"),
            ],
        )
        .expect("login info");
    assert_eq!(login_info.oauth_provider_site, url("https://oauth.com/"));
    assert_eq!(login_info.oauth_requestor_site, url("https://foo.com"));
    assert!(detector.get_pop_up_login_flow_site().is_none());
}

#[test]
fn different_oauth_completion_site() {
    let features = features_with_params(&[]);
    let suffixes = suffixes();
    let idna = AsciiIdna;
    let mut detector = OAuthLoginDetector::new(&features, &suffixes, &idna);

    let login_info = detector
        .get_successful_login_flow_site(
            &url("https://foo.com/login.html"),
            &[
                url("https://oauth.com/authenticate?client_id=123"),
                url("https://fooauth.com/redirect?code=secret"),
            ],
        )
        .expect("login info");
    assert_eq!(login_info.oauth_provider_site, url("https://oauth.com/"));
    assert_eq!(login_info.oauth_requestor_site, url("https://foo.com"));
    assert!(detector.get_pop_up_login_flow_site().is_none());
}

#[test]
fn oauth_completion_on_oauth_provider_site() {
    let features = features_with_params(&[]);
    let suffixes = suffixes();
    let idna = AsciiIdna;
    let mut detector = OAuthLoginDetector::new(&features, &suffixes, &idna);

    assert!(detector
        .get_successful_login_flow_site(
            &url("https://foo.com/login.html"),
            &[
                url("https://oauth.com/authenticate?client_id=123"),
                url("https://oauth.com/redirect?code=secret"),
            ],
        )
        .is_none());
    assert!(detector.get_pop_up_login_flow_site().is_none());
}

#[test]
fn pop_up_login_flow() {
    let features = features_with_params(&[]);
    let suffixes = suffixes();
    let idna = AsciiIdna;
    let mut detector = OAuthLoginDetector::new(&features, &suffixes, &idna);

    detector.did_open_as_pop_up(&url("https://www.foo.com"));
    assert!(detector
        .get_successful_login_flow_site(
            &GURL::default(),
            &[url("https://oauth.com/authenticate?client_id=123")],
        )
        .is_none());
    let login_info = detector.get_pop_up_login_flow_site().expect("login info");
    assert_eq!(login_info.oauth_provider_site, url("https://oauth.com/"));
    assert_eq!(login_info.oauth_requestor_site, url("https://www.foo.com"));
}

#[test]
fn pop_up_login_flow_non_oauth_provider_navigations() {
    let features = features_with_params(&[]);
    let suffixes = suffixes();
    let idna = AsciiIdna;
    let mut detector = OAuthLoginDetector::new(&features, &suffixes, &idna);

    detector.did_open_as_pop_up(&url("https://www.foo.com"));
    assert!(detector
        .get_successful_login_flow_site(
            &GURL::default(),
            &[
                url("https://oauth.com/authenticate?client_id=123"),
                url("https://bar.com/non-oauth-provider.html"),
            ],
        )
        .is_none());
    assert!(detector.get_pop_up_login_flow_site().is_none());
}

#[test]
fn new_window_login_flow() {
    let features = features_with_params(&[]);
    let suffixes = suffixes();
    let idna = AsciiIdna;
    let mut detector = OAuthLoginDetector::new(&features, &suffixes, &idna);

    // An empty URL, due to the initial navigation.
    let login_info = detector
        .get_successful_login_flow_site(
            &GURL::default(),
            &[
                url("https://www.foo.com/login.html"),
                url("https://oauth.com/authenticate?client_id=123"),
                url("https://foo.com/redirect?code=secret"),
            ],
        )
        .expect("login info");
    assert_eq!(login_info.oauth_provider_site, url("https://oauth.com/"));
    assert_eq!(login_info.oauth_requestor_site, url("https://www.foo.com"));
}
