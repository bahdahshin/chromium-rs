// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of `components/variations` and of the other C++ files
//! of this slice.
//!
//! ## State
//!
//! This crate has not been accepted, because ten of its twelve files, among
//! them the processor of the variations seed, are not ported.
//!
//! ## Ported
//!
//! - `components/variations/variations_layers.h` and `.cc`: complete, with
//!   the 26 TEST_F of `variations_layers_unittest.cc` ported as `#[test]` in
//!   [`variations_layers`].
//!
//! ## Not ported
//!
//! The slice is not finished. These C++ files have no Rust code in this crate
//! yet:
//!
//! - `components/variations/field_trial_internals_utils.h` and `.cc`. They need
//!   the `PrefService` time and integer preferences and the field trial state
//!   string functions, which are not in a crate yet.
//! - `components/variations/variations_seed_processor.h` and `.cc`.
//! - `components/segmentation_platform/internal/execution/processing/feature_processor_state.h`
//!   and `.cc`. The header includes `feature_list_query_processor.h`, which no
//!   crate has. The weak pointer of the class has no Rust equivalent yet.
//! - `components/safe_browsing/core/browser/db/hash_prefix_list.h` and `.cc`.
//!   They need `hash_prefix_container` (components-safe-browsing-s6) and a
//!   memory-mapped file trait.
//! - `components/safe_browsing/core/browser/db/sb_update_protocol_manager.h`
//!   and `.cc`. They need the network URL loader.
//!
//! ## Tests not ported
//!
//! - `components/variations/variations_layers_unittest.cc`: all ported.
//! - `components/variations/field_trial_internals_utils_unittest.cc`: not ported,
//!   because its file is not ported.
//! - `components/variations/variations_seed_processor_unittest.cc`: not ported,
//!   because its file is not ported.
//! - `components/safe_browsing/core/browser/db/hash_prefix_list_unittest.cc`: not
//!   ported, because its file is not ported.
//!
//! ## Differences from the C++
//!
//! - `VariationsLayers::new` takes the `Histograms` that record
//!   `Variations.InvalidLayerReason`, which the C++ records directly.
//! - The C++ enum values use Rust names: `InvalidLayerReason::InvalidId` for
//!   `kInvalidId`, and so on. The values are the same.
//! - `base::FieldTrial::EntropyProvider::GetPseudorandomValue` is
//!   `variations_layers::get_pseudorandom_value`. The `EntropyProvider` trait of
//!   `components-variations-s1` has only `get_entropy_for_trial`.
//! - `SelectEntropyProviderForStudy` returns `None` for a study without a
//!   `ProcessedStudy::study()`, so the study is dropped.
//! - `ConstructLayer`: a zero range, or a slot count that does not divide it,
//!   leaves the layer inactive.
//! - The C++ `FakeEntropyProviders` records the accessor that was called. The
//!   Rust tests check the provider that is returned, by address. When there is
//!   no high entropy value, the default and the low entropy provider are the
//!   same object.
//! - The tests use the SHA-1 of `crypto-s1`'s reference module, as
//!   `components-sync-s7` does. HMAC and MD5 panic, because the entropy
//!   providers do not call them.
//! - Some tests check the slot provider that the constructor selects with
//!   `select_entropy_provider_for_slot`, which the Rust tests call directly.
//!   The constructor does not expose the choice, so this part of the check is
//!   not made through the constructor. The C++ check that no layer selects a
//!   provider when there are no layers is not repeated.

pub mod variations_layers;
