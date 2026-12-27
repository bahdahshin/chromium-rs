// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/affiliations/core/browser/affiliation_source.h`.
//!
//! The header has no `.cc` file and no crate of its own in the slice index. The
//! class is used here by the affiliation service's `RegisterSource`, so it is
//! ported as the interface only.

use std::rc::Weak;

use components_regional_capabilities_s1::affiliation_utils::FacetUri;

/// `AffiliationSource::ResultCallback`.
pub type SourceResultCallback = Box<dyn FnOnce(Vec<FacetUri>)>;

/// `AffiliationSource::Observer`: told when facets are added or removed.
///
/// The C++ methods are virtual with no shared state, and the observer is held
/// by the prefetcher, so they take `&self` here; an implementation keeps its
/// state in cells.
pub trait AffiliationSourceObserver {
    /// `Observer::OnFacetsAdded`.
    fn on_facets_added(&self, facets: Vec<FacetUri>);
    /// `Observer::OnFacetsRemoved`.
    fn on_facets_removed(&self, facets: Vec<FacetUri>);
}

/// `affiliations::AffiliationSource`: a source of facets whose affiliation data
/// is prefetched.
pub trait AffiliationSource {
    /// `AffiliationSource::GetFacets`: requests all facets of the source.
    fn get_facets(&mut self, callback: SourceResultCallback);

    /// `AffiliationSource::StartObserving`. The C++ observer is a raw pointer
    /// that the prefetcher owns, so it is held as a `Weak` here: a dropped
    /// observer is not notified.
    fn start_observing(&mut self, observer: Weak<dyn AffiliationSourceObserver>);
}
