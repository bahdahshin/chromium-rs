// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/network/public/cpp/connection_allowlist.{h,cc}.
//!
//! The C++ `ConnectionAllowlistMatchesUrl` calls `SimpleUrlPatternMatcher::Create`
//! with no engine: the URL pattern parser and regular expressions are
//! `liburlpattern` and `re2` in C++. Here the engine is a parameter, which
//! implements [`UrlPatternEngine`], so the caller supplies it.

use chromium_base::token::UnguessableToken;
use chromium_mojom::services::network::public::mojom::connection_allowlist::ConnectionAllowlistIssue;
use components_sync_device_info_s1::simple_url_pattern_matcher::{
    SimpleUrlPatternMatcher, UrlPatternEngine,
};
use url_s2::gurl::GURL;

/// `ConnectionAllowlist::RedirectBehavior`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RedirectBehavior {
    Allow,
    Block,
}

/// `ConnectionAllowlist::WebRtcBehavior`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WebRtcBehavior {
    Allow,
    Block,
}

/// `network::ConnectionAllowlist`: the data of a parsed `Connection-Allowlist`
/// or `Connection-Allowlist-Report-Only` header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectionAllowlist {
    pub allowlist: Vec<String>,
    pub reporting_endpoint: Option<String>,
    pub issues: Vec<ConnectionAllowlistIssue>,
    pub redirect_behavior: RedirectBehavior,
    pub webrtc_behavior: WebRtcBehavior,
    /// True when the `response-origin` token was present but its resolution
    /// was deferred. See the C++ header for the details.
    pub match_response_origin: bool,
    /// The original serialized value this allowlist was parsed from. Empty
    /// unless the producer of the requirement populated it.
    pub serialized_value: String,
}

impl Default for ConnectionAllowlist {
    /// The C++ defaults: no entries, and both behaviours block.
    fn default() -> Self {
        Self {
            allowlist: Vec::new(),
            reporting_endpoint: None,
            issues: Vec::new(),
            redirect_behavior: RedirectBehavior::Block,
            webrtc_behavior: WebRtcBehavior::Block,
            match_response_origin: false,
            serialized_value: String::new(),
        }
    }
}

/// `ConnectionAllowlistMatchesUrl`. Local schemes always match. An entry that
/// the pattern parser rejects matches nothing. The C++ skips it too, and does
/// not report it as an issue, since the issue reporting is not in this port.
pub fn connection_allowlist_matches_url<E: UrlPatternEngine>(
    engine: &E,
    connection_allowlist: &ConnectionAllowlist,
    url: &GURL,
) -> bool {
    // Local schemes don't touch the network, so they bypass the allowlist.
    if url.scheme_is_local() {
        return true;
    }
    for url_string in &connection_allowlist.allowlist {
        let Ok(matcher) = SimpleUrlPatternMatcher::create(engine, url_string, None) else {
            continue;
        };
        if matcher.match_url(engine, url) {
            return true;
        }
    }
    false
}

/// `ConnectionAllowlistSubsumes`: true if `candidate` is at least as strict as
/// `required`. The entries are compared as strings, so the caller resolves
/// `response-origin` first.
pub fn connection_allowlist_subsumes(
    required: &ConnectionAllowlist,
    candidate: &ConnectionAllowlist,
) -> bool {
    // Every endpoint the candidate would permit must also be permitted by the
    // required allowlist. An empty candidate is trivially subsumed.
    for entry in &candidate.allowlist {
        if !required.allowlist.contains(entry) {
            return false;
        }
    }

    // kBlock is stricter than kAllow, so the only disallowed combination is
    // `required` blocking while `candidate` would allow.
    if required.redirect_behavior == RedirectBehavior::Block
        && candidate.redirect_behavior == RedirectBehavior::Allow
    {
        return false;
    }
    if required.webrtc_behavior == WebRtcBehavior::Block
        && candidate.webrtc_behavior == WebRtcBehavior::Allow
    {
        return false;
    }

    true
}

/// `network::ConnectionAllowlists`: the allowlists of one response.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConnectionAllowlists {
    pub response_url: GURL,
    pub enforced: Option<ConnectionAllowlist>,
    pub report_only: Option<ConnectionAllowlist>,
    pub reporting_source: Option<UnguessableToken>,
}

#[cfg(test)]
mod tests {
    use super::*;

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

        // A candidate whose endpoints are a subset is at least as strict.
        let subset = list(&["https://a.example/"]);
        assert!(connection_allowlist_subsumes(&required, &subset));

        // An equal candidate is subsumed.
        assert!(connection_allowlist_subsumes(&required, &required));

        // An empty candidate is trivially subsumed (it is maximally strict).
        let empty = ConnectionAllowlist::default();
        assert!(connection_allowlist_subsumes(&required, &empty));

        // A candidate permitting an endpoint not in `required` is not subsumed.
        let superset = list(&["https://a.example/", "https://c.example/"]);
        assert!(!connection_allowlist_subsumes(&required, &superset));

        // Comparison is syntactic: a differently spelled pattern is not subsumed.
        let different_spelling = list(&["https://a.example"]);
        assert!(!connection_allowlist_subsumes(
            &required,
            &different_spelling
        ));
    }

    /// `ConnectionAllowlistParserTest.SubsumesRedirectAndWebRtcStrictness`.
    #[test]
    fn subsumes_redirect_and_webrtc_strictness() {
        // Redirect and WebRTC default to block.
        let required = ConnectionAllowlist::default();
        assert_eq!(required.redirect_behavior, RedirectBehavior::Block);
        assert_eq!(required.webrtc_behavior, WebRtcBehavior::Block);

        // A candidate that blocks both is at least as strict.
        let strict = ConnectionAllowlist::default();
        assert!(connection_allowlist_subsumes(&required, &strict));

        // A candidate that allows redirects when `required` blocks is not subsumed.
        let allows_redirects = ConnectionAllowlist {
            redirect_behavior: RedirectBehavior::Allow,
            ..ConnectionAllowlist::default()
        };
        assert!(!connection_allowlist_subsumes(&required, &allows_redirects));

        // The same for WebRTC.
        let allows_webrtc = ConnectionAllowlist {
            webrtc_behavior: WebRtcBehavior::Allow,
            ..ConnectionAllowlist::default()
        };
        assert!(!connection_allowlist_subsumes(&required, &allows_webrtc));

        // When `required` itself allows redirects/WebRTC, a candidate that allows
        // them is still subsumed (the candidate need not be stricter than required).
        let lenient = ConnectionAllowlist {
            redirect_behavior: RedirectBehavior::Allow,
            webrtc_behavior: WebRtcBehavior::Allow,
            ..ConnectionAllowlist::default()
        };
        assert!(connection_allowlist_subsumes(&lenient, &allows_redirects));
        assert!(connection_allowlist_subsumes(&lenient, &strict));
    }
}
