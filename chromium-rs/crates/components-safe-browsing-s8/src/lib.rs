// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of Chromium's `components/safe_browsing/core/browser/db` and related
//! files, in the state of this pass.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/update_client/request_sender.h` and `request_sender.cc`:
//!   [`request_sender`]. The ML-DSA-44 key of `request_sender.cc` is in
//!   [`cup_public_key`].
//! - `components/safe_browsing/core/browser/db/v4_get_hash_protocol_manager.h`
//!   and `.cc`: [`v4_get_hash_protocol_manager`].
//! - `components/policy/core/common/cloud/reporting_job_configuration_base.h`
//!   and `.cc`: [`reporting_job_configuration_base`].
//!
//! ## Not ported
//!
//! - `request_sender.cc`: the `DCHECK_CALLED_ON_VALID_SEQUENCE` checks are not
//!   ported. The sequence is the task runner that the caller gives, and the
//!   `RequestSender` is not `Send`, so it stays on that sequence.
//! - `request_sender.cc`: the `VLOG` logging is not ported.
//! - `request_sender.h`: `RequestSender::GetKey` is declared, but no `.cc`
//!   defines it, so there is nothing to port.
//! - `v4_get_hash_protocol_manager.cc`: the `DCHECK_CALLED_ON_VALID_SEQUENCE`
//!   checks, the `DVLOG` logging and the `TRACE_EVENT` tracing are not ported.
//! - `reporting_job_configuration_base.cc`: no logging is ported.
//!
//! ## Tests not ported
//!
//! - `request_sender_unittest.cc`, `RequestSendSuccess`: the C++ test checks
//!   that the response has 434 bytes. Its reply file, `updatecheck_reply_1.json`,
//!   is not in the source tree, so the port uses a reply of its own. It checks
//!   that the body is passed on and that the `X-Retry-After` value is parsed.
//! - `request_sender_unittest.cc`: the URL loader interceptor and the test
//!   configurator are replaced by a scripted fetcher. Each test gives the
//!   requests the replies it needs.
//! - `v4_get_hash_protocol_manager_unittest.cc`: all 17 `TEST` cases are ported
//!   in [`v4_get_hash_protocol_manager::tests`], with the helpers of
//!   `sb_test_util.cc` that they use.
//! - `reporting_job_configuration_base` has no C++ unit test of its own. Its
//!   subclasses have tests in files outside this crate.
//!
//! ## Differences from the C++
//!
//! - The C++ class posts to `base::SequencedTaskRunner::GetCurrentDefault()`.
//!   Here the runner is given in [`request_sender::RequestSenderContext`].
//! - The clock, the histograms, and the CUP crypto (the primitives, the random
//!   bytes and the signature check) are given in the same context. The CUP
//!   crypto is the trait [`request_sender::CupCrypto`].
//! - The CUP signer is built with a [`crypto_s2::keypair::KeyLibrary`], which
//!   the caller passes to [`request_sender::RequestSender::new`].
//! - `RequestSenderCallback` takes the response as `&str`. A response that is
//!   not UTF-8 is handled by the caller of the fetcher.
//! - The `Set-Cookie` header is received but not used, as in the C++ code.
//! - The completion callback of the fetcher is a `Box<dyn FnOnce>`, and the
//!   response-started callback is an `Rc<dyn Fn>`, as in `network.rs`.
//! - `base::TimeTicks::Now()` is the `now_ticks` of the clock in the context.
//! - The C++ goes on to the next URL only if `PostTask` accepts the step, and
//!   otherwise reports the error. [`components_safe_browsing_s6::task_runner::SequencedTaskRunner::post_task`]
//!   returns nothing, so the port posts every step and does not report the
//!   error in that case.
//! - The C++ test fixture runs every test for both values of the foreground
//!   flag. Only `request_send_success` sends that header, so the port runs
//!   both values in that test only.
//! - `V4GetHashProtocolManager` is a concrete struct. The C++ class is
//!   virtual, and it has one implementation, so no override is needed. The
//!   factory returns the struct by value, not as `unique_ptr`.
//! - The global factory is a thread-local, [`v4_get_hash_protocol_manager::register_factory`].
//!   The network is the trait `GetHashNetwork`, so the caller must disable the
//!   cache and omit credentials, as the C++ `SimpleURLLoader` does.
//! - `ListIdentifier::new_v4` panics if `LOCAL_LISTS_USE_S_BV5` is enabled.
//!   The caller must not use the v4 protocol manager with v5 enabled. Unknown
//!   proto enum values are skipped before a list identifier is built, which
//!   gives the same result as the C++ code.
//! - Seconds beyond the range of a `TimeDelta` are clamped, and the clock is
//!   read once per response, while the C++ code reads it several times.
//! - Cache keys are visited in sorted order, while the C++ `unordered_map` has
//!   no order.
//! - A finished request leaves the pending requests before its callback runs.
//!   The C++ code runs the callback first and erases the request afterwards.
//! - The webui `FullHashCacheInfo` has `String` fields, so the hash prefixes and
//!   full hashes are converted with `String::from_utf8_lossy`.
//! - The DCHECK that the notification-abuse list is a v4 list is not ported.
//! - `ReportingJobConfigurationBase` is a struct holding a
//!   [`components_policy_s4::device_management_service::JobConfigurationBase`],
//!   and it implements `JobConfiguration`. The C++ virtual hooks are the trait
//!   `ReportingJobHooks`.
//! - The process services of the reporting class (the feature list, the
//!   histograms, the Wi-Fi name, the version, the executable path and the API
//!   key) are the trait `ReportingSystem`.
//! - The upload callback has no `Job` argument, because the Rust job has no
//!   handle to pass.

pub mod cup_public_key;
pub mod reporting_job_configuration_base;
pub mod request_sender;
pub mod v4_get_hash_protocol_manager;
