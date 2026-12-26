// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/segmentation_platform`:
//! the public types and configuration, the metadata writer, and the default
//! models of the embedder.
//!
//! The module of a file is its path under `components/segmentation_platform`,
//! so `public/types/processed_value.h` is `public::types::processed_value`.
//!
//! ## C++ files covered
//!
//! - `public/types/processed_value.h` and `.cc`
//! - `internal/database/ukm_types.h` and `.cc`
//! - `internal/database/database_maintenance.h`
//! - `internal/metadata/metadata_writer.h` and `.cc`
//! - `public/constants.h` and `.cc`
//! - `public/input_delegate.h` and `.cc`
//! - `public/model_provider.h` and `.cc`
//! - `public/trigger.h`
//! - `public/config.h` and `.cc`
//! - `embedder/default_model/chrome_user_engagement.h` and `.cc`
//! - `embedder/default_model/optimization_target_segmentation_dummy.h` and `.cc`
//! - `embedder/home_modules/tips_manager/constants.h` and `.cc`
//!
//! ## Not ported
//!
//! - `base::HashMetricName` (`base/metrics/metrics_hashes.h`). No crate has it,
//!   and it needs MD5. The metadata writer takes it as a [`MetricNameHasher`]
//!   that the caller supplies.
//! - `processing::FeatureProcessorState` (the query processor). The input
//!   delegates take it as the trait [`FeatureProcessorState`](public::input_delegate::FeatureProcessorState).
//! - `base::SequencedTaskRunner::GetCurrentDefault()`. The callbacks that run
//!   later are posted to a [`TaskQueue`](chromium_base::task::TaskQueue) that
//!   the caller passes.
//! - `DefaultModelTestBase` (`embedder/default_model/default_model_test_base.h`):
//!   the test helper is not in this slice. Its checks are written out in the
//!   tests of each model.
//! - The Android, Java and proto-generation annotations of the headers.
//!
//! ## Tests not ported
//!
//! All C++ unit tests of the slice are ported, with the same inputs and
//! expected values. Their checks are written out in each Rust test, because
//! `DefaultModelTestBase` (`embedder/default_model/default_model_test_base.h`)
//! is not in this slice. Two checks of that base are not ported, because the
//! file that they need, `internal/metadata/metadata_utils.h`, is not in this
//! slice and no crate has it:
//!
//! - `ExpectInitAndFetchModel` checks that
//!   `metadata_utils::ValidateMetadataAndFeatures` gives
//!   `kValidationSuccess`. The Rust tests check the fields that the model sets
//!   instead, but not the validation.
//! - `ExpectClassifierResults` runs `metadata_utils::CreatePredictionResult`
//!   and `PostProcessor::GetClassifierResults`. The Rust tests look up the bin
//!   label of the binned classifier for each rank instead, which gives the
//!   same labels for these tests.
//!
//! - `chrome_user_engagement_unittest.cc`: the two checks above.
//! - `optimization_target_segmentation_dummy_unittest.cc`: the first check
//!   above. The execution test has no classifier check.
//!
//! ## Differences from the C++
//!
//! - `MetadataWriter` functions that return a pointer to the new message
//!   return nothing. The message is written to the metadata at once.
//! - `DefaultValue`, `UMAFeature` and the other feature descriptions take
//!   `&'static` slices where C++ takes pointers and sizes.
//! - Strings in `ProcessedValue` and in the tips names: the first is UTF-8
//!   (`base::Value` strings are), the second is bytes.
//! - `ProcessedValue::operator==` for two `Url` values with no URL: they
//!   are not equal here. A copy of a `Url` value with no URL has no URL.
//! - `MetadataWriter::SetDefaultSegmentationMetadataConfig` takes both day
//!   counts: Rust has no default arguments, so the caller passes 7 and 28 for
//!   the C++ defaults.
//! - `Config::AddSegmentId` for a segment that exists already: the C++ DCHECK
//!   is a `debug_assert!`, and the existing segment is kept, as `std::map`
//!   insert does.
//! - `InputDelegateHolder::SetDelegate` replaces a delegate of the same policy,
//!   as C++ does, after a `debug_assert!` that there is none.
//! - `TipIdentifierForName` compares bytes, as it takes a `std::string_view`.

pub mod embedder;
pub mod internal;
pub mod public;
