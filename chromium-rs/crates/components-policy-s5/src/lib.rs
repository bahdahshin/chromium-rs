// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of five C++ files from three Chromium components.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported files
//!
//! - `components/policy/core/common/cloud/cloud_policy_validator.{h,cc}`: the
//!   [`cloud_policy_validator`] module.
//! - `components/policy/core/common/cloud/resource_cache.{h,cc}`: the
//!   [`resource_cache`] module.
//! - `components/sync/engine/data_type_processor_proxy.{h,cc}`: the
//!   [`data_type_processor_proxy`] module.
//! - `components/sync/engine/forwarding_data_type_processor.{h,cc}`: the
//!   [`forwarding_data_type_processor`] module.
//! - `components/visitedlink/common/visitedlink_common.{h,cc}`: the
//!   [`visitedlink_common`] module.
//!
//! ## Not ported
//!
//! - `CloudPolicySettings` (`enterprise_management::CloudPolicySettings`): its
//!   proto is not in the source tree, so `UserCloudPolicyValidator` is not
//!   defined. [`CloudPolicyValidator`] takes any payload message type.
//! - `LOG_POLICY`, `VLOG_POLICY` and `DLOG_POLICY` messages: logging is not
//!   ported.
//! - `UMA_HISTOGRAM_*`: the samples go to a [`MetricSink`] that the caller
//!   supplies. The default sink drops them.
//! - The C++ compiles the Chrome OS branch of the verification key with
//!   `BUILDFLAG(IS_CHROMEOS)`. Here the caller passes that choice as
//!   `is_chromeos`. The check of the image, `SysInfo::CrashIfChromeOSNonTestImage`,
//!   is ported as `cloud_policy_validator::crash_if_chromeos_non_test_image`
//!   on top of `chromeos-ash-s16`.
//!
//! ## Tests not ported
//!
//! The C++ `cloud_policy_validator_unittest.cc` has 57 tests. 55 of them are
//! ported in `cloud_policy_validator::tests`. `CloudPolicySettings` and an RSA
//! implementation are not there, so the payload is `ExternalPolicyData`, and
//! the signatures are those of a fake scheme. The real RSA test keys are not
//! used.
//!
//! These two set the content of the Chrome OS release file, which the port
//! cannot do:
//!
//! - `CloudPolicyValidatorTest.SuccessfulValidationWithDisableKeyVerificationOnTestImage`.
//!   `successful_validation_with_disabled_key_verification` checks the
//!   validation without a verification key.
//! - `CloudPolicyValidatorTest.CrashIfDisableKeyVerificationWithoutTestImage`
//!
//! `resource_cache_unittest.cc`: all five `ResourceCacheTest` tests are ported in
//! `resource_cache::tests`, including the two POSIX symlink tests.
//!
//! `visitedlink_common.cc` and the two sync processor files have no unit tests
//! in the C++ tree of this slice.
//!
//! ## Differences from the C++
//!
//! - The C++ `CloudPolicyValidatorBase` and `CloudPolicyValidator<P>` are one
//!   generic struct. The validator is created with its verifier and the
//!   verification key as arguments, because the C++ reads them from globals.
//! - `CHECK_IS_TEST()` for the `--policy-verification-key` switch is the
//!   `is_test` argument of `current_policy_verification_key`.
//! - The validation runs on a background [`chromium_base::task::RemotePoster`],
//!   and the completion on a reply poster. The C++ posts to the task runner of
//!   the caller.
//! - `ResourceCache` runs the initial size computation in its constructor. The
//!   C++ posts it to its task runner.
//! - Parsing a `PolicyData` that fails leaves an empty value, where the C++
//!   keeps the fields it parsed before the error.
//! - The MD5 hash and the URL parsing of `visitedlink` take their
//!   implementations as arguments.
//! - `visitedlink_common`: the C++ holds a span into shared memory for the hash
//!   table. Here the object owns the table, which the caller sets.

pub mod cloud_policy_validator;
pub mod data_type_processor_proxy;
pub mod forwarding_data_type_processor;
pub mod resource_cache;
pub mod visitedlink_common;

pub use cloud_policy_validator::{CloudPolicyValidator, MetricSink};
