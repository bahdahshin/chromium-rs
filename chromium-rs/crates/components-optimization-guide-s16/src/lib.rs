// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these C++ files:
//!
//! - `components/optimization_guide/core/inference/tflite_model_executor.h`
//! - `components/optimization_guide/core/model_execution/json_response_parser.{h,cc}`
//! - `components/optimization_guide/core/model_execution/manifest_broker/manifest_validation.{h,cc}`
//! - `components/optimization_guide/core/model_execution/private_ai_utils.{h,cc}`
//! - `components/optimization_guide/core/model_quality/model_execution_logging_wrappers.h`
//! - `components/optimization_guide/core/noisy_metrics_recorder.{h,cc}`
//! - `components/trusted_vault/download_keys_response_handler.{h,cc}`
//! - `components/trusted_vault/vault_service_client_impl.{h,cc}`
//!
//! Modules: [`tflite_model_executor`], [`json_response_parser`],
//! [`manifest_validation`], [`private_ai_utils`],
//! [`model_execution_logging_wrappers`], [`noisy_metrics_recorder`],
//! [`download_keys_response_handler`] and [`vault_service_client_impl`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - None of the functions of `tflite_model_executor.h` is missing. The
//!   `TaskQueue` has no priority, so `get_model_loading_task_priority` only
//!   reports the C++ value and does not change the queue.
//! - The `ConvertToAnyWrappedProto` function of
//!   `on_device_model_execution_proto_descriptors.h` is not in the source tree
//!   that was ported from. [`json_response_parser::AnyWrappedProtoConverter`]
//!   is the trait that takes its place.
//! - The mojo transport of `ManifestValidator`. The [`manifest_validation`]
//!   host trait stands in for the access controller, the model broker and the
//!   session pipe.
//! - The `PendingSharedURLLoaderFactory` of `VaultServiceClientImpl`. The
//!   constructor takes a [`vault_service_client_impl::CreateUrlLoaderFactory`]
//!   closure instead.
//!
//! ## Tests not ported
//!
//! `components/optimization_guide/core/inference/tflite_model_executor_unittest.cc`
//! has 17 tests. Twelve of them are ported, under the C++ names in snake case, and
//! they run against the fake backend in `tflite_model_executor`:
//! `execute_returns_immediately_if_no_model_loaded`,
//! `batch_execute_returns_immediately_if_no_model_loaded`,
//! `batch_execution_sync_no_model_loaded`, `update_model_file_with_preloading`,
//! `load_and_update_and_unload_model`, `null_model_update`,
//! `model_execution_on_loading_thread`, `preload_on_loading_thread`,
//! `build_failure_on_loading_thread` and `destroy_handler_with_in_flight_loading`.
//! The last four are the `TFLiteModelExecutorLoadingThreadTest` cases, each run
//! for both values of `kBuildTFLiteModelExecutionTaskOnLoadingThread`. The
//! `CancelledTFLiteModelExecutorTest` cases `RunsTooLong` and `BatchRunsTooLong`
//! are ported as `runs_too_long` and `batch_runs_too_long` in `tflite_model_executor`.
//! Their model is a fake that runs until the watchdog cancels it, and the timer
//! runs on the queue that the test gives through
//! [`tflite_model_executor::TfliteBackend::watchdog_task_queue`]. The C++ tests
//! use real time for the 10 ms timeout; here the fake model advances that queue's
//! clock by 1 ms per step.
//!
//! The `ExecuteReturnsImmediatelyIfNoModelLoaded` and
//! `BatchExecuteReturnsImmediatelyIfNoModelLoaded` inputs are scalars here, since
//! the executor is generic over its input type. The model is never run, so the
//! values do not matter. The C++ `TaskExecutionLatency` checks are not in these
//! tests. That histogram is recorded by `model_handler.h`, which is ported in
//! `components-optimization-guide-s14`; its handler tests check it there.
//!
//! Not ported, with the reason:
//!
//! - `ExecuteWithLoadedModel`, `BatchExecuteWithLoadedModel`,
//!   `BatchExecutionSyncWithLoadedModel`, `ExecuteTwiceWithLoadedModel` and
//!   `DoNotUnloadAfterExecution` run `simple_test.tflite`, which is not in the
//!   source tree. Some check the values of the output, with numbers that only
//!   that model computes. The others check that an output exists, through the
//!   model handler, which is not in this crate.
//!
//! `components/optimization_guide/core/model_execution/manifest_broker/manifest_validation_unittest.cc`
//! has 12 tests. All 12 are ported in `manifest_validation::scenario_tests`, under
//! the C++ names in snake case, for example `model_validation_succeeds`. The C++
//! fixture runs the validator inside the manifest broker state, the asset manager,
//! the model client and the service process. Those classes are not in this crate,
//! so the tests run against a fake browser. It keeps the parts that the validator
//! relies on: the access controller's local state, the model install gated by the
//! free disk space, a real `ModelClient` for the validator's weak pointer, the
//! validation session with its answers and crash, and a mock clock.
//! `ManifestValidationHost` is the trait of the calls that the validator makes on
//! the browser. The fake's access controller follows the rules of
//! `OnDeviceModelAccessController` for these calls. Those rules are not shared
//! with the crate `components-optimization-guide-s3`, so they are a copy.
//!
//! The other C++ tests are ported with the same names in snake case, with the
//! same inputs and expected values:
//!
//! - `json_response_parser_unittest.cc` `JsonResponseParserTest.Parse` is
//!   `json_response_parser::tests::parses_compose_output`.
//! - `model_execution_logging_wrappers_unittest.cc` has 3 tests. They are
//!   `wraps_request_and_fills_proto`, `wraps_error_into_error_enum` and
//!   `passes_custom_service_type`.
//! - `noisy_metrics_recorder_unittest.cc` has 5 tests. They are
//!   `basics_no_noise`, `random_noise`, `all_0s`, `all_1s` and `alternate_bits`.
//! - `download_keys_response_handler_unittest.cc` has 25 tests, named
//!   `should_*` and `should_reject_*` in the module.
//! - `vault_service_client_impl_unittest.cc` has 6 tests, named
//!   `should_update_vault_and_handle_success` and the others in the module.
//!
//! ## Differences from the C++
//!
//! - Feature flags are read from a `FeatureList` that is passed in, not from
//!   the global feature list.
//! - `DCHECK` is `debug_assert!`. `CHECK` is `assert!` or `expect`, and it is
//!   documented under `# Panics`. A `NOTREACHED` panics.
//! - Threads: a [`chromium_base::task::TaskQueue`] is single-threaded. The
//!   TFLite executor posts its file loading to the loading queue and its reply
//!   to the reply queue. Its state is shared through `Rc` and `Weak`, so the
//!   callbacks cannot outlive the executor.
//! - Histograms go to a [`chromium_base::metrics::Histograms`] that is passed
//!   in. `base::ElapsedThreadTimer` (CPU time) is replaced by the elapsed time
//!   on the execution queue, so `ExecutionThreadTime` records wall time.
//! - `TfliteBackend::watchdog_task_queue` is an addition with a default body.
//!   It is not in the C++. The default makes a new queue, as the C++ does, and
//!   the cancel tests use it to run the watchdog on the calling thread.
//! - `ManifestValidator` releases its validator after the completion callback
//!   through a task posted to the host, not inside the callback, because the
//!   callback can run while the validator is still executing. If the callback
//!   runs before the validator is stored, the validator is kept until the next
//!   validation, as the C++ `validator_` is.
//! - `DownloadKeysResponseHandler` reads no global state. `private_ai_utils`
//!   takes its feature list as a parameter. Its variation IDs come from the
//!   `VariationsIdsProvider` instance, and it gives none when no instance
//!   exists.
//! - The SecureBox crypto of `DownloadKeysResponseHandler` is the
//!   `SecureBoxCrypto` trait. Tests use `test_support::FakeSecureBoxCrypto`,
//!   which is not real cryptography. It only checks the wiring of the
//!   handler. It must not be used outside tests.
//! - `ProcessedResponse` and `DownloadKeysResponseHandler` use `Result`
//!   and `Option` where the C++ uses a `CHECK`. An out-of-range known-key index
//!   counts as a mismatch.
//! - `ListVaultsRequest` keeps its state in `Rc<RefCell<_>>`, and dropping it
//!   cancels the request, as the C++ destructor does.
//!
pub mod download_keys_response_handler;
pub mod json_response_parser;
pub mod manifest_validation;
pub mod model_execution_logging_wrappers;
pub mod noisy_metrics_recorder;
pub mod private_ai_utils;
pub mod tflite_model_executor;
pub mod vault_service_client_impl;

#[cfg(test)]
mod test_support;
