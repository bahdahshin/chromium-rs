// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/enterprise/connectors/core`
//! and of other files of the slice.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files ported
//!
//! - `components/enterprise/connectors/core/process_extractor.{h,cc}`
//! - `components/enterprise/data_protection/features.{h,cc}`
//! - `components/enterprise/device_trust/core/attestation/google_keys.{h,cc}`
//! - `components/enterprise/device_trust/core/device_trust_key_manager.h`
//! - `components/enterprise/isolated_mode/isolated_mode_features.{h,cc}`
//! - `components/enterprise/net/core/timer_utils.{h,cc}`
//! - `components/manta/anchovy/anchovy_requests.{h,cc}`
//! - `components/webapps/browser/installable/installable_params.{h,cc}`
//! - `components/webapps/services/web_app_origin_association/web_app_origin_association_uma_util.{h,cc}`
//! - `components/media_control/browser/media_blocker.{h,cc}`
//! - `components/collaboration/public/collaboration_flow_entry_point.{h,cc}`
//! - `components/subscription_eligibility/subscription_eligibility_metrics_util.{h,cc}`
//! - `components/spellcheck/renderer/custom_dictionary_engine.{h,cc}`
//! - `components/web_modal/single_web_contents_dialog_manager.h`
//! - `components/web_modal/web_contents_modal_dialog_manager_delegate.{h,cc}`
//! - `components/system_cpu/host_processor_info_scanner.{h,cc}`
//! - `components/data_sharing/public/personal_collaboration_data/personal_collaboration_data_service.h`
//! - `components/private_ai/attestation/server_evidence.{h,cc}`
//! - `components/private_ai/phosphor/data_types.h`
//! - `components/desktop_to_mobile_promos/desktop_to_mobile_promos_metrics.{h,cc}`
//! - `components/multistep_filter/core/data_models/filter_annotation.{h,cc}`
//!
//! ## Not ported
//!
//! - The macOS calls of `process_extractor.cc` (`libproc`, `sysctl`,
//!   `base::GetParentProcessId`, `base::GetProcessExecutablePath`) are not
//!   made here. They are the [`process_extractor::ProcessLookup`] trait, which
//!   the caller supplies. This crate has no built-in implementation of it.
//! - `host_processor_info_scanner.cc` calls `host_processor_info` and
//!   `base::mac::GetCPUType`. Those are the
//!   [`host_processor_info_scanner::ProcessorInfoSource`] trait.
//! - `base::ScopedBlockingCall`, `base::SequenceChecker`,
//!   `DCHECK_CALLED_ON_VALID_SEQUENCE`, `GUARDED_BY_CONTEXT` and the
//!   `COMPONENT_EXPORT` macros have no effect in Rust and are not ported.
//! - `base::SupportsUserData` (the base of the personal collaboration data
//!   service) and the `base::CheckedObserver` base of its observer are not
//!   ported. `base::ScopedObservation` has no Rust counterpart; its two
//!   `ScopedObservationTraits` functions are
//!   [`personal_collaboration_data_service::ScopedObservationTraits`].
//! - `components/enterprise/connectors/core/process_extractor.cc` says that
//!   Windows and Linux support is to come. Those systems are left out here.
//! - The `iOS` branch of `kEnableWatermarkTimestampTimezone` is left out.
//! - The macOS branch of `host_processor_info_scanner.cc` is the only one
//!   there is. Its functions are ported against the trait above.
//!
//! ## Tests not ported
//!
//! - All unit tests of the slice are ported: `process_extractor_unittest.cc`
//!   (7 tests), `google_keys_unittest.cc` (2), `timer_utils_unittest.cc` (5),
//!   `filter_annotation_unittest.cc` (7), `custom_dictionary_engine_unittest.cc`
//!   (4) and `subscription_eligibility_metrics_util_unittest.cc` (1).
//! - `process_extractor_unittest.cc` runs the live ancestry test on the macOS
//!   lookup. Here that test runs on `/proc`, which is a stand-in for the macOS
//!   lookup. Its checks are the same.
//! - The `EXPECT_DCHECK_DEATH` tests of `filter_annotation_unittest.cc` are
//!   `#[should_panic]` tests, which run only with debug assertions, as the
//!   DCHECKs do.
//!
//! ## Differences from the C++
//!
//! - Paths are `String`, so `ParseKernProcArgs2Buffer` (`parse_kern_proc_args2_buffer`)
//!   rejects a buffer whose `exec_path` or argument is not UTF-8. The C++ keeps
//!   the bytes, and then uses `FilePath::FromUTF8Unsafe`.
//! - `base::DIR_HOME` is read from the `HOME` variable. A test sets it per
//!   thread with `HomeOverride`.
//! - The home directory and the OS calls are read through the trait, so the
//!   functions that took a `ProcessInfoProvider` callback take a
//!   `ProcessLookup` instead. A null callback cannot be made in Rust.
//! - `base::ProcessId` is `i32`, the POSIX `pid_t`.
//! - `GoogleKeys` stores the proto fields in plain structs. The proto messages
//!   are not in any crate.
//! - `CustomDictionaryEngine::init_async` runs the build as a task on the
//!   `TaskQueue` that the caller passes, in place of a thread pool. Its reply
//!   is the same task, and only the last call's reply is applied.
//! - `UmaHistogramEnumeration` calls take the `chromium_base::metrics::Histograms`
//!   recorder as a parameter.
//! - `base::Uuid` is not in any crate. `filter_annotation::Uuid` has the
//!   parts this file uses.
//! - `MediaBlocker` observes a `WebContentsRenderFrames` trait object, which
//!   it holds as a `Weak` reference, since the C++ observer does not own the
//!   web contents. The embedder calls its observer methods. Its hooks are
//!   [`media_blocker::MediaBlockerHooks`].
//! - `PersonalCollaborationDataService` observers are `Weak` references, since
//!   the C++ service does not own them.
//! - The functions of `isolated_mode_features` read the `FeatureList` that
//!   they are given, in place of the process-wide `base::FeatureList`.
//! - `DeviceTrustKeyManager` takes the nonce, the exported public key and the
//!   data to sign as bytes, because the C++ `std::string` values may hold any
//!   bytes.

pub mod anchovy_requests;
pub mod collaboration_flow_entry_point;
pub mod custom_dictionary_engine;
pub mod data_protection_features;
pub mod desktop_to_mobile_promos_metrics;
pub mod device_trust_key_manager;
pub mod filter_annotation;
pub mod google_keys;
pub mod host_processor_info_scanner;
pub mod installable_params;
pub mod isolated_mode_features;
pub mod media_blocker;
pub mod personal_collaboration_data_service;
pub mod phosphor_data_types;
pub mod process_extractor;
pub mod server_evidence;
pub mod single_web_contents_dialog_manager;
pub mod subscription_eligibility_metrics_util;
pub mod timer_utils;
pub mod web_app_origin_association_uma_util;
pub mod web_contents_modal_dialog_manager_delegate;
