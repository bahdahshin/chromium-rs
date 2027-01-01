// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/login_detection/oauth_login_detector.h` and `.cc`: detects an
//! OAuth login flow from the navigations of a tab, and the popup based login
//! flow from the opener of a popup.
//!
//! Differences from the C++:
//!
//! - The C++ reads the global feature list, the registry of public suffixes and
//!   the IDNA converter. Here they are passed in: the feature list as a
//!   reference to [`OAuthLoginDetector::new`], and the suffix set and the IDNA
//!   converter as traits. The feature parameters are read at each call, as the
//!   C++ reads them.
//! - The header's `std::set` of query parameters is a `BTreeSet`, which keeps
//!   the same order.
//! - The `CHECK` in the constructor and in `CheckSuccessfulLoginCompletion` are
//!   `assert!`s.

use std::collections::{BTreeMap, BTreeSet};

use chromium_base::feature::FeatureList;
use components_browser_apis_s1::login_detection_util::{
    get_oauth_login_complete_query_params, get_oauth_login_flow_start_to_complete_limit,
    get_oauth_login_start_query_params, get_site_name_for_url, is_login_detection_feature_enabled,
};
use net_base_s1::registry_controlled_domain::SuffixSet;
use net_base_s1::url_util::get_value_for_key_in_query;
use third_party_api::icu::Idna;
use url_parse_s1::Url;
use url_s2::gurl::GURL;

/// The separator between the pairs of a ref or a query (`kQuerySeparator`).
const QUERY_SEPARATOR: u8 = b'&';
/// The separator of a key and its value (`kKeyValueSeparator`).
const KEY_VALUE_SEPARATOR: u8 = b'=';

/// `OAuthLoginDetector::OAuthLoginFlowInfo`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OAuthLoginFlowInfo {
    /// Number of navigations since the start of the OAuth login flow was
    /// detected. The default starts from 1, as the start navigation counts.
    pub count_navigations_since_login_flow_start: usize,
    /// The OAuth provider site.
    pub oauth_provider_site: GURL,
    /// The OAuth requestor site that started the login flow.
    pub oauth_requestor_site: GURL,
}

impl OAuthLoginFlowInfo {
    /// `OAuthLoginFlowInfo(oauth_provider_site, oauth_requestor_site)`.
    pub fn new(oauth_provider_site: GURL, oauth_requestor_site: GURL) -> Self {
        Self {
            count_navigations_since_login_flow_start: 1,
            oauth_provider_site,
            oauth_requestor_site,
        }
    }
}

/// `SplitUrl`: the `key=value` pairs of a query or a ref. A pair without `=`
/// is skipped, and the first pair of a key wins, as `flat_map::emplace` does.
fn split_url(url: &[u8]) -> BTreeMap<Vec<u8>, Vec<u8>> {
    let mut url_map = BTreeMap::new();
    for fragment in url.split(|&b| b == QUERY_SEPARATOR) {
        // TRIM_WHITESPACE and SPLIT_WANT_NONEMPTY: the trimmed piece must not be
        // empty. The trim uses the ASCII whitespace of `base::IsAsciiWhitespace`.
        let fragment = trim_ascii_whitespace(fragment);
        if fragment.is_empty() {
            continue;
        }
        let Some(start) = fragment.iter().position(|&b| b == KEY_VALUE_SEPARATOR) else {
            continue;
        };
        let key = &fragment[..start];
        let value = &fragment[start + 1..];
        url_map
            .entry(key.to_vec())
            .or_insert_with(|| value.to_vec());
    }
    url_map
}

/// `base::TRIM_WHITESPACE` on bytes: the six ASCII whitespace characters.
fn trim_ascii_whitespace(text: &[u8]) -> &[u8] {
    let is_space = |b: &u8| matches!(*b, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c);
    let start = text.iter().position(|b| !is_space(b)).unwrap_or(text.len());
    let end = text
        .iter()
        .rposition(|b| !is_space(b))
        .map_or(start, |i| i + 1);
    &text[start..end.max(start)]
}

/// `DoesAnyQueryParamExist`: whether the query of `url` has one of the
/// `request_params`, or, when `should_check_ref` is set, whether its ref has
/// one of them as a key.
fn does_any_query_param_exist(
    request_params: &BTreeSet<String>,
    url: &GURL,
    should_check_ref: bool,
) -> bool {
    let check_ref = should_check_ref && url.has_ref();
    if !url.has_query() && !check_ref {
        return false;
    }
    for param in request_params {
        if get_value_for_key_in_query(url, param).is_some() {
            return true;
        }
        if !check_ref {
            continue;
        }
        let url_ref = url.get_ref();
        let url_map = split_url(&url_ref);
        if url_map.contains_key(param.as_bytes()) {
            return true;
        }
    }
    false
}

/// The origin of `url`, as `DeprecatedGetOriginAsURL()`.
fn origin_of(url: &GURL) -> GURL {
    url.deprecated_get_origin_as_url(&Url::default())
}

/// `OAuthLoginDetector`.
pub struct OAuthLoginDetector<'a> {
    features: &'a FeatureList,
    suffixes: &'a dyn SuffixSet,
    idna: &'a dyn Idna,
    /// `login_flow_start_query_params_`.
    login_flow_start_query_params: BTreeSet<String>,
    /// `login_flow_complete_query_params_`.
    login_flow_complete_query_params: BTreeSet<String>,
    /// The ongoing login flow, if any.
    login_flow_info: Option<OAuthLoginFlowInfo>,
    /// The site that opened this detector as a popup, if it was opened as one.
    popup_opener_navigation_site: Option<GURL>,
}

