// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/reporting/reporting_cache.h` and `.cc`.
//!
//! `ReportingCache` is a trait: the implementation (`ReportingCacheImpl`) is
//! not in this crate. The C++ `ReportingCache::Create` is therefore not ported.
//!
//! Where C++ passes `const ReportingReport*` lists, this trait passes the
//! reports' `id` tokens. A Rust reference cannot be kept across the `&mut self`
//! calls that change the cache, and the id names each report uniquely.

use std::collections::{BTreeMap, BTreeSet};

use chromium_base::time::{Time, TimeTicks};
use chromium_base::token::UnguessableToken;
use chromium_base::value::{Dict, Value};
use net_base_s4::isolation_info::IsolationInfo;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use crate::reporting_endpoint::{
    CachedReportingEndpointGroup, OriginSubdomains, ReportingEndpoint, ReportingEndpointGroup,
    ReportingEndpointGroupKey,
};
use crate::reporting_report::{ReportingReport, ReportingReportStatus};
use crate::reporting_target_type::ReportingTargetType;

/// The cache holds undelivered reports and clients (per-origin endpoint
/// configurations) in memory. It is not responsible for persisting them.
///
/// A "client" is the endpoint configuration that an origin sets with a
/// Report-To header. It has endpoint groups, and each group has endpoints.
/// Endpoints are tracked in the cache; endpoint failures are tracked elsewhere.
///
/// A report that is part of a delivery attempt is "pending". Removing a pending
/// report marks it "doomed", and it is deallocated once it is no longer pending.
pub trait ReportingCache {
    /// Adds a report to the cache. `reporting_source` and
    /// `network_anonymization_key` are used when the report is delivered, to
    /// decide which endpoints may receive it and which reports it can be
    /// batched with.
    #[allow(clippy::too_many_arguments)]
    fn add_report(
        &mut self,
        reporting_source: Option<UnguessableToken>,
        network_anonymization_key: &NetworkAnonymizationKey,
        url: &GURL,
        user_agent: &str,
        group_name: &str,
        report_type: &str,
        body: Dict,
        depth: i32,
        queued: TimeTicks,
        target_type: ReportingTargetType,
    );

    /// Gets all reports in the cache, except doomed ones. (C++ `GetReports`.)
    fn get_reports(&self) -> Vec<&ReportingReport>;

    /// Gets all reports in the cache, including pending and doomed reports, as
    /// a value.
    fn get_reports_as_value(&self) -> Value;

    /// Gets all reports that are eligible for delivery and marks them pending.
    /// Returns their ids.
    fn get_reports_to_deliver(&mut self) -> Vec<UnguessableToken>;

    /// Like `get_reports_to_deliver`, but only for reports queued for one
    /// `reporting_source`.
    fn get_reports_to_deliver_for_source(
        &mut self,
        reporting_source: &UnguessableToken,
    ) -> Vec<UnguessableToken>;

    /// Unmarks a set of reports as pending. They must be pending.
    fn clear_reports_pending(&mut self, reports: &[UnguessableToken]);

    /// Increments the attempts of a set of reports.
    fn increment_reports_attempts(&mut self, reports: &[UnguessableToken]);

    /// Records that we attempted (and possibly succeeded at) delivering
    /// `reports_delivered` reports to the endpoint at `url`.
    fn increment_endpoint_deliveries(
        &mut self,
        group_key: &ReportingEndpointGroupKey,
        url: &GURL,
        reports_delivered: i32,
        successful: bool,
    );

    /// Marks a `reporting_source` as expired, when the document or worker was
    /// destroyed.
    fn set_expired_source(&mut self, reporting_source: &UnguessableToken);

    /// The current set of expired reporting sources.
    fn get_expired_sources(&self) -> &BTreeSet<UnguessableToken>;

    /// Removes a set of reports. Pending reports are doomed instead.
    fn remove_reports(&mut self, reports: &[UnguessableToken]);

    /// Removes a set of reports, with the outcome of their delivery.
    fn remove_reports_with_delivery_success(
        &mut self,
        reports: &[UnguessableToken],
        delivery_success: bool,
    );

