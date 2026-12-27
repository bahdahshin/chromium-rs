// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of Chromium's `components/policy/core/common/cloud`
//! and `components/policy/core/common` in this slice, and of
//! `storage/browser/file_system/file_system_quota_util.h`.
//!
//! ## State
//!
//! This crate has not been accepted, because about 50 of the 82 C++ tests of
//! the device management service are not ported, and the service was not fully
//! compared with the C++.
//!
//! ## C++ files covered
//!
//! - `components/policy/core/common/policy_bundle.h` and `.cc`: [`policy_bundle`].
//!   Complete for the bundle. The value type is the trait [`policy_bundle::PolicyMapOps`],
//!   because `policy_map.h` is in no crate.
//! - `storage/browser/file_system/file_system_quota_util.h`: [`file_system_quota_util`].
//!   The interface, complete.
//! - `components/policy/core/common/cloud/device_management_service.h` and `.cc`:
//!   [`device_management_service`]. Ported, except the parts listed below.
//!
//! ## Not ported
//!
//! The following parts of `device_management_service.{h,cc}` are not in this
//! crate yet:
//!
//! - `DeviceManagementService::RecordQueueWaitTime` and
//!   `RecordQueueWatchdogEvicted`: the UMA histograms
//!   `Enterprise.DMServerRequestQueueWaitTime` and
//!   `Enterprise.DMServerRequestQueueWatchdogEvicted` are not recorded.
//! - `JobConfigurationBase::GetURL`: a pure virtual in C++. In Rust the concrete
//!   request passes its URL to [`device_management_service::JobConfigurationBase::get_resource_request`].
//! - The UMA histograms `Enterprise.DMServerResponseCode` and the queue
//!   histograms. `Enterprise.DMServerRequestSuccess`,
//!   `Enterprise.DMServerConfigRetryResult` and
//!   `Enterprise.DMServerRetryResponseCode` are recorded through
//!   `chromium_base::metrics::Histograms`.
//! - The `LOG_POLICY` messages of the C++ code.
//! - The iOS branch of `GetResourceRequest` (the OAuth token in the header) and
//!   the iOS branch of the constructor. Only the Linux behaviour is ported.
//! - The `DMServerJobConfiguration`, `EncryptedReportingJobConfiguration`,
//!   `CloudPolicyClient` and `mock_device_management_service` classes. They are
//!   in no slice, so the DM server URL parameters (`retry`, `last_error`,
//!   `request`), the protobuf payloads and the error-detail branch of
//!   `MapNetErrorAndResponseToDMStatus` are not available. The test fixture in
//!   `device_management_service::service_tests` has its own configuration and
//!   its own copy of the status mapping, without the error-detail branch.
//! - `FileSystemQuotaUtil` has no implementation in this crate: its
//!   `FileSystemContext`, `QuotaManagerProxy`, `QuotaReservation`, `BucketLocator`,
//!   `StorageKey` and `FileError` types are associated types.
//!
//! The service itself is ported in `device_management_service::service`:
//! [`device_management_service::DeviceManagementService`], [`device_management_service::Job`],
//! [`device_management_service::JobForTesting`], the scope queues, the retry
//! timers and the URL loader trait [`device_management_service::SharedUrlLoaderFactory`].
//! The URL loader is a trait object, so the tests use a fake one.
//! A dropped [`device_management_service::Job`] cancels its request, as destroying
//! the `SimpleURLLoader` does.
//!
//! ## Histograms and clocks
//!
//! The retry timers use `chromium_base::task::TaskQueue` in place of the
//! `SequencedTaskRunner`. Time is the mock time of that queue. The histograms
//! are `chromium_base::metrics::Histograms`, which can be read per name, but
//! cannot list names with a prefix. The fixture in the tests checks only the
//! per-job-type histogram name, so the C++ `TearDown` check that no other
//! histogram was recorded is not reproduced.

