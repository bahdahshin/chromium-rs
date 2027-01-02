// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `OriginGatingCache`, from `components/origin_gating/core/origin_gating_cache.h`
//! and `.cc`.
//!
//! The C++ `net::SchemefulSite` is built from the global suffix list. Here the
//! suffix list is a parameter: every method that compares or stores sites
//! takes `deps`, the URL functions, and `graph`, the suffix set.

use net_base_s1::registry_controlled_domain::SuffixSet;
use net_base_s1::schemeful_site::SchemefulSite;
use std::collections::BTreeSet;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

/// The level of granularity at which to cache gating decisions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CacheScope {
    Origin,
    Site,
}

/// `OriginGatingCache::SizeMetrics`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SizeMetrics {
    pub allow_list_size: usize,
    pub confirmed_list_size: usize,
}

/// The origins, or the sites, to which navigation is allowed. The scope is
/// fixed when the cache is made.
#[derive(Debug)]
enum OriginOrSiteSet {
    Origins(BTreeSet<Origin>),
    Sites(BTreeSet<SchemefulSite>),
}

/// A cache for origin- or site-keyed decisions. Permission to navigate to an
/// origin or site can be recorded, and user confirmation can be recorded too.
/// User confirmations are always cached by site.
#[derive(Debug)]
pub struct OriginGatingCache {
    /// The set of origins or sites that the browser may navigate to under
    /// actor control. Presence in this set does not mean that the actor may
    /// navigate without confirming with the user first.
    allowed_navigation_origins: OriginOrSiteSet,
    /// The set of sites for which user confirmation has been obtained.
    confirmed_navigation_sites: BTreeSet<SchemefulSite>,
}

impl OriginGatingCache {
    /// `OriginGatingCache(CacheScope)`.
    pub fn new(scope: CacheScope) -> Self {
        let allowed_navigation_origins = match scope {
            CacheScope::Origin => OriginOrSiteSet::Origins(BTreeSet::new()),
            CacheScope::Site => OriginOrSiteSet::Sites(BTreeSet::new()),
        };
        Self {
            allowed_navigation_origins,
            confirmed_navigation_sites: BTreeSet::new(),
        }
    }

    /// `IsNavigationAllowed`: true iff navigation to `destination_origin` is
    /// allowed, either because the source and destination are the "same", or
    /// by a previous call to `allow_navigation_to`.
    pub fn is_navigation_allowed<D: UrlFunctions>(
        &self,
        deps: &D,
        graph: &dyn SuffixSet,
        source_origin: &Origin,
        destination_origin: &Origin,
    ) -> bool {
        match &self.allowed_navigation_origins {
            OriginOrSiteSet::Origins(origins) => {
                source_origin == destination_origin || origins.contains(destination_origin)
            }
            OriginOrSiteSet::Sites(sites) => {
                SchemefulSite::is_same_site_origins(deps, graph, source_origin, destination_origin)
                    || sites.contains(&SchemefulSite::from_origin(deps, graph, destination_origin))
            }
        }
    }

    /// `IsNavigationConfirmedByUser`: true iff the site of `origin` has been
    /// allowed with `is_user_confirmed` set to true.
    pub fn is_navigation_confirmed_by_user<D: UrlFunctions>(
        &self,
        deps: &D,
        graph: &dyn SuffixSet,
        origin: &Origin,
    ) -> bool {
        self.confirmed_navigation_sites
            .contains(&SchemefulSite::from_origin(deps, graph, origin))
    }

    /// `AllowNavigationTo(url::Origin, bool)`. If `is_user_confirmed` is true,
    /// the site of `origin` is marked as confirmed by the user.
    pub fn allow_navigation_to<D: UrlFunctions>(
        &mut self,
        deps: &D,
        graph: &dyn SuffixSet,
        origin: Origin,
        is_user_confirmed: bool,
    ) {
        if is_user_confirmed {
            self.confirmed_navigation_sites
                .insert(SchemefulSite::from_origin(deps, graph, &origin));
        }
        match &mut self.allowed_navigation_origins {
            OriginOrSiteSet::Origins(origins) => {
                origins.insert(origin);
            }
            OriginOrSiteSet::Sites(sites) => {
                sites.insert(SchemefulSite::from_origin(deps, graph, &origin));
            }
        }
    }

    /// `AllowNavigationTo(const absl::flat_hash_set<url::Origin>&)`. The
    /// origins are not user-confirmed.
    pub fn allow_navigation_to_origins<D: UrlFunctions>(
        &mut self,
        deps: &D,
        graph: &dyn SuffixSet,
        origins: impl IntoIterator<Item = Origin>,
    ) {
        match &mut self.allowed_navigation_origins {
            OriginOrSiteSet::Origins(origin_set) => {
                origin_set.extend(origins);
            }
            OriginOrSiteSet::Sites(site_set) => {
                for origin in origins {
                    site_set.insert(SchemefulSite::from_origin(deps, graph, &origin));
                }
            }
        }
    }

