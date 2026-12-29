// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of Chromium's `components/policy/core/common/cloud`
//! and `components/policy/core/common` in this slice, and of
//! `storage/browser/file_system/file_system_quota_util.h`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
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
//! - `JobConfigurationBase::GetURL`: a pure virtual in C++. In Rust the concrete
//!   request passes its URL to [`device_management_service::JobConfigurationBase::get_resource_request`].
//! - The `LOG_POLICY` messages of the C++ code.
//! - The iOS branch of `GetResourceRequest` (the OAuth token in the header) and
//!   the iOS branch of the constructor. Only the Linux behaviour is ported.
//! - The `DMServerJobConfiguration`, `EncryptedReportingJobConfiguration`,
//!   `CloudPolicyClient` and `mock_device_management_service` classes. They are
//!   in no slice, so the DM server URL parameters (`retry`, `last_error`,
//!   `request`) and the protobuf payloads are not available. The test fixture in
//!   `device_management_service::service_tests` has its own configuration and its
//!   own copy of the status mapping. That copy has the Linux error-detail branch of
//!   `MapNetErrorAndResponseToDMStatus` for a 410 response (`map_job_status`).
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
//! `device_management_service_unittest.cc`: 82 tests. Ported here, 71 of them,
//! in whole or in part:
//! - the seven `DeviceManagementRequestAuthTest` tests, as checks of
//!   `JobConfigurationBase::get_resource_request`, in
//!   `device_management_service::tests` under different names
//!   (`oauth_token_is_a_query_parameter`, `only_dm_token`, `only_enrollment_token`,
//!   `oauth_and_dm_token`, `oauth_and_enrollment_token`, `oidc_auth_and_id_token`,
//!   `cannot_use_oauth_token_as_auth_data`);
//! - 20 tests in `device_management_service::service_tests` (the cancellation
//!   tests, `RequestWithCookies`, `RequestWithoutCookies`, `RetryOnNetworkChanges`,
//!   `PolicyFetchRetryImmediately`, `RetryLimit`, `CancelDuringRetry`, the proxy
//!   tests and cancellation during a callback). `RetryOnProxyError` and
//!   `RetryOnNetworkChanges` do not check the `retry` and `last_error` URL
//!   parameters, which `DMServerJobConfiguration` in `dmserver_job_configurations.cc`
//!   adds; the test configuration here does not add them;
//! - 17 queue tests in `device_management_service::service_tests::queue`, the
//!   last of them `RealtimeEventsBypassQueue`. They use a `QueueConfig` whose
//!   `get_queueing_info` copies the tables of `DMServerJobConfiguration::GetQueueingInfo`
//!   (`dmserver_job_configurations.cc`). Protobuf request mutations are omitted,
//!   since they do not change the queue decision. `RealtimeEventsBypassQueue`
//!   starts its real-time jobs with the queue's own job type, without the real-time
//!   URL check and without the parse of the uploaded event IDs, which are in
//!   `RealtimeReportingJobConfiguration` (no slice);
//! - 12 tests in `device_management_service::service_tests::retry`: the
//!   `OidcEnrollmentRequestWithTimeout` timeout, `RetryableHttpStatusRecoversOnRetry`,
//!   the `RetryableHttpStatus*` and `ConfigDrivenRetry*` backoff tests with a per-job
//!   retry-code list, and the six `DeviceManagementServiceConfigRetryHistogramTest`
//!   cases. `RetryableHttpStatusRecoversOnRetry` does not check the protobuf payload
//!   of its retries, which `RegistrationJobConfiguration` builds in
//!   `dmserver_job_configurations.cc`. The histogram checks use exact histogram
//!   names, since `Histograms` cannot list names by prefix. The payload is a fixed
//!   byte string and the success body is a fixed placeholder;
//! - `DeviceManagementServiceFailedRequestTest` (8 `TEST_P`) in
//!   `device_management_service::service_tests::failed_request`, over the whole
//!   parameter list with the feature on and off. The status of a 410 response
//!   follows the Linux branch of `MapNetErrorAndResponseToDMStatus`
//!   (`map_job_status`): the error details of the body are parsed with the
//!   generated `DeviceManagementResponse`, and `kCbcmRequireErrorDetailForUnenrollment`
//!   is read from the feature list. The ChromeOS values of the C++ table are not used;
//! - `DeviceManagementServiceTest` request-building cases, in
//!   `device_management_service::service_tests::requests`: `RegisterRequest`,
//!   `CertBasedRegisterRequest`, `BrowserRegistrationRequest`,
//!   `PolicyAgentRegistrationRequest`, `RenewDmToken`, `OidcEnrollmentRequest` and
//!   `ApiAuthCodeFetchRequest`. These check the scheme, host, port and path of the
//!   URL, the upload body, the `Authorization` header and the callbacks. They do not
//!   check the query string, which `DMServerJobConfiguration::GetURL` builds in
//!   `dmserver_job_configurations.cc`.
//!
//! Not ported, 11 tests, with the reason for each:
//! - `DeviceManagementServiceTest::CriticalRequest` and `RequestWithProfileId`:
//!   they check only the query string (`critical`, `profileid`), which
//!   `DMServerJobConfiguration::GetURL` in `dmserver_job_configurations.cc` adds.
//! - `RegistrationJobOnBeforeRetry`: `PreservesCertRequest`, `SetsTokenReregister`
//!   and `SetsReregisterAfterHttp200ConnectionDrop` (`DeviceManagementServiceTestWithTimeManipulation`).
//!   Their expected values are the protobuf payloads that
//!   `RegistrationJobConfiguration::OnBeforeRetry` sets (`dmserver_job_configurations.cc`).
//! - Encrypted and realtime reporting (5 tests: `AcceptJsonMimeTypeFromProxyForEncryptedReporting`,
//!   `AcceptJsonMimeTypeFromProxyForRealtimeReporting`,
//!   `AcceptProtobufMimeTypeFromProxyForRealtimeReporting`,
//!   `RetryOnBadResponseFromProxyForEncryptedReporting`,
//!   `RetryOnJsonMimeTypeFromProxyWhenKillSwitchDisabled`). They run
//!   `EncryptedReportingJobConfiguration` and `RealtimeReportingJobConfiguration`,
//!   whose implementation files are in no slice, and their expected values are the
//!   responses that those classes parse.
//! - `DoesNotActivateFeatureForEmptyInitOrUnscopedJobs` checks the field-trial
//!   activation of the feature (`base::FieldTrialList::IsTrialActive`). chromium-base
//!   has no field trial, so the activation cannot be checked.
//!
//! So this crate is not complete. Files that still have unported functions do
//! not count as ported.

pub mod device_management_service;
pub mod file_system_quota_util;
pub mod policy_bundle;
