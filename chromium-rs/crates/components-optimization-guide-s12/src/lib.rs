// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files of Chromium's `components/optimization_guide/core`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/optimization_guide/core/delivery/prediction_model_component_configs.h`
//!   and `.cc`: [`prediction_model_component_configs`]. Its unit tests,
//!   `prediction_model_component_configs_unittest.cc`, are ported in
//!   [`prediction_model_component_configs::tests`].
//! - `components/optimization_guide/core/model_execution/substitution.h` and
//!   `.cc`: [`substitution`].
//! - `components/optimization_guide/core/model_execution/on_device_context.h`
//!   and `.cc`: [`on_device_context`].
//! - `components/optimization_guide/core/model_execution/on_device_execution.h`
//!   and `.cc`: [`on_device_execution`].
//! - `components/optimization_guide/core/model_execution/session_impl.h` and
//!   `.cc`: [`session_impl`].
//!
//! ## Not ported
//!
//! - `DumpWithoutCrashing()` of `base::debug`: it only reports an unexpected
//!   condition to crash reporting. The Rust code gives the same result without
//!   the report.
//! - The `DVLOG` messages, which are logging.
//!
//! ## Tests not ported
//!
//! - `components/optimization_guide/core/model_execution/session_impl_unittest.cc`:
//!   all 55 `TEST_F`s have a Rust test of the same name, in
//!   [`session_impl::tests`] and [`session_impl::tests::ported`]. Their fixture is [`session_impl::tests::fixture`]. It replaces the
//!   broker (`ModelBrokerState::StartSession`, `FakeManifestBroker`,
//!   `ScenarioBuilder`) with a client that starts the sessions of a fake
//!   on-device service, which follows
//!   `services/on_device_model/public/cpp/test_support/fake_service` for the
//!   behaviour the tests read. Crashing the fixture's launcher closes the pipes
//!   of its sessions.
//!   The two tests `ExecutionDisconnectInvalidConstraint` and
//!   `ExecutionDisconnectContextWindowExceeded` give their disconnect reason to
//!   the pending execution directly, through
//!   [`on_device_execution::OnDeviceExecution::on_responder_disconnect`]. The
//!   mojo binding of `chromium-mojom` carries no disconnect reason, so the fake
//!   service cannot send it through the responder pipe. The branch that the
//!   reason selects is the one that the C++ `OnResponderDisconnect()` takes.
//! - `components/optimization_guide/core/model_execution/substitution_unittest.cc`:
//!   all 24 `TEST_F`s are ported in [`substitution::tests`]. The messages of the
//!   feature configs (`compose`, `history_answer`, `prompt_api` and
//!   `example_for_testing`) are stood in for by [`substitution::fake_proto`] (test
//!   only), which has their field numbers and types for the fields that the tests
//!   use. The test `proto_field_of_the_test_message` is a test of this crate, not
//!   a port of a C++ test. It reads the field of the `base::test::TestMessage`.
//!   Every string literal of the C++ tests appears in [`substitution::tests`].
//!
//! The tests of this crate that are not C++ tests: `owner_dropped_in_completion_callback`
//! and `owner_dropped_in_cancel_callback` in [`session_impl::tests::ported`]. They
//! drop the session inside the callback of `ExecuteModel()`, on the completion and
//! the cancel path. `execute_model_in_callback_keeps_the_new_execution` in the same
//! module starts a second execution inside the callback of the first one.
//!
//! ## Differences from the C++
//!
//! - [`on_device_context::OnDeviceOptions`] has three fields that C++ does not:
//!   the task queue that the mojo pipes run on, the histograms, and the function
//!   that makes the mojom form of a bitmap.
//! - In `OnDeviceContext::SetInput`, the input is built by the adapter's
//!   `construct_input_string` with the request type and the view of the request.
//!   With no adapter, the request is rejected with `InvalidRequest`.
//! - Two bitmaps of an input match when their pixels are equal. The mojom bitmap
//!   has no shared pixel reference to compare.
//! - The C++ code reads the global `base::FeatureList`. Here the caller passes
//!   the [`chromium_base::feature::FeatureList`] to read.
//! - `GetPredictionModelTargets()` returns the targets in the order of the
//!   table of configurations, as in C++.
//! - [`substitution::create_substitutions`] takes a function that makes the
//!   mojom form of a bitmap. C++ does this through the `SkBitmap` typemap, which
//!   has no port in the tree.
//! - The audio of a multimodal message is
//!   [`services_on_device_model_s1::chrome_ml_audio_buffer::AudioBuffer`].
//! - The control tokens are the mojom `Token`, which has the same values as
//!   `ml::Token`.
//! - In an audio piece, `AudioData::channel_count` holds the sample rate of the
//!   buffer, and `AudioData::sample_rate` holds its channel count.
//! - [`substitution::SubstitutionResult::to_string_for_display`] is
//!   `SubstitutionResult::ToString()`.
//! - An input piece of the unknown type panics, as the C++ `NOTREACHED()` ends
//!   the process.
//! - `OnDeviceContext::get_or_create_session` returns `()`. The C++
//!   `GetOrCreateSession()` returns `mojo::Remote<Session>&`. The Rust version
//!   keeps the session in the context and does not return a handle to it. The
//!   session is reached through the context's own methods.
//! - [`on_device_execution::OnDeviceExecution`] and [`session_impl::SessionImpl`]
//!   are generic over the request type `M`, since the request is read through
//!   the generic [`components_optimization_guide_s2::multimodal_message`] types.
//! - `SessionImpl` has the methods of `OnDeviceSession` as inherent methods. The
//!   trait of `components-optimization-guide-s3` cannot be implemented here: its
//!   `MultimodalMessage` and `MultimodalMessageReadView` are marker traits with no
//!   methods, so a request could not be read through `dyn`.
//! - The `StreamingResponder` disconnect of `chromium-mojom` carries no custom
//!   reason. The Rust version reports `GenerateError::kUnknown`, which is what C++
//!   reports for a disconnect without a reason. The reason is passed in when the
//!   binding gives one.
//! - `mojo::ReportBadMessage()` is not in `chromium-mojom`. The Rust version
//!   closes the responder pipe, as the bad message does in C++.
//! - The callbacks that C++ wraps with `WrapCallbackWithDefaultInvokeIfNotRun` run
//!   when they are dropped unrun, with their default value. The callback of
//!   `SetInput()` is posted to the task queue of the session, as
//!   `BindPostTaskToCurrentDefault()` does. A session without options runs it
//!   where it is called. The other callbacks are not posted to the current task.
//! - The execution id is a random version 4 UUID from `chromium_base::token::Random`,
//!   not `base::Uuid`.
//! - The second `SessionImpl` constructor, and `Clone()`, make a session with its
//!   own histograms, which C++ records in the global UMA. The clones of one session
//!   share its histograms.
//! - The timer of the session is [`session_impl`]'s system clock, not
//!   `base::TimeTicks::Now()`.
//! - `SessionImpl::get_on_device_feature_metadata` returns `None` without
//!   an adapter.
//! - The feature names in logs are the Debug names of the mojom enum, not
//!   `base::ToString()`.
//! - `OnDeviceExecution` passes the adapter's `ParseResponse` only the type name
//!   of the request, since the adapter trait of `components-optimization-guide-s9`
//!   takes no other part of the request. C++ passes the whole `MultimodalMessage`.
//! - When the caller drops the session inside the callback of `ExecuteModel()`,
//!   the execution is released after the callback returns, as `Cleanup()` does.
//!   C++ releases the execution's members, and records its telemetry, during the
//!   destructor of the owner, which runs inside the callback. The cleanup
//!   callback finds the session gone and does nothing. If the callback starts a
//!   new execution on the session, the cleanup of the first execution leaves the
//!   new one in place, since it is no longer the pending execution.
//! - The output string of a logged response is `String::from_utf8_lossy` of the
//!   streamed text. The text of each chunk is UTF-8, so nothing is replaced.

pub mod on_device_context;
pub mod on_device_execution;
pub mod prediction_model_component_configs;
pub mod session_impl;
pub mod substitution;
