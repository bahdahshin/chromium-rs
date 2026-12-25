// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of net/network_error_logging/persistent_reporting_and_nel_store.h.
//!
//! The C++ class has no members. It derives from the two store interfaces,
//! `ReportingCache::PersistentReportingStore` and
//! `NetworkErrorLoggingService::PersistentNelStore`, and so it is a trait with
//! those two as supertraits. Their types, which no crate ports yet, are
//! associated types.

/// `ReportingCache::PersistentReportingStore`: stores Reporting endpoints and
/// endpoint groups. It is not ported here as a separate file, because it is
/// only used through `PersistentReportingAndNelStore`.
pub trait PersistentReportingStore {
    /// `net::ReportingEndpoint`.
    type ReportingEndpoint;
    /// `net::CachedReportingEndpointGroup`.
    type CachedReportingEndpointGroup;

    /// `ReportingClientsLoadedCallback`: receives the endpoints and the
    /// endpoint groups that were loaded.
    type ReportingClientsLoadedCallback: FnOnce(
        Vec<Self::ReportingEndpoint>,
        Vec<Self::CachedReportingEndpointGroup>,
    );

    /// `LoadReportingClients`. It initializes the store and retrieves the
    /// stored endpoints and endpoint groups. Called only once at startup.
    fn load_reporting_clients(&mut self, loaded_callback: Self::ReportingClientsLoadedCallback);

    /// `AddReportingEndpoint`.
    fn add_reporting_endpoint(&mut self, endpoint: &Self::ReportingEndpoint);

    /// `AddReportingEndpointGroup`.
    fn add_reporting_endpoint_group(&mut self, group: &Self::CachedReportingEndpointGroup);

    /// `UpdateReportingEndpointGroupAccessTime`.
    fn update_reporting_endpoint_group_access_time(
        &mut self,
        group: &Self::CachedReportingEndpointGroup,
    );

    /// `UpdateReportingEndpointDetails`.
    fn update_reporting_endpoint_details(&mut self, endpoint: &Self::ReportingEndpoint);

    /// `UpdateReportingEndpointGroupDetails`.
    fn update_reporting_endpoint_group_details(
        &mut self,
        group: &Self::CachedReportingEndpointGroup,
    );

    /// `DeleteReportingEndpoint`.
    fn delete_reporting_endpoint(&mut self, endpoint: &Self::ReportingEndpoint);

    /// `DeleteReportingEndpointGroup`.
    fn delete_reporting_endpoint_group(&mut self, group: &Self::CachedReportingEndpointGroup);

    /// `Flush`: flushes the store.
    fn flush(&mut self);
}

/// `NetworkErrorLoggingService::PersistentNelStore`: stores NEL policies.
pub trait PersistentNelStore {
    /// `net::NetworkErrorLoggingService::NelPolicy`.
    type NelPolicy;

    /// `NelPoliciesLoadedCallback`: receives the policies that were loaded.
    type NelPoliciesLoadedCallback: FnOnce(Vec<Self::NelPolicy>);

    /// `LoadNelPolicies`. It initializes the store and retrieves the stored
    /// NEL policies. Called only once at startup.
    fn load_nel_policies(&mut self, loaded_callback: Self::NelPoliciesLoadedCallback);

    /// `AddNelPolicy`.
    fn add_nel_policy(&mut self, policy: &Self::NelPolicy);

    /// `UpdateNelPolicyAccessTime`.
    fn update_nel_policy_access_time(&mut self, policy: &Self::NelPolicy);

    /// `DeleteNelPolicy`.
    fn delete_nel_policy(&mut self, policy: &Self::NelPolicy);

    /// `Flush`: flushes the store.
    fn flush(&mut self);
}

/// `net::PersistentReportingAndNelStore`: stores Reporting reports, Reporting
/// clients, and NEL policies. The C++ class has no members of its own.
///
/// The two interfaces have `flush`, so a type that implements both has one
/// `flush` for each. Callers name the trait: `PersistentReportingStore::flush`
/// or `PersistentNelStore::flush`. In C++ the two `Flush` overrides are the
/// same override of the one class, so the port keeps them apart by trait.
pub trait PersistentReportingAndNelStore: PersistentReportingStore + PersistentNelStore {}

impl<T: PersistentReportingStore + PersistentNelStore> PersistentReportingAndNelStore for T {}
