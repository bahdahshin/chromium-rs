// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files of Chromium's `components/password_manager/core/browser`
//! and `components/url_formatter/spoof_checks/top_domains`.
//!
//! C++ files covered:
//!
//! - `components/password_manager/core/browser/actor_login/internal/actor_login_permission_service_impl.h`
//!   and `.cc` as [`actor_login_permission_service_impl`]
//! - `components/url_formatter/spoof_checks/top_domains/top_domain_util.h` and
//!   `.cc` as [`top_domain_util`]
//! - `components/password_manager/core/browser/well_known_change_password/well_known_change_password_util.h`
//!   and `.cc` as [`well_known_change_password_util`]
//! - `components/password_manager/core/browser/affiliation/affiliated_match_helper.h`
//!   and `.cc` as [`affiliated_match_helper`]
//! - `components/password_manager/core/browser/ode/on_device_encryption_data_type_specific_metrics_reporter.h`
//!   and `.cc` as [`ode_metrics_reporter`]
//! - `components/password_manager/core/browser/sharing/outgoing_password_sharing_invitation_sync_bridge.h`
//!   and `.cc` as [`outgoing_password_sharing_invitation_sync_bridge`]
//! - `components/password_manager/core/browser/remote_actor/remote_actor_credential_store_client.h`
//!   and `.cc` as [`remote_actor_credential_store_client`]
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The traffic annotation of the remote actor client
//!   (`kPassboxTrafficAnnotation`) is not ported. It is the annotation of the
//!   network request, which the request does not carry here.
//!
//! ## Tests not ported
//!
//! No test of the C++ files of this slice is left out:
//!
//! - The 18 `ActorLoginPermissionServiceImplTest` tests of
//!   `actor_login_permission_service_impl_unittest.cc` are ported in the test
//!   module of [`actor_login_permission_service_impl`], with a fake transport in
//!   place of the identity manager and the URL loader factory. The fake answers
//!   the token and the download requests when the test does. The test clock is a
//!   fixed time.
//! - The 2 `TopDomainUtilTest` tests (`IsEditDistanceCandidate` and
//!   `HostnameWithoutRegistry`) are in [`top_domain_util`].
//! - The 3 `WellKnownChangePasswordUtilTest` tests are in
//!   [`well_known_change_password_util`].
//! - The 13 `AffiliatedMatchHelperTest` tests of
//!   `affiliated_match_helper_unittest.cc` are in the test module of
//!   [`affiliated_match_helper`], with a fake `AffiliationService`.
//! - The 22 `OnDeviceEncryptionDataTypeSpecificMetricsReporterTest` tests of
//!   `on_device_encryption_data_type_specific_metrics_reporter_unittest.cc` are
//!   in the test module of [`ode_metrics_reporter`]. The parameterized test has
//!   its seven cases in one test. The fixture's mock time, histograms, preferences
//!   and feature are fakes of the traits of that module.
//! - The 7 `OutgoingPasswordSharingInvitationSyncBridgeTest` tests of
//!   `outgoing_password_sharing_invitation_sync_bridge_unittest.cc` are in the
//!   test module of [`outgoing_password_sharing_invitation_sync_bridge`]. The
//!   mock processor is a fake of the `DataTypeLocalChangeProcessor` trait. A
//!   further test drives the bridge through the `DataTypeSyncBridge` trait.
//! - The 3 `RemoteActorCredentialStoreClientTest` tests of
//!   `remote_actor_credential_store_client_unittest.cc` are in the test module of
//!   [`remote_actor_credential_store_client`], with a fake transport that
//!   answers at once.
//!
//! ## Differences from the C++
//!
//! - [`top_domain_util::is_edit_distance_candidate`] and
//!   [`top_domain_util::hostname_without_registry`] take the IDNA converter and
//!   the suffix graph as arguments. The C++ reads a graph built into Chromium.
//! - The registry tests use a [`net_base_s1::registry_controlled_domain::RuleList`]
//!   with a few public and private rules (`com`, `tr`, `com.tr`, `blogspot.com`).
//!   They do not use the whole public suffix list. The test converter accepts
//!   ASCII hosts only, because ICU is not ported.
//! - [`affiliated_match_helper::AffiliatedMatchHelper`] shares its affiliation
//!   service and its callbacks through `Rc`. Its `GetWeakPtr` is
//!   [`affiliated_match_helper::AffiliatedMatchHelperWeak`]. The virtual methods
//!   of the C++ class are plain methods.
//! - [`actor_login_permission_service_impl::ActorLoginPermissionServiceImpl`]
//!   takes the identity manager, the URL loader and the task sequence as one
//!   [`actor_login_permission_service_impl::ActorLoginPermissionTransport`].
//!   Its shutdown cancels the transport's in-flight requests, but the traffic
//!   annotation of the C++ is not ported.
//! - The static `IsValidWebCredential` takes the URL environment, because a
//!   facet URI is parsed with the IDNA converter and the suffix graph.
//! - The affiliation service is borrowed while it answers. When it answers
//!   during the call, the helper keeps the result until the call returns, and
//!   then runs the user callback. So a callback may call the helper again.
//! - [`ode_metrics_reporter::OnDeviceEncryptionDataTypeSpecificMetricsReporter`]
//!   takes its preferences, timer, sequence, feature and histograms through
//!   [`ode_metrics_reporter::ReporterEnvironment`], and its tracker through
//!   [`ode_metrics_reporter::OnDeviceEncryptionStateSource`]. This crate has no
//!   browser implementation of the environment. The sequence checks are not
//!   ported.
//! - [`outgoing_password_sharing_invitation_sync_bridge::OutgoingPasswordSharingInvitationSyncBridge`]
//!   is generic over its change processor, a `DataTypeLocalChangeProcessor`
//!   of `EntityData`, and it implements the `DataTypeSyncBridge` trait over
//!   it. The client tag hash and the random GUID are traits, because the hash
//!   needs SHA-1 and the GUID needs the random source. The metadata change list
//!   is passed to `Put()`. `MergeFullSyncData` and `ApplyIncrementalSyncChanges`
//!   take it and do not use it, as in C++. The histograms are a
//!   [`chromium_base::metrics::Histograms`]. The commit error code is recorded
//!   as its value, but at most at `ErrorCode_ARRAYSIZE` (3): the histogram
//!   interface has no bucket kind, so a larger code is recorded at 3, as the
//!   overflow bucket of `UmaHistogramExactLinear` is.
//! - [`remote_actor_credential_store_client::RemoteActorCredentialStoreClient`]
//!   takes the transport, the client tag hash, the clock and the histograms as
//!   arguments. The endpoint is given to `new`; [`remote_actor_credential_store_client::get_endpoint_url_base`]
//!   reads the `--passbox-endpoint` value. The posted tasks run in
//!   `run_posted_tasks`.

pub mod actor_login_permission_service_impl;
pub mod affiliated_match_helper;
pub mod ode_metrics_reporter;
pub mod outgoing_password_sharing_invitation_sync_bridge;
pub mod remote_actor_credential_store_client;
pub mod top_domain_util;
pub mod well_known_change_password_util;
