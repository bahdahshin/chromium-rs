// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/preloading/prerender/prerender_navigation_utils.{h,cc}`.
//!
//! The C++ uses the public suffix graph that Chromium builds in. Here the caller
//! passes that graph as `graph`, and the URL functions as `deps`.

use net_base_s1::registry_controlled_domain::{
    same_domain_or_host_for_url_and_origin, PrivateRegistryFilter, SuffixSet,
};
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

/// Returns true if the response code is disallowed for prerendering (for example
/// 404). This is checked for the response of the main frame of a prerendered
/// page.
///
/// <https://wicg.github.io/nav-speculation/prerendering.html#no-bad-navs>
pub fn is_disallowed_http_response_code(response_code: i32) -> bool {
    // > - response's status is 204 or 205,
    if response_code == 204 || response_code == 205 {
        return true;
    }
    !(100..=399).contains(&response_code)
}

/// Returns true if `target_url` is in the same site as `origin`.
pub fn is_same_site<D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    target_url: &GURL,
    origin: &Origin,
) -> bool {
    target_url.scheme() == origin.scheme()
        && same_domain_or_host_for_url_and_origin(
            deps,
            graph,
            target_url,
            origin,
            PrivateRegistryFilter::IncludePrivateRegistries,
        )
}

/// Returns true if `target_url` is in the same site as `origin` but is another
/// origin.
pub fn is_same_site_cross_origin<D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    target_url: &GURL,
    origin: &Origin,
) -> bool {
    if !is_same_site(deps, graph, target_url, origin) {
        return false;
    }
    !origin.is_same_origin_with_url(deps, target_url)
}

/// Returns true if `target_url` is not in the same site as `origin`.
pub fn is_cross_site<D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    target_url: &GURL,
    origin: &Origin,
) -> bool {
    !is_same_site(deps, graph, target_url, origin)
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s1::registry_controlled_domain::RuleList;

    // No unit test exists for this file in the C++ tree. These checks follow
    // the conditions of the C++ code.
    #[test]
    fn disallowed_http_response_codes() {
        assert!(is_disallowed_http_response_code(204));
        assert!(is_disallowed_http_response_code(205));
        assert!(is_disallowed_http_response_code(404));
        assert!(is_disallowed_http_response_code(500));
        assert!(is_disallowed_http_response_code(99));
        assert!(is_disallowed_http_response_code(400));
        assert!(!is_disallowed_http_response_code(200));
        assert!(!is_disallowed_http_response_code(203));
        assert!(!is_disallowed_http_response_code(206));
        assert!(!is_disallowed_http_response_code(301));
        assert!(!is_disallowed_http_response_code(399));
        assert!(!is_disallowed_http_response_code(100));
    }

    #[test]
    fn site_relations() {
        let deps = url_parse_s1::Url::default();
        let graph = RuleList::new(&["com"], &[]);
        let origin = Origin::create(&deps, &url_parse_s1::gurl("https://a.example.com/"));

        // Same origin is same site, not cross origin.
        let same = url_parse_s1::gurl("https://a.example.com/page");
        assert!(is_same_site(&deps, &graph, &same, &origin));
        assert!(!is_same_site_cross_origin(&deps, &graph, &same, &origin));
        assert!(!is_cross_site(&deps, &graph, &same, &origin));

        // Another host of the same registrable domain is same site, cross origin.
        let sibling = url_parse_s1::gurl("https://b.example.com/");
        assert!(is_same_site(&deps, &graph, &sibling, &origin));
        assert!(is_same_site_cross_origin(&deps, &graph, &sibling, &origin));
        assert!(!is_cross_site(&deps, &graph, &sibling, &origin));

        // A different scheme is never the same site.
        let http = url_parse_s1::gurl("http://a.example.com/");
        assert!(!is_same_site(&deps, &graph, &http, &origin));
        assert!(is_cross_site(&deps, &graph, &http, &origin));

        // A different registrable domain is cross site.
        let other = url_parse_s1::gurl("https://other.com/");
        assert!(is_cross_site(&deps, &graph, &other, &origin));
    }
}
