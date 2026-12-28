// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of `components/optimization_guide`, `components/variations`
//! and `media/gpu`, from the slice `components-optimization-guide-s15`.
//!
//! ## State
//!
//! This crate has not been accepted, because the model fetcher and the page
//! handler are not ported, with their C++ tests, and the features controller
//! has not been compared with the C++.
//!
//! ## Files covered
//!
//! - `components/optimization_guide/core/hints/command_line_top_host_provider.{h,cc}`
//!   is [`command_line_top_host_provider`]. The C++ reads
//!   `base::CommandLine::ForCurrentProcess()`; here the command line is passed to
//!   `create_if_enabled`.
//! - `components/optimization_guide/core/model_execution/manifest_broker/asset_priorities.{h,cc}`
//!   is [`asset_priorities`]. Its functions and its unit tests are ported.
//! - `media/gpu/buffer_validation.{h,cc}` is [`buffer_validation`]. `GetFileSize`
//!   takes an `OwnedFd`, and reads the size from a duplicate of it. The duplicate
//!   shares the file offset, so the offset is at the start after a successful
//!   call, as in the C++. `VerifyGpuMemoryBufferHandle`
//!   takes the optional file size callback as `Option<&dyn Fn() -> usize>`.
//! - `components/optimization_guide/core/model_execution/model_execution_features_controller.{h,cc}`
//!   is [`model_execution_features_controller`]. Identity manager events are
//!   forwarded by the host to `on_primary_account_changed` and
//!   `on_extended_account_info_updated`, in place of the C++ `ScopedObservation`.
//! - `components/variations/synthetic_trial_registry.{h,cc}` is
//!   [`synthetic_trial_registry`]. Its dependency
//!   `synthetic_trials_active_group_id_provider.{h,cc}` is
//!   [`synthetic_trials_active_group_id_provider`].
//! - `media/gpu/vp8_decoder.{h,cc}` is [`vp8_decoder`]. The accelerator is the
//!   `Vp8Accelerator` trait. The decoder fills a picture through `Rc::get_mut`,
//!   because the accelerator must not keep a second reference to it.
//!
//! ## Not ported
//!
//! - `components/optimization_guide/core/delivery/prediction_model_fetcher_impl.{h,cc}`:
//!   not ported yet. It needs a URL loader trait, the `GetModelsRequest` and
//!   `GetModelsResponse` protos, the UMA histograms, and the variations header
//!   helper. Its unit test file `prediction_model_fetcher_impl_unittest.cc` is
//!   not ported either.
//! - `ModelExecutionFeaturesController::StartObservingAccountChanges` in
//!   `model_execution_features_controller.cc` has no Rust method. The host
//!   forwards identity manager events, so that C++ observer setup is not ported.
//! - `components/optimization_guide/optimization_guide_internals/webui/optimization_guide_internals_page_handler_impl.{h,cc}`:
//!   not ported yet. It needs the mojom `Page` and the `OptimizationGuideLogger`
//!   observer. Its unit test file is not ported either.
//!
//! ## Tests not ported
//!
//! - `asset_priorities_unittest.cc`: all 3 tests are ported in
//!   `asset_priorities::tests`. `ManifestBuilder` is the port in
//!   `components-optimization-guide-s10`, and the local state is a real
//!   `PrefService` on an in-memory store. It holds the two preferences that the
//!   usage tracker reads, registered the way `register_local_state_prefs`
//!   registers them (the `PrefRegistrySimple` keeps its registry private).
//! - `command_line_top_host_provider_unittest.cc`: all 5 tests are ported.
//! - `buffer_validation_unittest.cc`: all 7 tests are ported. They open
//!   `/dev/zero` as the plane descriptor.
//! - `model_execution_features_controller_unittest.cc`: all 15 tests are ported
//!   in `model_execution_features_controller/tests.rs`.
//! - `synthetic_trial_registry_unittest.cc`: all 10 tests are ported in
//!   `synthetic_trial_registry/tests.rs`. The fixture's
//!   `InitCrashKeys`/`ClearCrashKeysInstanceForTesting` calls are not ported:
//!   the crash keys are not in this slice, and no test reads them.
//! - `vp8_decoder_unittest.cc`: not ported. Its 9 tests are
//!   `DecodeSingleFrame`, `FailCreatePicture`, `DecodeCorruptFrame`,
//!   `DecodeIAndPFrames`, `DecodeIandMultiplePFrames`,
//!   `DecodeMultipleIAndPFrames`, `HaveSkippedFrames`,
//!   `HaveSkippedFramesAtMaxNumOfSizeChangeFailures` and
//!   `RecoverFromSkippedFrames`. Each reads its stream with `GetTestDataFilePath`
//!   from the fixtures `vp8-I-frame-320x240`, `vp8-P-frame-320x240` or
//!   `vp8-corrupt-I-frame`. Those files, and any `media/test/data` directory, are
//!   not in the source tree, so the tests cannot run.
//! - `prediction_model_fetcher_impl_unittest.cc` and
//!   `optimization_guide_internals_page_handler_impl_unittest.cc`: not ported yet.
//!
//! ## Differences from the C++
//!
//! - `CommandLineTopHostProvider` hosts are `Vec<u8>`, as the C++ strings are.
//!   The split at commas trims ASCII whitespace with
//!   `chromium_base::strings::trim_ascii_whitespace`, as `TRIM_WHITESPACE` does.
//! - `AssetPriorities::from_manifest` takes the manifest and the usage tracker as
//!   references.
//! - The model execution controller has no global state. Its `FeatureList`,
//!   `Histograms` and command line are passed in, and the `PrefService` is shared
//!   through `Rc`.
//! - The synthetic trial registry takes a `Clock` for the start times of the
//!   groups, in place of `base::TimeTicks::Now()`. Its observers are held as
//!   `Weak` references, so a dropped observer is skipped.
//! - `CanUseModelExecutionFeaturesFromAccountInfo` takes the capability value
//!   instead of the `AccountInfo`.
//! - For a use case without required assets, the Rust raises nothing, because it
//!   treats the missing set as empty.

pub mod asset_priorities;
pub mod buffer_validation;
pub mod command_line_top_host_provider;
pub mod model_execution_features_controller;
pub mod synthetic_trial_registry;
pub mod synthetic_trials_active_group_id_provider;
pub mod vp8_decoder;