impl<'a> OAuthLoginDetector<'a> {
    /// `OAuthLoginDetector()`.
    ///
    /// # Panics
    ///
    /// Panics if the login detection feature is not enabled, as the C++ `CHECK`
    /// does.
    pub fn new(features: &'a FeatureList, suffixes: &'a dyn SuffixSet, idna: &'a dyn Idna) -> Self {
        assert!(
            is_login_detection_feature_enabled(features),
            "the login detection feature must be enabled"
        );
        Self {
            features,
            suffixes,
            idna,
            login_flow_start_query_params: get_oauth_login_start_query_params(features),
            login_flow_complete_query_params: get_oauth_login_complete_query_params(features),
            login_flow_info: None,
            popup_opener_navigation_site: None,
        }
    }

    /// `GetSuccessfulLoginFlowSite`: processes the `redirect_chain` of one
    /// navigation. Returns the login information when a login flow has
    /// completed. `prev_navigation_url` is invalid when there was no previous
    /// navigation.
    pub fn get_successful_login_flow_site(
        &mut self,
        prev_navigation_url: &GURL,
        redirect_chain: &[GURL],
    ) -> Option<OAuthLoginFlowInfo> {
        for (i, navigation_url) in redirect_chain.iter().enumerate() {
            // Allow login flows to be detected only on HTTPS pages.
            if !navigation_url.scheme_is(b"https") {
                self.login_flow_info = None;
                return None;
            }

            // Check for OAuth login completion.
            if self.login_flow_info.is_some()
                && self.check_successful_login_completion(navigation_url)
            {
                let info = self.login_flow_info.take()?;
                return Some(OAuthLoginFlowInfo::new(
                    info.oauth_provider_site,
                    info.oauth_requestor_site,
                ));
            }

            // Check for the start of a login flow.
            if self.login_flow_info.is_none()
                && does_any_query_param_exist(
                    &self.login_flow_start_query_params,
                    navigation_url,
                    false,
                )
            {
                if let Some(opener_site) = self.popup_opener_navigation_site.clone() {
                    // When this detector is opened for a popup window, the site of
                    // the opener window is the OAuth requestor site.
                    self.login_flow_info = Some(OAuthLoginFlowInfo::new(
                        origin_of(navigation_url),
                        opener_site,
                    ));
                } else if prev_navigation_url.is_valid()
                    && prev_navigation_url.scheme_is_http_or_https()
                {
                    self.login_flow_info = Some(OAuthLoginFlowInfo::new(
                        origin_of(navigation_url),
                        origin_of(prev_navigation_url),
                    ));
                } else if i != 0 {
                    // Treat the start of the redirect chain as the previous
                    // navigation. This detects a new window that is opened to
                    // perform the OAuth login.
                    if let Some(first) = redirect_chain.first() {
                        self.login_flow_info = Some(OAuthLoginFlowInfo::new(
                            origin_of(navigation_url),
                            origin_of(first),
                        ));
                    }
                }
            }
        }

        if let Some(info) = self.login_flow_info.as_mut() {
            info.count_navigations_since_login_flow_start += 1;
        }
        None
    }

    /// `DidOpenAsPopUp`: this detector is for a popup whose opener was at
    /// `opener_navigation_url`. Only an HTTPS opener is kept.
    pub fn did_open_as_pop_up(&mut self, opener_navigation_url: &GURL) {
        if opener_navigation_url.is_valid() && opener_navigation_url.scheme_is(b"https") {
            self.popup_opener_navigation_site = Some(origin_of(opener_navigation_url));
        }
    }

    /// `GetPopUpLoginFlowSite`: the login information of a popup login flow.
    pub fn get_pop_up_login_flow_site(&self) -> Option<OAuthLoginFlowInfo> {
        // OAuth has never started.
        let info = self.login_flow_info.as_ref()?;
        // Only consider OAuth completion when this is a popup window.
        self.popup_opener_navigation_site.as_ref()?;
        Some(OAuthLoginFlowInfo::new(
            info.oauth_provider_site.clone(),
            info.oauth_requestor_site.clone(),
        ))
    }

    /// `CheckSuccessfulLoginCompletion`: whether the login flow completed with
    /// this navigation. Clears the state when the completion is detected or can
    /// no longer happen.
    ///
    /// # Panics
    ///
    /// Panics if no login flow is ongoing, as the C++ `CHECK` does.
    fn check_successful_login_completion(&mut self, navigation_url: &GURL) -> bool {
        let Some(info) = self.login_flow_info.as_ref() else {
            panic!("CheckSuccessfulLoginCompletion needs an ongoing login flow");
        };

        // The login flow had started before, and must complete within the
        // navigation limit.
        if info.count_navigations_since_login_flow_start
            > get_oauth_login_flow_start_to_complete_limit(self.features)
        {
            // Navigation limit reached: the login flow never started.
            self.login_flow_info = None;
            return false;
        }

        // The completion returns the code and the token to the requestor site,
        // so it does not happen on the OAuth provider site.
        let provider_site = info.oauth_provider_site.clone();
        if get_site_name_for_url(navigation_url, self.suffixes, self.idna)
            == get_site_name_for_url(&provider_site, self.suffixes, self.idna)
        {
            return false;
        }

        // The completion parameters may be in the query or in the ref.
        if does_any_query_param_exist(&self.login_flow_complete_query_params, navigation_url, true)
        {
            return true;
        }

        // A popup based login completion only navigates within the provider site.
        if self.popup_opener_navigation_site.is_some() {
            self.login_flow_info = None;
        }
        false
    }
}

#[cfg(test)]
mod tests;
