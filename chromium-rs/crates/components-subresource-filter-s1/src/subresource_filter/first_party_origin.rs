// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/subresource_filter/core/common/first_party_origin.h` and
//! `.cc`.
//!
//! The C++ registry of public suffixes is global. Here the functions take the
//! suffix graph, `graph`, and the URL functions, `deps`, as parameters. The
//! tests use [`RuleList`], which is a plain list of suffixes.

use std::cell::{Cell, RefCell};

use net_base_s1::registry_controlled_domain::{
    same_domain_or_host_for_url_and_origin, PrivateRegistryFilter, SuffixSet,
};
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

/// `IsThirdPartyImpl`: the URL is not on the same domain as the origin, or on
/// the same host.
fn is_third_party_impl<D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    url: &GURL,
    first_party_origin: &Origin,
) -> bool {
    !same_domain_or_host_for_url_and_origin(
        deps,
        graph,
        url,
        first_party_origin,
        PrivateRegistryFilter::IncludePrivateRegistries,
    )
}

/// Encapsulates the first-party origin of a document, and checks quickly
/// whether a URL is third-party in relation to that origin.
///
/// It keeps a one-entry cache for the case when many consecutive URLs have the
/// same host. The cache stores only the host of the last checked URL, which is
/// correct because the result depends only on the host for a non-empty host.
#[derive(Debug)]
pub struct FirstPartyOrigin {
    document_origin: Origin,
    /// The host of the last checked URL, as bytes.
    last_checked_host: RefCell<Vec<u8>>,
    last_checked_host_was_third_party: Cell<bool>,
}

impl FirstPartyOrigin {
    /// Takes the origin of the document.
    pub fn new(document_origin: Origin) -> Self {
        Self {
            document_origin,
            last_checked_host: RefCell::new(Vec::new()),
            last_checked_host_was_third_party: Cell::new(false),
        }
    }

    /// The origin of the document.
    pub fn origin(&self) -> &Origin {
        &self.document_origin
    }

    /// `IsThirdParty(url)`: whether `url` is third-party in relation to this
    /// origin. May return a cached value, and updates the cache.
    pub fn is_third_party<D: UrlFunctions>(
        &self,
        deps: &D,
        graph: &dyn SuffixSet,
        url: &GURL,
    ) -> bool {
        if self.document_origin.opaque() {
            return true;
        }
        let host = url.host();
        if !self.last_checked_host.borrow().is_empty()
            && host == self.last_checked_host.borrow().as_slice()
        {
            return self.last_checked_host_was_third_party.get();
        }
        self.last_checked_host.replace(host.to_vec());
        let third_party = is_third_party_impl(deps, graph, url, &self.document_origin);
        self.last_checked_host_was_third_party.set(third_party);
        third_party
    }

    /// `IsThirdParty(url, first_party_origin)`: whether `url` is third-party in
    /// relation to `first_party_origin`. An opaque origin has every URL as a
    /// third party.
    pub fn is_third_party_for<D: UrlFunctions>(
        deps: &D,
        graph: &dyn SuffixSet,
        url: &GURL,
        first_party_origin: &Origin,
    ) -> bool {
        first_party_origin.opaque() || is_third_party_impl(deps, graph, url, first_party_origin)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s1::registry_controlled_domain::RuleList;
    use url_parse_s1::{gurl, Url};

    fn graph() -> RuleList {
        RuleList::new(&["com", "uk", "co.uk", "test"], &[])
    }

    fn origin_of(deps: &Url<'_>, spec: &str) -> Origin {
        Origin::create(deps, &gurl(spec))
    }

    #[test]
    fn all_same_domain() {
        let deps = Url::default();
        let graph = graph();
        let domain = "sub.example.co.uk";
        let first_party = FirstPartyOrigin::new(origin_of(&deps, &format!("https://{domain}")));
        for index in 0..5 {
            let url = gurl(&format!("https://{domain}/path?q={index}"));
            assert!(!FirstPartyOrigin::is_third_party_for(
                &deps,
                &graph,
                &url,
                first_party.origin()
            ));
            assert!(!first_party.is_third_party(&deps, &graph, &url));
        }
    }

    #[test]
    fn all_first_party() {
        let deps = Url::default();
        let graph = graph();
        let domain = "example.co.uk";
        let first_party = FirstPartyOrigin::new(origin_of(&deps, &format!("https://{domain}")));
        for index in 0..5 {
            let url = gurl(&format!("https://sub{index}.{domain}/suf"));
            assert!(!FirstPartyOrigin::is_third_party_for(
                &deps,
                &graph,
                &url,
                first_party.origin()
            ));
            assert!(!first_party.is_third_party(&deps, &graph, &url));
        }
    }

    #[test]
    fn all_third_party() {
        let deps = Url::default();
        let graph = graph();
        let domain = "example.co.uk";
        let first_party = FirstPartyOrigin::new(origin_of(&deps, &format!("https://{domain}")));
        for index in 0..5 {
            let url = gurl(&format!("https://example{index}.co.uk/path?k=v"));
            assert!(FirstPartyOrigin::is_third_party_for(
                &deps,
                &graph,
                &url,
                first_party.origin()
            ));
            assert!(first_party.is_third_party(&deps, &graph, &url));
        }
    }

    #[test]
    fn mixed_first_and_third_parties() {
        let deps = Url::default();
        let graph = graph();
        let cases = [
            ("https://sub.example.com", false),
            ("https://subexample.com", true),
            ("https://sub.subexample.com", true),
            ("https://sub.sub.example.com", false),
            ("https://xample.com", true),
            ("https://sub.xample.com", true),
            ("data:text/plain,example.com", true),
        ];
        let first_party = FirstPartyOrigin::new(origin_of(&deps, "https://example.com"));
        for (url_text, is_third_party) in cases {
            let url = gurl(url_text);
            assert_eq!(
                is_third_party,
                FirstPartyOrigin::is_third_party_for(&deps, &graph, &url, first_party.origin())
            );
            assert_eq!(
                is_third_party,
                first_party.is_third_party(&deps, &graph, &url)
            );
        }
    }

    #[test]
    fn empty_host_urls() {
        let deps = Url::default();
        let graph = graph();
        let urls = [
            "data:text/plain,example.com",
            "data:text/plain,another.example.com",
            "data:text/plain;base64,ABACABA",
        ];
        let first_party = FirstPartyOrigin::new(origin_of(&deps, "https://example.com"));
        for url_text in urls {
            let url = gurl(url_text);
            assert!(FirstPartyOrigin::is_third_party_for(
                &deps,
                &graph,
                &url,
                first_party.origin()
            ));
            assert!(first_party.is_third_party(&deps, &graph, &url));
        }
    }
}
