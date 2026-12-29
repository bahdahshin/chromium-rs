// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/affiliations/core/browser/affiliation_service.{h,cc}`.
//!
//! `AffiliationService` is the interface. Its implementation
//! (`affiliation_service_impl`) is in another slice.

use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use chromium_base::time::Time;
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_regional_capabilities_s1::affiliation_utils::{
    AffiliatedFacets, FacetUri, GroupedFacets,
};
use url_s2::gurl::GURL;

use crate::affiliation_source::AffiliationSource;

/// `AffiliationService::ChangePasswordUrlCallback`: receives `std::nullopt`
/// as `None`.
pub type ChangePasswordUrlCallback = Box<dyn FnOnce(Option<ChangePasswordUrlMatch>)>;

/// `AffiliationService::ResultCallback`: the affiliated facets and whether the
/// lookup succeeded.
pub type ResultCallback = Box<dyn FnOnce(&AffiliatedFacets, bool)>;

/// `AffiliationService::GroupsCallback`.
pub type GroupsCallback = Box<dyn FnOnce(&[GroupedFacets])>;

/// Result of a successful `FetchChangePasswordURL()`: the change password URL
/// for the requested URL, the facets affiliated with its facet, and the ePSL
/// to compute the eTLD+1 of domains synchronously.
///
/// `change_password_url` is empty if no change password URL matched.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChangePasswordUrlMatch {
    /// The change password URL. `has_change_password_url` says whether it is
    /// valid and usable.
    pub change_password_url: GURL,
    /// The affiliated facets.
    pub affiliations: Vec<FacetUri>,
    /// PSL extension list for converting `GURL`s into eTLD+1.
    pub psl_extension_list: BTreeSet<String>,
}

impl ChangePasswordUrlMatch {
    /// `ChangePasswordUrlMatch::ChangePasswordUrlMatch`. The C++ default
    /// arguments are `{}` for both lists: pass `Vec::new()` and
    /// `BTreeSet::new()` for them.
    pub fn new(
        change_password_url: GURL,
        affiliations: Vec<FacetUri>,
        psl_extension_list: BTreeSet<String>,
    ) -> Self {
        Self {
            change_password_url,
            affiliations,
            psl_extension_list,
        }
    }

    /// `has_change_password_url`: true iff `change_password_url` is a valid,
    /// usable URL.
    pub fn has_change_password_url(&self) -> bool {
        self.change_password_url.is_valid()
    }
}

/// `affiliations::AffiliationService`: a service that answers which facets are
/// affiliated with a given facet, i.e. facets that belong to the same logical
/// application. See `affiliation_utils` for what that means.
///
/// The C++ methods are non-const virtual methods; the Rust methods take
/// `&mut self` for the same reason.
pub trait AffiliationService: KeyedService {
    /// `FetchChangePasswordURL`: fetches the change password URL, the affiliated
    /// facets and the ePSL for `url`.
    ///
    /// On a successful fetch, `callback` gets a `ChangePasswordUrlMatch` whose
    /// `change_password_url` may be empty if no change password URL matched. It
    /// gets `None` if `url` does not map to a valid facet, or the fetch fails or
    /// is canceled.
    fn fetch_change_password_url(&mut self, url: &GURL, callback: ChangePasswordUrlCallback);

    /// `GetAffiliationsAndBranding`: looks up the facets affiliated with
    /// `facet_uri` and their branding, from the local cache if it is fresh.
    /// When `success` is true, the results contain one facet whose URI is
    /// `facet_uri`.
    fn get_affiliations_and_branding(
        &mut self,
        facet_uri: &FacetUri,
        result_callback: ResultCallback,
    );

    /// `Prefetch`: prefetches the affiliation information for `facet_uri`, and
    /// keeps it fresh by re-fetching as needed until the clock reaches
    /// `keep_fresh_until` (exclusive), until a matching `cancel_prefetch`, or
    /// until shutdown, whichever is sooner. `Time::MAX` is a supported value of
    /// `keep_fresh_until`.
    fn prefetch(&mut self, facet_uri: &FacetUri, keep_fresh_until: Time);

    /// `CancelPrefetch`: cancels the prefetch with the same `facet_uri` and
    /// `keep_fresh_until`. Data already in the cache is kept until it is stale.
    fn cancel_prefetch(&mut self, facet_uri: &FacetUri, keep_fresh_until: Time);

    /// `KeepPrefetchForFacets`: starts a prefetch for each facet in `facet_uris`
    /// that is not prefetched, cancels the prefetch of each prefetched facet
    /// that is not in `facet_uris`, and deletes the cache that is no longer
    /// needed.
    fn keep_prefetch_for_facets(&mut self, facet_uris: Vec<FacetUri>);

    /// `TrimUnusedCache`: removes the cached results that do not belong to any
    /// facet in `facet_uris`.
    fn trim_unused_cache(&mut self, facet_uris: Vec<FacetUri>);

    /// `GetGroupingInfo`: the stored grouping information for `facet_uris`. A
    /// facet without cached information is in a group of its own.
    fn get_grouping_info(&mut self, facet_uris: Vec<FacetUri>, callback: GroupsCallback);

    /// `GetPSLExtensions`: the list of domains that must not count as a PSL
    /// match.
    fn get_psl_extensions(&mut self, callback: Box<dyn FnOnce(Vec<String>)>);

    /// `UpdateAffiliationsAndBranding`: fetches the latest affiliation and
    /// branding information for `facets`, even if the cache is still fresh.
    /// `callback` runs when that is complete.
    fn update_affiliations_and_branding(
        &mut self,
        facets: &[FacetUri],
        callback: Box<dyn FnOnce()>,
    );

    /// `RegisterSource`: registers an affiliation source. The sources are used
    /// for prefetching soon after start-up, and the service owns them.
    fn register_source(&mut self, source: Box<dyn AffiliationSource>);
}

/// `AffiliationService::AsWeakPtr`: a weak pointer to the service that `service`
/// holds. A service is shared through an `Rc`, so the weak pointer is
/// `Rc::downgrade` of it.
pub fn as_weak_ptr<T: AffiliationService + ?Sized>(service: &Rc<T>) -> Weak<T> {
    Rc::downgrade(service)
}
