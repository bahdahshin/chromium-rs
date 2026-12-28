// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of the slice `services-on-device-model-s4`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `services/on_device_model/public/cpp/tool_validation.h` and `.cc`:
//!   [`tool_validation`].
//! - `services/on_device_model/public/cpp/tool_validation_unittest.cc`: the
//!   tests of [`tool_validation`].
//! - `services/metrics/public/cpp/delegating_ukm_recorder.h` and `.cc`:
//!   [`delegating_ukm_recorder`], which uses [`sequenced_task_runner`].
//! - `services/on_device_model/ml/constraint_factory.h` and `.cc`:
//!   [`constraint_factory`].
//! - `services/on_device_model/ml/session_accessor.h` and `.cc`:
//!   [`session_accessor`].
//!
//! ## Not ported
//!
//! - Tracing: the `perfetto::Track` arguments and the trace events of
//!   `session_accessor` are not ported.
//! - Thread and sequence checks: the `DCHECK` calls that check the sequence of
//!   a call are not ported. The C++ `SequencedTaskRunner::GetCurrentDefault()`
//!   is not available, so the caller passes its own task runner where it is
//!   needed.
//! - Mojo and skia conversions: the mojom traits of the bitmap, and the
//!   validity and the platform file of a `base::File`, are not ported. They are
//!   the [`session_accessor::MojoBoundary`] trait, which the caller implements.
//! - The llguidance library is the [`constraint_factory::LlgApi`] trait, which
//!   the caller implements. The library is not linked here.
//! - The ChromeML library is the [`session_accessor::ChromeMlSessions`] trait,
//!   which the caller implements. `ChromeML` implements it.
//! - Dawn and the `SkBitmap` types are not ported beyond the types the
//!   [`session_accessor::MojoBoundary`] trait returns.
//!
//! ## Tests not ported
//!
//! None. All 21 tests of `tool_validation_unittest.cc` are ported. The C++
//! files `constraint_factory`, `session_accessor` and `delegating_ukm_recorder`
//! have no unit tests in the slice; their tests here are new.
//!
//! ## Differences from the C++
//!
//! - The C++ process-wide `FeatureList` is an explicit value that the caller
//!   passes, and the accessor keeps a copy of it.
//! - `SequencedTaskRunner` is the [`sequenced_task_runner::SequencedTaskRunner`]
//!   trait, and single-threaded `Rc` replaces `scoped_refptr` and
//!   `base::WeakPtr`. Tasks run on the `TaskQueue`, which is not thread-safe.
//! - The `DelegatingUkmRecorder` is a thread-local instance, and a delegate is
//!   called on its own task runner when the calling sequence is different.
//! - `DLOG(FATAL)` is `debug_assert!`, and in release builds the call is
//!   ignored.
//! - `LOG(ERROR)` and `LOG(WARNING)` are written to standard error.
//! - `ConstraintFactory` creates the tokenizer on a thread. `create_constraint`
//!   and the drop of the factory wait for it; `initialize_tokenizer` does not.
//! - `ConstraintFactory` refuses tokenizer parameters whose `token_lens` is
//!   shorter than `vocab_size`, or whose `token_bytes` is shorter than the sum
//!   of `token_lens`. The C++ would read past the end of the buffer. Here no
//!   tokenizer is made, so no constraint is made either.
//! - An empty `token_lens` or `token_bytes` buffer stands for the null pointer
//!   of the C++.
//! - The `ENABLE_ON_DEVICE_CONSTRAINTS` branches are always compiled in.
//! - A `TaskQueue` is taken to run tasks on the current sequence, so a
//!   delegate of `DelegatingUkmRecorder` on it is called at once, not posted.
//! - `ChromeMLAdaptationDescriptor::model_data` is not a pointer. The default
//!   `ChromeMLModelData` stands for the null pointer of the C++.
//! - The ASR stream options use the defaults that the C++ sets explicitly
//!   (`decoder_prefill_backoff` -1, `final_decoder_prefill_backoff` -2), which
//!   are not the struct defaults.
//! - `mojo::ReportBadMessageCallback` is `Box<dyn FnOnce(&str)>`.
//! - `SessionAccessor::Canceler` destroys its cancel object in `Drop` by posting
//!   to the task runner, so `DestroyChromeMLCancel` has no separate function.

pub mod constraint_factory;
pub mod delegating_ukm_recorder;
pub mod sequenced_task_runner;
pub mod session_accessor;
pub mod tool_validation;
