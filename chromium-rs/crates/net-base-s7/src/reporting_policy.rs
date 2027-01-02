// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/reporting/reporting_policy.{h,cc}`: the policy knobs of the
//! Reporting system.
//!
//! The C++ keeps the policy for tests in a process-wide pointer. Here it is
//! kept per thread, as the rules for tests require: a policy set with
//! [`ReportingPolicy::use_policy_for_testing`] is seen by
//! [`ReportingPolicy::create`] on the same thread only.

use std::cell::RefCell;

use chromium_base::time::TimeDelta;
use net_base_s3::backoff_entry::Policy as BackoffEntryPolicy;

thread_local! {
    /// `policy_for_testing`: the policy that `create` returns, if one is set.
    static POLICY_FOR_TESTING: RefCell<Option<ReportingPolicy>> = const { RefCell::new(None) };
}

/// `net::ReportingPolicy`: various policy knobs for the Reporting system.
#[derive(Clone, Debug, PartialEq)]
pub struct ReportingPolicy {
    /// Maximum number of reports to queue before evicting the oldest.
    pub max_report_count: usize,
    /// Maximum number of endpoints to remember before evicting.
    pub max_endpoint_count: usize,
    /// Maximum number of endpoints for a given origin before evicting. This is
    /// actually a limit on the endpoints for a given client (for a NAK, origin
    /// pair).
    pub max_endpoints_per_origin: usize,
    /// Minimum interval at which to attempt delivery of queued reports.
    pub delivery_interval: TimeDelta,
    /// Backoff policy for failing endpoints.
    pub endpoint_backoff_policy: BackoffEntryPolicy,
    /// Minimum interval at which Reporting will persist state to (relatively)
    /// stable storage to be restored if the embedder restarts.
    pub persistence_interval: TimeDelta,
    /// Whether to persist undelivered reports across embedder restarts.
    pub persist_reports_across_restarts: bool,
    /// Whether to persist clients (per-origin endpoint configurations) across
    /// embedder restarts.
    pub persist_clients_across_restarts: bool,
    /// Minimum interval at which to garbage-collect the cache.
    pub garbage_collection_interval: TimeDelta,
    /// Maximum age a report can be queued for before being discarded as
    /// expired.
    pub max_report_age: TimeDelta,
    /// Maximum time an endpoint group can go unused before being deleted.
    pub max_group_staleness: TimeDelta,
    /// Maximum number of delivery attempts a report can have before being
    /// discarded as failed.
    pub max_report_attempts: i32,
    /// Whether to persist (versus clear) reports when the network changes to
    /// avoid leaking browsing data between networks.
    pub persist_reports_across_network_changes: bool,
    /// Whether to persist (versus clear) clients when the network changes to
    /// avoid leaking browsing data between networks.
    pub persist_clients_across_network_changes: bool,
}

impl ReportingPolicy {
    /// `ReportingPolicy::Create()`: a reasonable default for use in a browser
    /// embedder, or the policy set with
    /// [`Self::use_policy_for_testing`] on this thread.
    pub fn create() -> Box<ReportingPolicy> {
        let policy = POLICY_FOR_TESTING.with(|slot| slot.borrow().clone());
        Box::new(policy.unwrap_or_default())
    }

    /// `ReportingPolicy::UsePolicyForTesting(policy)`: `create` returns a copy
    /// of `policy` from now on, on this thread.
    pub fn use_policy_for_testing(policy: &ReportingPolicy) {
        POLICY_FOR_TESTING.with(|slot| *slot.borrow_mut() = Some(policy.clone()));
    }
}

impl Default for ReportingPolicy {
    /// `ReportingPolicy::ReportingPolicy()`: the default values of the C++
    /// class.
    fn default() -> Self {
        Self {
            max_report_count: 100,
            max_endpoint_count: 1000,
            max_endpoints_per_origin: 40,
            delivery_interval: TimeDelta::from_minutes(1),
            endpoint_backoff_policy: BackoffEntryPolicy {
                num_errors_to_ignore: 0,
                initial_delay_ms: 60 * 1000,
                multiply_factor: 2.0,
                jitter_factor: 0.1,
                // -1 means no maximum.
                maximum_backoff_ms: -1,
                // -1 means never discard.
                entry_lifetime_ms: -1,
                always_use_initial_delay: false,
            },
            persistence_interval: TimeDelta::from_minutes(1),
            persist_reports_across_restarts: false,
            persist_clients_across_restarts: true,
            garbage_collection_interval: TimeDelta::from_minutes(5),
            max_report_age: TimeDelta::from_minutes(15),
            max_group_staleness: TimeDelta::from_days(7),
            max_report_attempts: 5,
            persist_reports_across_network_changes: false,
            persist_clients_across_network_changes: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_cpp_constructor() {
        let policy = ReportingPolicy::default();
        assert_eq!(policy.max_report_count, 100);
        assert_eq!(policy.max_endpoint_count, 1000);
        assert_eq!(policy.max_endpoints_per_origin, 40);
        assert_eq!(policy.delivery_interval, TimeDelta::from_minutes(1));
        assert_eq!(
            policy.garbage_collection_interval,
            TimeDelta::from_minutes(5)
        );
        assert_eq!(policy.max_group_staleness, TimeDelta::from_days(7));
        assert_eq!(policy.max_report_attempts, 5);
        assert!(!policy.persist_reports_across_restarts);
        assert!(policy.persist_clients_across_restarts);
        assert_eq!(policy.endpoint_backoff_policy.initial_delay_ms, 60_000);
        assert_eq!(policy.endpoint_backoff_policy.maximum_backoff_ms, -1);
        assert_eq!(policy.endpoint_backoff_policy.entry_lifetime_ms, -1);
        assert!(!policy.endpoint_backoff_policy.always_use_initial_delay);
    }

    #[test]
    fn create_without_a_test_policy_gives_the_default() {
        let fresh = std::thread::spawn(ReportingPolicy::create)
            .join()
            .expect("thread does not panic");
        assert_eq!(*fresh, ReportingPolicy::default());
    }

    #[test]
    fn use_policy_for_testing_is_seen_by_create_on_this_thread() {
        let policy = ReportingPolicy {
            max_report_count: 7,
            ..ReportingPolicy::default()
        };
        ReportingPolicy::use_policy_for_testing(&policy);
        assert_eq!(ReportingPolicy::create().max_report_count, 7);
        // Reset for the rest of this thread.
        ReportingPolicy::use_policy_for_testing(&ReportingPolicy::default());
        assert_eq!(ReportingPolicy::create().max_report_count, 100);
    }
}