    /// `GetSizeMetrics`.
    pub fn get_size_metrics(&self) -> SizeMetrics {
        let allow_list_size = match &self.allowed_navigation_origins {
            OriginOrSiteSet::Origins(origins) => origins.len(),
            OriginOrSiteSet::Sites(sites) => sites.len(),
        };
        SizeMetrics {
            allow_list_size,
            confirmed_list_size: self.confirmed_navigation_sites.len(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s1::registry_controlled_domain::RuleList;
    use url_parse_s1::{gurl, Url};

    /// The suffix list of the tests. It has `com` as a public suffix, so that
    /// `sub.example.com` and `example.com` share a site.
    fn graph() -> RuleList {
        RuleList::new(&["com"], &[])
    }

    fn origin(spec: &str) -> Origin {
        Origin::create(&Url::default(), &gurl(spec))
    }

    const EXAMPLE: &str = "https://example.com";
    const EXAMPLE_SUB: &str = "https://sub.example.com";
    const ANOTHER: &str = "https://another.com";

    fn for_each_scope(test: impl Fn(CacheScope)) {
        test(CacheScope::Origin);
        test(CacheScope::Site);
    }

    #[test]
    fn initial_state() {
        for_each_scope(|scope| {
            let deps = Url::default();
            let graph = graph();
            let example = origin(EXAMPLE);
            let cache = OriginGatingCache::new(scope);
            assert!(!cache.is_navigation_allowed(&deps, &graph, &example, &origin(ANOTHER)));
            assert!(!cache.is_navigation_confirmed_by_user(&deps, &graph, &example));
        });
    }

    #[test]
    fn allow_navigation_to_single_origin() {
        for_each_scope(|scope| {
            let deps = Url::default();
            let graph = graph();
            let example = origin(EXAMPLE);
            let mut cache = OriginGatingCache::new(scope);
            cache.allow_navigation_to(&deps, &graph, example.clone(), false);

            let another_origin = origin(ANOTHER);
            assert!(cache.is_navigation_allowed(&deps, &graph, &another_origin, &example));
            assert_eq!(
                cache.is_navigation_allowed(&deps, &graph, &another_origin, &origin(EXAMPLE_SUB)),
                scope == CacheScope::Site
            );
            assert!(!cache.is_navigation_allowed(
                &deps,
                &graph,
                &another_origin,
                &origin("http://example.com")
            ));
            assert!(!cache.is_navigation_allowed(
                &deps,
                &graph,
                &another_origin,
                &origin("https://other.com")
            ));
        });
    }

    #[test]
    fn allow_navigation_to_opaque() {
        for_each_scope(|scope| {
            let deps = Url::default();
            let graph = graph();
            let example = origin(EXAMPLE);
            let opaque = Origin::new();
            let mut cache = OriginGatingCache::new(scope);
            cache.allow_navigation_to(&deps, &graph, opaque.clone(), false);

            assert!(cache.is_navigation_allowed(&deps, &graph, &example, &opaque));
            assert!(!cache.is_navigation_allowed(&deps, &graph, &example, &Origin::new()));
            assert!(!cache.is_navigation_allowed(&deps, &graph, &opaque, &example));
        });
    }

    #[test]
    fn allow_navigation_to_multiple_origins() {
        for_each_scope(|scope| {
            let deps = Url::default();
            let graph = graph();
            let example = origin(EXAMPLE);
            let foo = origin("https://foo.com");
            let another_origin = origin(ANOTHER);
            let mut cache = OriginGatingCache::new(scope);
            cache.allow_navigation_to_origins(&deps, &graph, [example.clone(), foo.clone()]);

            assert!(cache.is_navigation_allowed(&deps, &graph, &another_origin, &example));
            assert_eq!(
                cache.is_navigation_allowed(&deps, &graph, &another_origin, &origin(EXAMPLE_SUB)),
                scope == CacheScope::Site
            );
            assert!(cache.is_navigation_allowed(&deps, &graph, &another_origin, &foo));
            assert!(!cache.is_navigation_allowed(
                &deps,
                &graph,
                &another_origin,
                &origin("https://other.com")
            ));
        });
    }

    #[test]
    fn is_navigation_allowed_same_origin() {
        for_each_scope(|scope| {
            let deps = Url::default();
            let graph = graph();
            let example = origin(EXAMPLE);
            let cache = OriginGatingCache::new(scope);
            assert!(cache.is_navigation_allowed(&deps, &graph, &example, &example));
        });
    }

    #[test]
    fn is_navigation_allowed_same_site() {
        for_each_scope(|scope| {
            let deps = Url::default();
            let graph = graph();
            let mut cache = OriginGatingCache::new(scope);
            cache.allow_navigation_to(&deps, &graph, origin(EXAMPLE_SUB), false);

            assert_eq!(
                cache.is_navigation_allowed(&deps, &graph, &origin(ANOTHER), &origin(EXAMPLE)),
                scope == CacheScope::Site
            );
        });
    }

    #[test]
    fn is_navigation_allowed_opaque_initiator() {
        for_each_scope(|scope| {
            let deps = Url::default();
            let graph = graph();
            let example = origin(EXAMPLE);
            let example_sub = origin(EXAMPLE_SUB);
            let mut cache = OriginGatingCache::new(scope);
            cache.allow_navigation_to(&deps, &graph, example.clone(), false);

            let opaque = Origin::new();
            assert!(cache.is_navigation_allowed(&deps, &graph, &opaque, &example));
            assert_eq!(
                cache.is_navigation_allowed(&deps, &graph, &opaque, &example_sub),
                scope == CacheScope::Site
            );
            assert!(!cache.is_navigation_allowed(&deps, &graph, &opaque, &origin(ANOTHER)));
        });
    }

    #[test]
    fn confirm_origin_query() {
        for_each_scope(|scope| {
            let deps = Url::default();
            let graph = graph();
            let example = origin(EXAMPLE);
            let example_sub = origin(EXAMPLE_SUB);

            let mut cache = OriginGatingCache::new(scope);
            cache.allow_navigation_to(&deps, &graph, example.clone(), true);

            assert!(cache.is_navigation_confirmed_by_user(&deps, &graph, &example));
            assert!(cache.is_navigation_confirmed_by_user(&deps, &graph, &example_sub));
            assert!(!cache.is_navigation_confirmed_by_user(&deps, &graph, &origin(ANOTHER)));
        });
    }

    #[test]
    fn confirm_origin_allows_navigation() {
        for_each_scope(|scope| {
            let deps = Url::default();
            let graph = graph();
            let example = origin(EXAMPLE);
            let example_sub = origin(EXAMPLE_SUB);
            let another_origin = origin(ANOTHER);

            let mut cache = OriginGatingCache::new(scope);
            cache.allow_navigation_to(&deps, &graph, example.clone(), true);

            assert!(cache.is_navigation_allowed(&deps, &graph, &another_origin, &example));
            assert_eq!(
                cache.is_navigation_allowed(&deps, &graph, &another_origin, &example_sub),
                scope == CacheScope::Site
            );
            assert!(!cache.is_navigation_allowed(
                &deps,
                &graph,
                &another_origin,
                &origin("http://other.com")
            ));
        });
    }

    #[test]
    fn confirm_origin_opaque() {
        for_each_scope(|scope| {
            let deps = Url::default();
            let graph = graph();
            let opaque = Origin::new();

            let mut cache = OriginGatingCache::new(scope);
            cache.allow_navigation_to(&deps, &graph, opaque.clone(), true);

            assert!(cache.is_navigation_confirmed_by_user(&deps, &graph, &opaque));
            assert!(!cache.is_navigation_confirmed_by_user(&deps, &graph, &Origin::new()));
        });
    }

    #[test]
    fn confirm_origin_allows_navigation_remembers_confirmation() {
        for_each_scope(|scope| {
            let deps = Url::default();
            let graph = graph();
            let example = origin(EXAMPLE);
            let example_sub = origin(EXAMPLE_SUB);

            let mut cache = OriginGatingCache::new(scope);
            cache.allow_navigation_to(&deps, &graph, example.clone(), false);
            cache.allow_navigation_to(&deps, &graph, example.clone(), true);
            cache.allow_navigation_to(&deps, &graph, example.clone(), false);

            assert!(cache.is_navigation_confirmed_by_user(&deps, &graph, &example));
            assert!(cache.is_navigation_confirmed_by_user(&deps, &graph, &example_sub));
        });
    }

    #[test]
    fn get_size_metrics() {
        for_each_scope(|scope| {
            let deps = Url::default();
            let graph = graph();
            let mut cache = OriginGatingCache::new(scope);
            cache.allow_navigation_to(&deps, &graph, origin(EXAMPLE), true);
            cache.allow_navigation_to(&deps, &graph, origin(EXAMPLE_SUB), true);
            cache.allow_navigation_to(&deps, &graph, origin(ANOTHER), false);

            let metrics = cache.get_size_metrics();
            assert_eq!(metrics.confirmed_list_size, 1);
            match scope {
                CacheScope::Origin => assert_eq!(metrics.allow_list_size, 3),
                CacheScope::Site => assert_eq!(metrics.allow_list_size, 2),
            }
        });
    }
}
