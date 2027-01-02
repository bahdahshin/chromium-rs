// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/browsing_data_filter_builder.h`.

#![allow(clippy::mutable_key_type)]
// An `Origin` has a lazily set nonce in a cell, but its order does not change
// with it, so the sets keep working as the C++ `std::set` does.
//!
//! The builder is an interface: its implementation is in `content/browser`,
//! which is in no slice. The mode enums keep the C++ names and values. Sets of
//! origins and domains are `BTreeSet`s, as the filter only reads them.

use std::collections::BTreeSet;

use chromium_mojom::third_party::blink::public::mojom::storage_key::storage_key::StorageKey;
use content_public_s3::storage_partition_config::StoragePartitionConfig;
use net_disk_cache_s2::cookie_partition_key_collection::CookiePartitionKeyCollection;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `content::BrowsingDataFilterBuilder::Mode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Only the origins given will be deleted.
    Delete,
    /// All origins except the origins given will be deleted.
    Preserve,
}

/// `content::BrowsingDataFilterBuilder::OriginMatchingMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OriginMatchingMode {
    /// Storage keys match on the origin in a first-party context, and on the
    /// top-level site in a third-party context.
    ThirdPartiesIncluded,
    /// Storage keys match on the origin only, in every context.
    OriginInAllContexts,
    /// Storage keys match on both the origin and the top-level site.
    OriginAndThirdParty,
}

/// `content::BrowsingDataFilterBuilder`.
///
/// `Filter` is the type of the predicates that the filters are built from:
/// `base::RepeatingCallback<bool(const GURL&)>` and the other predicates. The
/// network service filter and the cookie deletion filter are the associated
/// types `NetworkServiceFilter` and `CookieDeletionFilter` of the mojom types.
pub trait BrowsingDataFilterBuilder {
    /// `network::mojom::ClearDataFilterPtr`.
    type NetworkServiceFilter;
    /// `network::mojom::CookieDeletionFilterPtr`.
    type CookieDeletionFilter;
    /// `content::StoragePartition::StorageKeyMatcherFunction`.
    type StorageKeyMatcher;
    /// `base::RepeatingCallback<bool(const GURL&)>`.
    type UrlFilter;
    /// `base::RepeatingCallback<bool(const std::string& site)>`.
    type PluginFilter;

    /// Adds an origin to the filter. An origin makes cookie, channel ID and
    /// plugin filters impossible, as those data types are scoped more widely.
    fn add_origin(&mut self, origin: Origin);

    /// Adds a registrable domain, an internal hostname or an IP address.
    fn add_registerable_domain(&mut self, registrable_domain: String);

    /// Sets the collection of partition keys for the cookie filter. Without
    /// it, every partitioned cookie that matches the other criteria is cleared.
    fn set_cookie_partition_key_collection(
        &mut self,
        cookie_partition_key_collection: CookiePartitionKeyCollection,
    );

    /// Sets the storage key. Without it, all storage that matches is deleted.
    fn set_storage_key(&mut self, storage_key: Option<StorageKey>);

    fn has_storage_key(&self) -> bool;

    fn get_storage_key(&self) -> Option<&StorageKey>;

    /// True when the filter is an empty preserve list, which deletes everything.
    fn matches_all_origins_and_domains(&self) -> bool;

    /// True when the filter deletes everything or nearly everything: the mode
    /// is preserve, the filter is not restricted to partitioned cookies, and no
    /// storage key is set.
    fn matches_most_origins_and_domains(&self) -> bool;

    /// True when the filter is an empty delete list, which deletes nothing.
    fn matches_nothing(&self) -> bool;

    /// When true, unpartitioned cookies do not match. The default is false.
    fn set_partitioned_cookies_only(&mut self, value: bool);

    fn partitioned_cookies_only(&self) -> bool;

    /// When set, only data of this storage partition is removed.
    fn set_storage_partition_config(&mut self, storage_partition_config: StoragePartitionConfig);

    fn get_storage_partition_config(&self) -> Option<StoragePartitionConfig>;

    /// Deprecated: prefer `build_storage_key_filter`.
    fn build_url_filter(&self) -> Self::UrlFilter;

    fn build_storage_key_filter(&self) -> Self::StorageKeyMatcher;

    /// Returns `None` when `is_empty_preserve_list` is true, as the C++ returns
    /// `nullptr`.
    fn build_network_service_filter(&self) -> Option<Self::NetworkServiceFilter>;

    fn build_cookie_deletion_filter(&self) -> Self::CookieDeletionFilter;

    fn build_plugin_filter(&self) -> Self::PluginFilter;

    fn get_mode(&self) -> Mode;

    fn get_origins(&self) -> &BTreeSet<Origin>;

    fn get_registerable_domains(&self) -> &BTreeSet<String>;

    /// A new builder with the same origins, domains and mode.
    fn copy(&self) -> Box<Self>
    where
        Self: Sized;

    /// `operator==`: the C++ compares through `IsEqual`.
    fn is_equal(&self, other: &Self) -> bool;
}

/// `content::BrowsingDataFilterBuilder::BuildNoopFilter`: a filter that
/// matches every URL.
pub fn build_noop_filter() -> impl Fn(&GURL) -> bool {
    |_url: &GURL| true
}