//! ## Differences from the C++
//!
//! - `JobType::Invalid` and the Active Directory job types: the C++
//!   `GetJobTypeAsString` calls `NOTREACHED()` for the Active Directory types.
//!   The port returns `"Invalid"` for them.
//! - `GetConfigRetrySuccessBucket` returns `None` where the C++ calls `NOTREACHED()`.
//! - `GetRetryDelay` for `NoRetry` returns zero where the C++ calls `NOTREACHED()`.
//! - `GetResourceRequest` takes the URL from the caller (`GetURL(last_error)` of
//!   the concrete configuration) and does not call a virtual method.
//! - `net::SiteForCookies::FromUrl` uses an empty public suffix list.
//! - The traffic annotation keeps only the unique ID of the annotation; the
//!   annotation text is not kept.
//! - `RandTimeDelta` takes the random source as a parameter. The C++ uses
//!   `base::RandGenerator`.
//! - `PolicyBundle::MergeFrom` looks up each namespace of `other` in `self`. The
//!   C++ walks two sorted maps. The result is the same.
//! - `PolicyBundle::Get` for a missing namespace returns a reference to the empty
//!   map stored in the bundle, not to a static map.
//!
//! ## Tests not ported
//!
//! `policy_bundle_unittest.cc`:
//! - `PolicyBundleTest.MergeFrom`: it compares the results of merging `PolicyMap`s,
//!   with the conflict messages of `PolicyMap::AddConflictingPolicy` and
//!   `AddMessage`. Those are `PolicyMap` behaviour. Its implementation,
//!   `components/policy/core/common/policy_map.cc`, is in no slice, and
//!   `PolicyMap` is not in this crate. The bundle-level parts of the merge are tested in
//!   `policy_bundle::tests::merge_from_keeps_and_copies_namespaces` and
//!   `merge_from_does_not_change_the_source`.
//!
//! The other tests of `policy_bundle_unittest.cc` (`Get`, `CopyFrom`, `Equals`)
//! are ported in `policy_bundle::tests`, with the same namespaces, policy
//! names, levels, scopes and sequence of calls. They use a test-only map
//! `TestPolicyMap` in place of `PolicyMap`, and its values are integers in
//! place of `base::Value`. The expected results are the same.
//!
//! `device_management_service_unittest.cc`: 82 tests. Ported here, 27 of them:
//! - the seven `DeviceManagementRequestAuthTest` tests, as checks of
//!   `JobConfigurationBase::get_resource_request`. They are in
//!   `device_management_service::tests` under different names
//!   (`oauth_token_is_a_query_parameter`, `only_dm_token`, `only_enrollment_token`,
//!   `oauth_and_dm_token`, `oauth_and_enrollment_token`, `oidc_auth_and_id_token`,
//!   `cannot_use_oauth_token_as_auth_data`);
//! - twenty tests in `device_management_service::service_tests`: the
//!   cancellation tests, `RequestWithCookies` and `RequestWithoutCookies`,
//!   `RetryOnNetworkChanges`, `PolicyFetchRetryImmediately`, `RetryLimit`,
//!   `CancelDuringRetry`, the proxy tests and the cancellation during a callback.
//!   `RetryOnProxyError` and `RetryOnNetworkChanges` do not check the `retry` and
//!   `last_error` URL parameters, which `DMServerJobConfiguration` adds.
//!
//! Not ported, 55 tests:
//! - the `DeviceManagementServiceQueueTest` cases (the scope queues with a
//!   `CloudPolicyClient` or `DMServerJobConfiguration`, and the queue wait-time
//!   histograms);
//! - the time-manipulation cases, which use the DM server's request parameters;
//! - `DeviceManagementServiceConfigRetryHistogramTest`, which checks the
//!   `Enterprise.DMServerConfigRetryResult` samples through the configuration;
//! - `OidcEnrollmentRequestWithTimeout` and the tests with a DM server URL
//!   parameter, which need `DMServerJobConfiguration`.
//!
//! So this crate is not complete. Files that still have unported functions do
//! not count as ported.

pub mod device_management_service;
pub mod file_system_quota_util;
pub mod policy_bundle;
