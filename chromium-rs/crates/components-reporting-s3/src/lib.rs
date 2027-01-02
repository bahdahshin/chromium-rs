// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these C++ files:
//!
//! - `components/contextual_cueing/ucb_scorer.h` and `ucb_scorer.cc`:
//!   [`ucb_scorer`].
//! - `components/reporting/compression/decompression.h` and `.cc`:
//!   [`decompression`].
//! - `components/reporting/compression/compression_module.h` and `.cc`:
//!   [`compression_module`].
//! - `components/reporting/encryption/encryption.h` and `.cc`:
//!   [`encryption`], with the decryption side in [`decryption`].
//! - `components/reporting/encryption/verification.h` and `.cc`:
//!   [`verification`].
//! - `components/reporting/health/health_module.h` and `.cc`:
//!   [`health_module`].
//! - `components/reporting/health/health_module_delegate_impl.h` and `.cc`:
//!   [`health_module_delegate_impl`].
//! - `components/reporting/resources/resource_managed_buffer.h` and `.cc`:
//!   [`resource_managed_buffer`].
//! - `components/reporting/util/task_runner_context.h`: [`task_runner_context`].
//! - `components/blocked_content/url_list_manager.h` and `.cc`:
//!   [`url_list_manager`].
//! - `components/certificate_matching/auto_select_certificates.h` and `.cc`:
//!   [`auto_select_certificates`].
//! - `components/push_notification/push_notification_client_id.h` and `.cc`:
//!   [`push_notification_client_id`].
//! - `components/user_manager/user_manager_policy_util.h` and `.cc`:
//!   [`user_manager_policy_util`].
//! - `components/account_id/account_id_literal.h`: [`account_id_literal`].
//! - `components/search_provider_logos/fixed_logo_api.h` and `.cc`:
//!   [`fixed_logo_api`].
//! - `components/ntp_tiles/enterprise/enterprise_shortcut.h` and `.cc`:
//!   [`enterprise_shortcut`].
//! - `components/certificate_model/x509_certificate_constants.h`:
//!   [`x509_certificate_constants`], except for the six constants listed below.
//!
//! ## State
//!
//! This crate has not been accepted, because several small files are not
//! ported, and the compression, encryption and health files have not been
//! compared with the C++.
//!
//! ## Not ported
//!
//! These files of the slice are not ported. Their rows in `PORTED.tsv` say
//! `missing`, and each row says what it needs:
//!
//! - `components/contextual_search/consent_kit/consent_kit_result_parser.h`
//!   and `.cc`: the `identity_consent` proto is not generated in `chromium-proto`.
//! - `components/login_detection/login_detection_prefs.h` and `.cc`,
//!   `components/privacy_sandbox/privacy_sandbox_prefs.h` and `.cc`, and
//!   `components/profile_metrics/profile_counts_timer.h` and `.cc`: they need
//!   the components-prefs registry and the profile types.
//! - `components/offline_items_collection/core/utilities/file_existence_checker.h`:
//!   the task runner based file checks.
//! - `components/paint_preview/browser/hit_tester.h` and `.cc`: the paint
//!   preview protos and the `cc` rtree.
//! - `components/persistent_cache/mojom/persistent_cache_mojom_traits.h` and
//!   `.cc`: the generated mojom traits.
//! - `components/stream_transport/internal/proto_stream/resume_body_connection_delegate.h`
//!   and `.cc`: the stream transport connection types.
//! - `components/translate/content/browser/content_record_page_language.h` and
//!   `.cc`: the navigation types of content-public.
//! - `components/translate/core/browser/translate_ranker.h`: the translate
//!   ranker model.
//! - `components/webdata/common/web_data_service_consumer.h` and `.cc`: the
//!   web data service types.
//! - `components/live_caption/views/format_constants.h`: the view constants
//!   need `gfx::Insets` and the `BUILDFLAG(IS_CHROMEOS)` choice.
//! - `components/certificate_model/x509_certificate_constants.h`: six constants
//!   whose `OBJ_ENC_*` values are BoringSSL object table macros that the tree
//!   does not have, and `kNameStringHandling`, which is a BoringSSL enum.
//!
//! ## Tests not ported
//!
//! The unit tests of the ported files are ported, with the exception of these,
//! whose files are not ported: `consent_kit_result_parser_unittest.cc`,
//! `login_detection_prefs_unittest.cc`, `file_existence_checker_unittest.cc`,
//! `hit_tester_unittest.cc`, `persistent_cache_mojom_traits_unittest.cc`,
//! `profile_counts_timer_unittest.cc` and
//! `resume_body_connection_delegate_unittest.cc`.
//!
//! ## Differences from the C++
//!
//! - `Decompression::DecompressRecord` takes the Snappy decoder as a
//!   [`decompression::SnappyUncompress`] argument, and the compression module
//!   takes the encoder as [`compression_module::SnappyCompress`]. The Snappy
//!   library is not in the source tree of the crates.
//! - The tests of the compression module compare the output with a small test
//!   encoder of the Snappy raw format, not with the Snappy library.
//! - The tests of the certificate matching use fake certificates with the
//!   issuer and the subject of the test files, because the PEM files are not
//!   loaded here.
//! - The signature verification test of the fixed key accepts exactly the
//!   triple of the C++ test: there is no Ed25519 implementation in the tree.
//! - Sequences are threads: each [`sequenced_runner::SequencedTaskRunner`]
//!   runs its tasks in order on one thread, and `post_to_thread_pool` starts a
//!   thread per task.
//! - Callbacks are boxed `FnOnce` values that are `Send`. Objects that hold
//!   `Histograms`, which is not `Send`, do not cross threads: the UMA records
//!   go through a sink that the caller provides.
//! - The health module keeps no `HealthModuleFiles` after `Init`, which the C++
//!   keeps, because nothing reads it after `Init`.
//! - `base::WeakPtr` is replaced by `Arc` ownership of the delegate.
//! - A C++ `std::u16string` title is a `String`.
//! - Byte data is `Vec<u8>` and `&[u8]`.
//! - `std::max` and `std::min` on doubles are reproduced with the same
//!   comparison order as C++, so that NaN is handled in the same way.

pub mod account_id_literal;
pub mod auto_select_certificates;
#[cfg(test)]
mod auto_select_certificates_tests;
pub mod compression_module;
#[cfg(test)]
mod compression_module_tests;
pub mod decompression;
pub mod decryption;
pub mod encryption;
#[cfg(test)]
mod encryption_tests;
pub mod enterprise_shortcut;
#[cfg(test)]
mod fake_primitives;
pub mod fixed_logo_api;
pub mod health_module;
pub mod health_module_delegate_impl;
#[cfg(test)]
mod health_module_delegate_impl_tests;
#[cfg(test)]
mod health_module_tests;
pub mod push_notification_client_id;
pub mod rand_util;
pub mod resource_managed_buffer;
pub mod sequenced_runner;
pub mod task_runner_context;
#[cfg(test)]
mod task_runner_context_tests;
pub mod test_support_callbacks;
pub mod testing_primitives;
pub mod ucb_scorer;
pub mod url_list_manager;
#[cfg(test)]
mod url_list_manager_tests;
pub mod user_manager_policy_util;
pub mod verification;
pub mod x509_certificate_constants;
