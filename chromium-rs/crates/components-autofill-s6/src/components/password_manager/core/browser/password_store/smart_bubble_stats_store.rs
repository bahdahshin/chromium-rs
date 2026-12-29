// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_store/
//! smart_bubble_stats_store.h`.
//!
//! `PasswordStoreConsumer` is not ported in any crate yet, so the store takes it
//! as the type parameter `Consumer`.

use std::rc::Weak;

use chromium_base::time::Time;
use components_password_manager_s1::browser::password_store::interactions_stats::InteractionsStats;
use url_s2::gurl::GURL;

/// `SmartBubbleStatsStore`: the statistics of how often the smart bubble was
/// shown and dismissed, per site.
pub trait SmartBubbleStatsStore<Consumer: ?Sized> {
    /// Adds or replaces the statistics for the domain `stats.origin_domain`.
    fn add_site_stats(&mut self, stats: &InteractionsStats);

    /// Removes the statistics for `origin_domain`.
    fn remove_site_stats(&mut self, origin_domain: &GURL);

    /// Retrieves the statistics for `origin_domain` and notifies `consumer` on
    /// completion. The request is cancelled if the consumer is destroyed.
    fn get_site_stats(&mut self, origin_domain: &GURL, consumer: Weak<Consumer>);

    /// Removes all the stats created in the given date range. If `origin_filter`
    /// is given, only statistics for matching origins are removed. If
    /// `completion` is given, it runs after the deletions have been completed.
    fn remove_statistics_by_origin_and_time(
        &mut self,
        origin_filter: Option<&dyn Fn(&GURL) -> bool>,
        delete_begin: Time,
        delete_end: Time,
        completion: Option<Box<dyn FnOnce()>>,
    );
}