    /// Removes all reports. Pending reports are doomed until they are no longer
    /// pending.
    fn remove_all_reports(&mut self);

    /// The number of reports in the cache, including doomed reports.
    fn get_full_report_count_for_testing(&self) -> usize;

    /// The number of reports in the cache with `status`.
    fn get_report_count_with_status_for_testing(&self, status: ReportingReportStatus) -> usize;

    /// Whether the report with this id is pending.
    fn is_report_pending_for_testing(&self, report: &UnguessableToken) -> bool;

    /// Whether the report with this id is doomed.
    fn is_report_doomed_for_testing(&self, report: &UnguessableToken) -> bool;

    /// Adds a new client for `origin`, or updates the existing one to match the
    /// new header. The values have passed through the header parser.
    fn on_parsed_header(
        &mut self,
        network_anonymization_key: &NetworkAnonymizationKey,
        origin: &Origin,
        parsed_header: Vec<ReportingEndpointGroup>,
    );

    /// Adds named endpoints for `reporting_source`, based on a received
    /// Reporting-Endpoints header. `reporting_source` must not be empty.
    fn on_parsed_reporting_endpoints_header(
        &mut self,
        reporting_source: &UnguessableToken,
        isolation_info: &IsolationInfo,
        parsed_header: Vec<ReportingEndpoint>,
    );

    /// Gets all the origins of clients in the cache.
    #[allow(clippy::mutable_key_type)]
    fn get_all_origins(&self) -> BTreeSet<Origin>;

    /// Removes the client for the (NAK, origin) pair, with its groups and
    /// endpoints, if it exists.
    fn remove_client(
        &mut self,
        network_anonymization_key: &NetworkAnonymizationKey,
        origin: &Origin,
    );

    /// Removes all clients for `origin`, with their groups and endpoints.
    fn remove_clients_for_origin(&mut self, origin: &Origin);

    /// Removes all clients, groups, and endpoints.
    fn remove_all_clients(&mut self);

    /// Removes the endpoint group matching `group_key`, with its endpoints. May
    /// remove the client too, if it becomes empty.
    fn remove_endpoint_group(&mut self, group_key: &ReportingEndpointGroupKey);

    /// Removes all endpoints with `url`, whatever the origin or group. Used
    /// when a delivery returns 410 Gone.
    fn remove_endpoints_for_url(&mut self, url: &GURL);

    /// Removes `reporting_source` and its configured endpoints. There must be no
    /// non-doomed reports for it.
    fn remove_source_and_endpoints(&mut self, reporting_source: &UnguessableToken);

    /// Inserts endpoints and endpoint groups that were loaded from the store.
    /// Only call this when the cache was built with a store and client data is
    /// persisted.
    fn add_clients_loaded_from_store(
        &mut self,
        loaded_endpoints: Vec<ReportingEndpoint>,
        loaded_endpoint_groups: Vec<CachedReportingEndpointGroup>,
    );

    /// Gets the endpoints that apply to a delivery for the origin and group of
    /// `group_key`. The group must not be expired.
    ///
    /// First checks the group in a client for the exact origin. Then checks the
    /// clients of superdomains that have include_subdomains enabled, taking only
    /// the most specific applicable parent origin.
    fn get_candidate_endpoints_for_delivery(
        &mut self,
        group_key: &ReportingEndpointGroupKey,
    ) -> Vec<ReportingEndpoint>;

    /// The status of all clients in the cache, including expired ones, as a
    /// value.
    fn get_clients_as_value(&self) -> Value;

    /// The total number of endpoints in the cache across all origins.
    fn get_endpoint_count(&self) -> usize;

    /// Flushes the contents of the cache to disk, if applicable.
    fn flush(&mut self);

    /// All V1 endpoints, keyed by origin.
    #[allow(clippy::mutable_key_type)]
    fn get_v1_reporting_endpoints_by_origin(&self) -> BTreeMap<Origin, Vec<ReportingEndpoint>>;

