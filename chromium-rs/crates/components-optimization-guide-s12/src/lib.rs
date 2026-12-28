// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files of Chromium's `components/optimization_guide/core`.
//!
//! ## State
//!
//! This crate has not been accepted, because the on-device execution and the
//! session class are not ported, with 55 of their C++ tests.
//!
//! ## C++ files covered
//!
//! - `components/optimization_guide/core/delivery/prediction_model_component_configs.h`
//!   and `.cc`: [`prediction_model_component_configs`].
//! - `components/optimization_guide/core/model_execution/substitution.h` and
//!   `.cc`: [`substitution`].
//! - `components/optimization_guide/core/model_execution/on_device_context.h`
//!   and `.cc`: [`on_device_context`].
//!
//! ## Not ported
//!
//! - `components/optimization_guide/core/model_execution/on_device_execution.h`
//!   and `.cc`: not ported yet.
//! - `components/optimization_guide/core/model_execution/session_impl.h` and
//!   `.cc`: not ported yet.
//! - `DumpWithoutCrashing()` of `base::debug`: it only reports an unexpected
//!   condition to crash reporting. The Rust code gives the same result without
//!   the report.
//! - The `DVLOG` messages, which are logging.
//!
//! ## Tests not ported
//!
//! - `components/optimization_guide/core/delivery/prediction_model_component_configs_unittest.cc`:
//!   all of its `TEST_F`s, as the tests of
//!   [`prediction_model_component_configs::tests`].
//! - `components/optimization_guide/core/model_execution/substitution_unittest.cc`:
//!   all of its `TEST_F`s are ported in `substitution::tests`, with the same
//!   inputs and expected values. The messages of the feature configs (`compose`,
//!   `history_answer`, `prompt_api` and `example_for_testing`) are stood in for by
//!   `substitution::fake_proto` (test only), which has their field numbers and types for
//!   the fields that the tests use. The test `proto_field_of_the_test_message`
//!   is a test of this crate, not a port of a C++ test. It reads the field
//!   of the `base::test::TestMessage`.
//! - `components/optimization_guide/core/model_execution/session_impl_unittest.cc`:
//!   not ported yet, with `session_impl`.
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

pub mod on_device_context;
pub mod prediction_model_component_configs;
pub mod substitution;
