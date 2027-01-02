// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/storage_access_api/site_pair_cache.h` and `.cc`.
//!
//! The C++ `base::flat_set` of pairs becomes a `BTreeSet`. Set membership is
//! the same, and the iteration order is never observed.
//!
//! `SchemefulSite(origin)` in C++ uses the built-in public suffix list. Here
//! the caller passes the URL functions and the suffix set, as for every other
//! `SchemefulSite::from_origin` in this workspace.

use std::collections::BTreeSet;

use net_base_s1::registry_controlled_domain::SuffixSet;
use net_base_s1::schemeful_site::SchemefulSite;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

/// `SitePairCache`: a two-layer cache of `<first, second>` pairs of origins.
///
/// The first layer is by origin. It lets a lookup skip the conversion to
/// `SchemefulSite` for a pair that is already present. The second layer, by
/// site, is the source of truth.
#[derive(Debug, Default)]
pub struct SitePairCache {
    origins: BTreeSet<(Origin, Origin)>,
    sites: BTreeSet<(SchemefulSite, SchemefulSite)>,
}

impl SitePairCache {
    /// `SitePairCache::SitePairCache()`: an empty cache.
    pub fn new() -> Self {
        Self::default()
    }

    /// `SitePairCache::Insert`. Inserts into the cache if necessary. Returns
    /// true if a new `<site, site>` pair was inserted, and false if the
    /// `<site, site>` pair was already present.
    ///
    /// As in C++, the site layer is only touched when the origin layer
    /// accepted the pair.
    pub fn insert<D: UrlFunctions>(
        &mut self,
        deps: &D,
        graph: &dyn SuffixSet,
        first: &Origin,
        second: &Origin,
    ) -> bool {
        self.origins.insert((first.clone(), second.clone()))
            && self.sites.insert((
                SchemefulSite::from_origin(deps, graph, first),
                SchemefulSite::from_origin(deps, graph, second),
            ))
    }

    /// `SitePairCache::Clear`.
    pub fn clear(&mut self) {
        self.origins.clear();
        self.sites.clear();
    }
}

#[cfg(test)]
#[path = "site_pair_cache_tests.rs"]
mod tests;