    /// The endpoint named `endpoint_name` for `reporting_source`, or an invalid
    /// endpoint if there is none.
    fn get_v1_endpoint_for_testing(
        &self,
        reporting_source: &UnguessableToken,
        endpoint_name: &str,
    ) -> ReportingEndpoint;

    /// The endpoint for `group_key` and `url`, or an invalid endpoint.
    fn get_endpoint_for_testing(
        &self,
        group_key: &ReportingEndpointGroupKey,
        url: &GURL,
    ) -> ReportingEndpoint;

    /// Whether an endpoint group with exactly these properties exists. If
    /// `expires` is `Time::default()`, it is not checked.
    fn endpoint_group_exists_for_testing(
        &self,
        group_key: &ReportingEndpointGroupKey,
        include_subdomains: OriginSubdomains,
        expires: Time,
    ) -> bool;

    /// Whether a client for the (NAK, origin) pair exists.
    fn client_exists_for_testing(
        &self,
        network_anonymization_key: &NetworkAnonymizationKey,
        origin: &Origin,
    ) -> bool;

    /// The number of endpoint groups.
    fn get_endpoint_group_count_for_testing(&self) -> usize;

    /// The number of clients.
    fn get_client_count_for_testing(&self) -> usize;

    /// The number of reporting source tokens associated with endpoints.
    fn get_reporting_source_count_for_testing(&self) -> usize;

    /// Sets an endpoint in a group, bypassing header parsing. The endpoint may be
    /// evicted later.
    #[allow(clippy::too_many_arguments)]
    fn set_endpoint_for_testing(
        &mut self,
        group_key: &ReportingEndpointGroupKey,
        url: &GURL,
        include_subdomains: OriginSubdomains,
        expires: Time,
        priority: i32,
        weight: i32,
    );

    /// Sets a V1 named endpoint for `reporting_source`, bypassing header parsing.
    /// If endpoints already exist for the source, `isolation_info` must match.
    fn set_v1_endpoint_for_testing(
        &mut self,
        group_key: &ReportingEndpointGroupKey,
        reporting_source: &UnguessableToken,
        isolation_info: &IsolationInfo,
        url: &GURL,
    );

    /// Sets an enterprise endpoint.
    fn set_enterprise_endpoint_for_testing(
        &mut self,
        group_key: &ReportingEndpointGroupKey,
        url: &GURL,
    );

    /// The isolation info of `endpoint`'s reporting source, used to pick the
    /// credentials for a report. For a V0 endpoint group this is empty.
    fn get_isolation_info_for_endpoint(&self, endpoint: &ReportingEndpoint) -> IsolationInfo;
}

/// Persistent storage for Reporting reports and clients.
///
/// `ReportingCache::PersistentReportingStore` in C++.
pub trait PersistentReportingStore {
    /// Loads the stored endpoints and endpoint groups. Called once at startup.
    /// The callback runs when the load completes.
    fn load_reporting_clients(
        &mut self,
        loaded_callback: Box<dyn FnOnce(Vec<ReportingEndpoint>, Vec<CachedReportingEndpointGroup>)>,
    );

    /// Adds an endpoint to the store.
    fn add_reporting_endpoint(&mut self, endpoint: &ReportingEndpoint);

    /// Adds an endpoint group to the store.
    fn add_reporting_endpoint_group(&mut self, group: &CachedReportingEndpointGroup);

    /// Updates the access time of an endpoint group in the store.
    fn update_reporting_endpoint_group_access_time(&mut self, group: &CachedReportingEndpointGroup);

    /// Updates the details of an endpoint in the store.
    fn update_reporting_endpoint_details(&mut self, endpoint: &ReportingEndpoint);

    /// Updates the details of an endpoint group in the store.
    fn update_reporting_endpoint_group_details(&mut self, group: &CachedReportingEndpointGroup);

    /// Deletes an endpoint from the store.
    fn delete_reporting_endpoint(&mut self, endpoint: &ReportingEndpoint);

    /// Deletes an endpoint group from the store.
    fn delete_reporting_endpoint_group(&mut self, group: &CachedReportingEndpointGroup);

    /// Flushes the store.
    fn flush(&mut self);
}
