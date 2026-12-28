// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of slice `chromeos-ash-s21` of Chromium's `chromeos/ash/components`.
//!
//! The C++ files covered, each with its Rust module in this crate:
//!
//! - `login/auth/public/authentication_error.{h,cc}`: `authentication_error`
//! - `metrics_reporting/metric_default_utils.{h,cc}`: `metric_default_utils`
//! - `mojo_proxy/mojo_core/public/cpp/system/data_pipe.h`: `mojo_data_pipe`
//! - `mojo_proxy/mojo_core/public/cpp/system/wait.{h,cc}`: `mojo_wait`
//! - `network/hermes_metrics_util.{h,cc}`: `hermes_metrics_util`
//! - `osauth/public/auth_factor_status_consumer.h`: `auth_factor_status_consumer`
//! - `osauth/impl/auth_hub_attempt_handler.{h,cc}`: `auth_hub_attempt_handler`
//! - `phonehub/feature_status_provider.{h,cc}`: `feature_status_provider`
//! - `phonehub/phone_hub_ui_readiness_recorder.{h,cc}`: `phone_hub_ui_readiness_recorder`
//! - `platform_keys/keystore_service_util.{h,cc}`: `keystore_service_util`
//! - `report/utils/network_utils.{h,cc}`: `network_utils`
//! - `settings/timezone_settings_helper.{h,cc}` (the helper): `timezone_settings_helper`
//! - `tether/connect_tethering_operation.{h,cc}`: `connect_tethering_operation`
//!
//! The full list of functions, with the Rust name of each, is in `PORTED.tsv`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `DataPipeProducerHandle::BeginWriteData`, `DataPipeConsumerHandle::BeginReadData`:
//!   these hand out a buffer that the caller writes to or reads from. The
//!   `MojoDataPipeSystem` trait of `chromeos-ash-s1` returns only the size of
//!   the buffer, not its address, so the buffer cannot be given out.
//! - Logging (`PA_LOG`, `LOG`, `VLOG`) in `connect_tethering_operation`: the
//!   crate has no logging. The messages are not written.
//! - The `(file)` rows for constants and types are ported as Rust items with
//!   the same names. Nothing else of those files is left out.
//!
//! ## Tests not ported
//!
//! All 35 `TEST`, `TEST_F` tests of the five unit test files are ported:
//!
//! - `auth_hub_attempt_handler_unittest.cc` (3): `update_cache_if_factor_absent`,
//!   `no_cache_update_if_factor_failed`, `update_cache_if_factor_added`. The C++
//!   test uses mock engines and an AuthParts fixture. The Rust tests use their
//!   own fakes of `AuthFactorEngine`, `Owner` and `AuthFactorStatusConsumer`.
//! - `phone_hub_ui_readiness_recorder_unittest.cc` (7): `record_message_latency`,
//!   `record_message_success`, `record_ui_ready_latency`, and the four
//!   `RecordUiReainess...` tests as `record_ui_readiness_failed_after_secure_channel_connected`,
//!   `record_ui_readiness_failed_after_cros_state_message_sent`,
//!   `record_ui_readiness_failed_after_phone_snap_shot_received` and
//!   `record_ui_readiness_disconnect_after_successful_connection`. The Rust tests
//!   read the recorded histograms through the thread-local histograms of
//!   `chromeos-ash-s8`.
//! - `keystore_service_util_unittest.cc` (6): `ecdsa_dictionary`,
//!   `rsassa_pkcs1v15_dictionary`, `rsa_oaep_dictionary`,
//!   `make_ecdsa_keystore_algorithm_sets_curve`,
//!   `make_rsassa_pkcs1v15_keystore_algorithm_sets_fields`,
//!   `make_rsa_oaep_keystore_algorithm_sets_fields`. The Rust file adds one
//!   test, `dictionary_with_wrong_types_or_unknown_name_is_rejected`.
//! - `network_utils_unittest.cc` (10): `GetAPIKey` is
//!   `get_api_key_returns_fresnel_key`; `ValidateFresnelUrlTarget` is
//!   `validate_fresnel_url_target`; the three URL tests are
//!   `request_urls_are_not_empty` and `request_urls_have_the_fresnel_paths`; the
//!   three timeout tests are `request_timeouts`; `GetMaxFresnelResponseSizeBytes`
//!   is `max_fresnel_response_size_is_positive`; `GenerateResourceRequest` is
//!   `generate_resource_request_sets_post_and_headers`.
//! - `connect_tethering_operation_unittest.cc` (9): each test is ported with its
//!   C++ name in snake case.
//!
//! The Rust crate also has tests of its own for `mojo_wait` (wait and wait-many
//! with a fake trap system), `mojo_data_pipe`, `timezone_settings_helper` and
//! `hermes_metrics_util`.
//!
//! ## Differences from the C++
//!
//! - Singletons and global state are passed in. `FeatureList` is a parameter of
//!   `metric_default_utils`. The key cache is a parameter of `get_api_key` and
//!   `generate_resource_request`. The clock and the histograms are parameters
//!   of the recorder and of `connect_tethering_operation`. `OperationFactory`
//!   replaces the static `Factory::factory_instance_`.
//! - `ConnectTetheringOperation::new` takes the histograms and the task queue.
//!   The C++ uses the global histogram and the default run loop. The
//!   constructor of the C++ takes three arguments, and the Rust one has five.
//! - Logging is not ported. The C++ `DCHECK` on the request start time is
//!   replaced by skipping the duration when the start time is missing.
//! - `chromeos-ash-s1::error_types::ErrorWrapper` has no C++ constructor
//!   overloads. `AuthenticationError` has the constructors `from_cryptohome_error`,
//!   `from_failure_reason` and `from_auth_failure`.
//! - `base::Value` has no binary type. `keystore_service_util` uses
//!   `KeystoreDict`, a map of `KeystoreDictValue`, where the blob is a `Vec<u8>`.
//! - `timezone_settings_helper` takes an `IcuTimeZone` trait, because the ICU
//!   crate has no time zone type. When the canonical ID fails, the Rust code
//!   stops in a `debug_assert` and uses an empty ID, which is the same as the
//!   C++ `DCHECK` with an empty result.
//! - `DataPipeConsumerHandle::DiscardData` is ported with the read operation of
//!   `MojoDataPipeSystem`: the discard flag is set and scratch buffers of at
//!   most 4096 bytes are passed, so one C call can take the form of several.
//! - `mojo_wait` keeps the trigger contexts in a registry keyed by a number, not
//!   in reference-counted objects that the trap handler owns. The handler
//!   receives the number through `trigger_context`. The first notification of
//!   a context is the result, as in the C++.
//! - `mojo_wait::wait_many` checks that the handle and signal arrays are long
//!   enough and returns `MOJO_LEGACY_RESULT_INVALID_ARGUMENT` otherwise. The C++
//!   indexes the arrays without a check. An empty list of handles is refused
//!   the same way; the C++ DCHECKs it and then waits on no event.
//! - `auth_hub_attempt_handler`: the state is kept in a `RefCell`. The shutdown
//!   callbacks run after the borrow ends. The consumer calls run while the
//!   borrow is held: the consumer gets the connector only during
//!   `initialize_ui`, so it cannot call back into the handler. After a
//!   successful attempt the consumer is cleared, and the status updates that
//!   follow skip the consumer call while it is cleared.
//!   The `available_factors` member of the C++ is not stored, since nothing
//!   reads it.
//! - `phone_hub_ui_readiness_recorder`: the `DUMP_WILL_BE_NOTREACHED` branch
//!   returns without recording, as the C++ does in a release build.
//! - `feature_status_provider`: the observer list is `ObserverList`, which keeps
//!   weak references, and the observers are `Rc<dyn FeatureStatusObserver>`.
//! - `hermes_metrics_util` and the other histogram names are copied from the C++.

pub mod auth_factor_status_consumer;
pub mod auth_hub_attempt_handler;
pub mod authentication_error;
pub mod connect_tethering_operation;
pub mod feature_status_provider;
pub mod hermes_metrics_util;
pub mod keystore_service_util;
pub mod metric_default_utils;
pub mod mojo_data_pipe;
pub mod mojo_wait;
pub mod network_utils;
pub mod phone_hub_ui_readiness_recorder;
pub mod timezone_settings_helper;
