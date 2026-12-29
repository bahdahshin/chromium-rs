// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Interfaces to code outside this crate, which the service needs.
//!
//! The C++ `ReportingContext`, `ReportingDeliveryAgent` and
//! `ReportingBrowsingDataRemover` are not in this slice. The service in
//! `reporting_service.rs` calls them through these traits, and the caller
//! supplies the implementations.

use std::rc::Rc;

use chromium_base::time::TimeTicks;
use chromium_base::token::UnguessableToken;
use url_s3::origin::Origin;

use crate::reporting_cache::{PersistentReportingStore, ReportingCache};
use crate::reporting_cache_observer::ReportingCacheObserver;

/// Sends the queued reports of a reporting source (`ReportingDeliveryAgent`).
pub trait ReportingDeliveryAgent {
    /// Attempts to send the queued reports for `reporting_source`.
    fn send_reports_for_source(&mut self, reporting_source: &UnguessableToken);
}

/// Removes browsing data from the reporting cache
/// (`ReportingBrowsingDataRemover`).
pub trait ReportingBrowsingDataRemover {
    /// Removes the data of the types in `data_type_mask` for the origins that
    /// `origin_filter` accepts.
    fn remove_browsing_data(
        cache: &mut dyn ReportingCache,
        data_type_mask: u64,
        origin_filter: &dyn Fn(&Origin) -> bool,
    );

    /// Removes the data of the types in `data_type_mask` for all origins.
    fn remove_all_browsing_data(cache: &mut dyn ReportingCache, data_type_mask: u64);
}

/// The state that the reporting service works on (`ReportingContext`).
///
/// The C++ `delegate()` and `tick_clock()` are folded into
/// [`Self::can_queue_report`] and [`Self::now_ticks`].
pub trait ReportingContext {
    /// The policy type, `ReportingPolicy` in C++.
    type Policy;

    /// The reporting policy.
    fn policy(&self) -> &Self::Policy;

    /// The cache.
    fn cache(&self) -> &dyn ReportingCache;

    /// The cache, for changes.
    fn cache_mut(&mut self) -> &mut dyn ReportingCache;

    /// The delivery agent, which sends the reports.
    fn delivery_agent(&mut self) -> &mut dyn ReportingDeliveryAgent;

    /// The delegate's answer on whether a report for `origin` may be queued.
    fn can_queue_report(&self, origin: &Origin) -> bool;

    /// The current monotonic time.
    fn now_ticks(&self) -> TimeTicks;

    /// Whether client data is kept across restarts (with a store).
    fn is_client_data_persisted(&self) -> bool;

    /// The persistent store, or `None` if there is none.
    fn store(&mut self) -> Option<&mut dyn PersistentReportingStore>;

    /// Called when the reporting service shuts down.
    fn on_shutdown(&mut self);

    /// Registers an observer of the cache.
    fn add_cache_observer(&mut self, observer: Rc<dyn ReportingCacheObserver>);

    /// Removes an observer of the cache, if it was registered.
    fn remove_cache_observer(&mut self, observer: &Rc<dyn ReportingCacheObserver>);
}
