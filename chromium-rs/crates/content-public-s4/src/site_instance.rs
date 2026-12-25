// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/site_instance.h`.
//!
//! `SiteInstance` is an abstract class in C++, so it is a trait. Its
//! implementation is in the browser and not in this crate. The types that
//! the interface uses from other files (`BrowserContext`, `RenderProcessHost`,
//! `SecurityPrincipal`, `StoragePartitionConfig`, the pass key, the origin
//! source of isolation and the trace context) are associated types.

use crate::browsing_instance_id::BrowsingInstanceId;
use crate::id_type::IdType32;
use crate::site_instance_process_assignment::SiteInstanceProcessAssignment;
use std::ops::Deref;
use url_s2::gurl::GURL;

/// `content::SiteInstanceId`.
pub type SiteInstanceId = IdType32<SiteInstanceIdTag>;

/// `content::SiteInstanceGroupId`.
pub type SiteInstanceGroupId = IdType32<SiteInstanceGroupIdTag>;

/// The tag of [`SiteInstanceId`].
pub struct SiteInstanceIdTag;

/// The tag of [`SiteInstanceGroupId`].
pub struct SiteInstanceGroupIdTag;

/// `content::SiteInstance`: the browser-side handle of a site in a browsing
/// instance. In C++ it is reference counted, so every function that returns
/// `scoped_refptr<SiteInstance>` returns `Self::Ref` here.
///
/// The C++ methods are non-const, but they take `&self` here: the handle is
/// shared, so implementations use interior mutability where they need it.
pub trait SiteInstance {
    /// `scoped_refptr<SiteInstance>`: a counted handle to an implementation
    /// of this trait, which `Deref`s to it.
    type Ref: Clone + Deref<Target = Self>;
    /// `content::BrowserContext`.
    type BrowserContext;
    /// `content::RenderProcessHost`.
    type RenderProcessHost;
    /// `content::SecurityPrincipal`.
    type SecurityPrincipal;
    /// `content::StoragePartitionConfig`.
    type StoragePartitionConfig;
    /// `ChildProcessSecurityPolicy::IsolatedOriginSource`.
    type IsolatedOriginSource;
    /// `base::PassKey<SiteInstanceProcessCreationClient>`: a value that only
    /// `SiteInstanceProcessCreationClient` can make.
    type ProcessCreationPassKey;
    /// `perfetto::TracedProto<SiteInstance trace proto>`: the trace context.
    type TraceContext;

    /// `GetId`.
    fn get_id(&self) -> SiteInstanceId;

    /// `GetBrowsingInstanceId`.
    fn get_browsing_instance_id(&self) -> BrowsingInstanceId;

    /// `HasProcess`.
    fn has_process(&self) -> bool;

    /// `GetProcess`: `None` where the C++ pointer is null.
    fn get_process(&self) -> Option<&Self::RenderProcessHost>;

    /// `GetOrCreateProcess`, which only `SiteInstanceProcessCreationClient`
    /// may call, as the pass key shows.
    fn get_or_create_process(
        &self,
        pass_key: Self::ProcessCreationPassKey,
    ) -> &Self::RenderProcessHost;

    /// `GetOrCreateProcessForTesting`.
    fn get_or_create_process_for_testing(&self) -> &Self::RenderProcessHost;

    /// `GetSiteInstanceGroupId`.
    fn get_site_instance_group_id(&self) -> SiteInstanceGroupId;

    /// `GetBrowserContext`.
    fn get_browser_context(&self) -> &Self::BrowserContext;

    /// `GetSecurityPrincipal`.
    fn get_security_principal(&self) -> &Self::SecurityPrincipal;

    /// `GetRelatedSiteInstance`.
    fn get_related_site_instance(&self, url: &GURL) -> Self::Ref;

    /// `IsRelatedSiteInstance`.
    fn is_related_site_instance(&self, instance: &Self) -> bool;

    /// `GetRelatedActiveContentsCount`.
    fn get_related_active_contents_count(&self) -> usize;

    /// `RequiresDedicatedProcess`.
    fn requires_dedicated_process(&self) -> bool;

    /// `IsSameSiteWithURL`.
    fn is_same_site_with_url(&self, url: &GURL) -> bool;

    /// `GetLastProcessAssignmentOutcome`.
    fn get_last_process_assignment_outcome(&self) -> SiteInstanceProcessAssignment;

    /// `WriteIntoTrace`.
    fn write_into_trace(&self, context: Self::TraceContext);

    /// `EstimateOriginAgentClusterOverheadForMetrics`.
    fn estimate_origin_agent_cluster_overhead_for_metrics(&self) -> i32;

    /// `SiteInstance::Create`: a new SiteInstance in `browser_context`.
    fn create(browser_context: &Self::BrowserContext) -> Self::Ref
    where
        Self: Sized;

    /// `SiteInstance::CreateForURL`.
    fn create_for_url(browser_context: &Self::BrowserContext, url: &GURL) -> Self::Ref
    where
        Self: Sized;

    /// `SiteInstance::CreateForGuest`.
    fn create_for_guest(
        browser_context: &Self::BrowserContext,
        partition_config: &Self::StoragePartitionConfig,
    ) -> Self::Ref
    where
        Self: Sized;

    /// `SiteInstance::CreateForFixedStoragePartition`.
    fn create_for_fixed_storage_partition(
        browser_context: &Self::BrowserContext,
        url: &GURL,
        partition_config: &Self::StoragePartitionConfig,
    ) -> Self::Ref
    where
        Self: Sized;

    /// `SiteInstance::ShouldAssignSiteForURL`.
    fn should_assign_site_for_url(url: &GURL) -> bool
    where
        Self: Sized;

    /// `SiteInstance::StartIsolatingSite`. The C++ default `should_persist =
    /// true` is passed explicitly here.
    fn start_isolating_site(
        context: &Self::BrowserContext,
        url: &GURL,
        source: Self::IsolatedOriginSource,
        should_persist: bool,
    ) where
        Self: Sized;
}
