// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/data_remover_util.{h,cc}`.
//!
//! The C++ filter reads the public suffix list from a global. Here the list is
//! given to [`bind_does_url_match_filter`] as `graph`, as a [`SuffixSet`].

use std::collections::BTreeSet;
use std::rc::Rc;

use chromium_mojom::services::network::public::mojom::clear_data_filter::ClearDataFilter_Type;
use net_base_s1::registry_controlled_domain::SuffixSet;
use net_http_s5::does_url_match_filter::{does_url_match_filter, UrlFilterType};
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `network::ConvertClearDataFilterType`.
pub fn convert_clear_data_filter_type(filter_type: ClearDataFilter_Type) -> UrlFilterType {
    if filter_type == ClearDataFilter_Type::DELETE_MATCHES {
        UrlFilterType::TrueIfMatches
    } else {
        UrlFilterType::FalseIfMatches
    }
}

/// `network::BindDoesUrlMatchFilter`. The origins and the domains are copied
/// into sets, so duplicates are removed. The returned callback owns `graph`.
pub fn bind_does_url_match_filter(
    filter_type: ClearDataFilter_Type,
    origins: &[Origin],
    domains: &[String],
    graph: Rc<dyn SuffixSet>,
) -> Rc<dyn Fn(&GURL) -> bool> {
    // `Origin` orders by its scheme, host and port, and its nonce does not
    // take part in the ordering, so the keys of the set do not change.
    #[allow(clippy::mutable_key_type)]
    let origin_set: BTreeSet<Origin> = origins.iter().cloned().collect();
    let domain_set: BTreeSet<String> = domains.iter().cloned().collect();
    let type_ = convert_clear_data_filter_type(filter_type);
    Rc::new(move |url: &GURL| {
        does_url_match_filter(type_, &origin_set, &domain_set, url, graph.as_ref())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::gurl;

    /// The public suffix list that the tests need: `com`.
    fn graph() -> Rc<dyn SuffixSet> {
        Rc::new(net_base_s1::registry_controlled_domain::RuleList::new(
            &["com"],
            &[],
        ))
    }

    fn origin(url: &str) -> Origin {
        Origin::create(&url_parse_s1::Url::default(), &gurl(url))
    }

    #[test]
    fn convert_clear_data_filter_type_test() {
        assert_eq!(
            convert_clear_data_filter_type(ClearDataFilter_Type::DELETE_MATCHES),
            UrlFilterType::TrueIfMatches
        );
        assert_eq!(
            convert_clear_data_filter_type(ClearDataFilter_Type::KEEP_MATCHES),
            UrlFilterType::FalseIfMatches
        );
    }

    #[test]
    fn bind_does_url_match_filter_origin() {
        let callback = bind_does_url_match_filter(
            ClearDataFilter_Type::DELETE_MATCHES,
            &[origin("https://example.com/")],
            &[],
            graph(),
        );
        assert!(callback(&gurl("https://example.com/fish.html")));
        assert!(!callback(&gurl("https://www.example/fish.html")));
    }

    #[test]
    fn bind_does_url_match_filter_domain() {
        let callback = bind_does_url_match_filter(
            ClearDataFilter_Type::DELETE_MATCHES,
            &[],
            &["example.com".to_string()],
            graph(),
        );
        assert!(callback(&gurl("https://example.com/frog.html")));
        assert!(callback(&gurl("http://www.example.com/")));
        assert!(!callback(&gurl("https://www.example/frog.html")));
    }

    #[test]
    fn bind_does_url_match_filter_filter_type() {
        let callback = bind_does_url_match_filter(
            ClearDataFilter_Type::KEEP_MATCHES,
            &[origin("https://example.com/")],
            &[],
            graph(),
        );
        // These expectations are the inverse of the origin test above.
        assert!(!callback(&gurl("https://example.com/fish.html")));
        assert!(callback(&gurl("https://www.example/fish.html")));
    }
}
