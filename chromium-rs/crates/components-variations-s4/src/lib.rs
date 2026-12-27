// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of `components/variations` and of the other C++ files
//! of this slice.
//!
//! ## State
//!
//! This crate has not been accepted, because the processor of the variations
//! seed and its C++ tests are not ported.
//!
//! ## Ported
//!
//! - `components/variations/variations_layers.h` and `.cc`: complete, with
//!   the 26 TEST_F of `variations_layers_unittest.cc` ported as `#[test]` in
//!   [`variations_layers`].
//! - `components/segmentation_platform/internal/execution/processing/feature_processor_state.h`
//!   and `.cc`: complete, in [`feature_processor_state`]. The C++ has no unit
//!   test file for it in this slice; its `#[test]` functions are written for
//!   this port.
//! - `components/safe_browsing/core/browser/db/hash_prefix_list.h` and `.cc`:
//!   complete, in [`hash_prefix_list`], with all TEST of
//!   `hash_prefix_list_unittest.cc` ported as `#[test]`.
//! - `components/safe_browsing/core/browser/db/sb_update_protocol_manager.h`
//!   and `.cc`: complete, in [`sb_update_protocol_manager`]. The C++ has no unit
//!   test file for it in this slice; the Rust tests are written for this port.
//! - `components/variations/field_trial_internals_utils.h` and `.cc`: complete,
//!   in [`field_trial_internals_utils`], with the field trial state strings in
//!   [`field_trial`]. The 14 TEST_F of `field_trial_internals_utils_unittest.cc`
//!   are ported as `#[test]`, with an in-memory user pref store in the tests.
//!
//! ## Not ported
//!
//! These C++ files have no Rust code in this crate yet:
//!
//! - `components/variations/variations_seed_processor.h` and `.cc`. The
//!   processor is large and depends on the study filtering of
//!   `components-variations-s3`, which is ported, and on the
//!   `base::FieldTrialList` emulation of [`field_trial`].
//! - `components/segmentation_platform/internal/execution/processing/feature_list_query_processor.h`:
//!   only its `DataType` enum and the callback type are in
//!   [`feature_list_query_processor`]. The rest of the header is not ported.
//!
//! ## Tests not ported
//!
//! - `components/variations/variations_layers_unittest.cc`: all ported.
//! - `components/variations/field_trial_internals_utils_unittest.cc`: all 14
//!   TEST_F ported.
//! - `components/variations/variations_seed_processor_unittest.cc`: not
//!   ported, because `variations_seed_processor` is not ported.
//! - `components/safe_browsing/core/browser/db/hash_prefix_list_unittest.cc`:
//!   all ported.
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
//! - `HashPrefixList::clear` called from another sequence takes the file out
//!   at once, so the view is empty before the release task runs. The C++ keeps
//!   the file until that task runs. The release is still done on the task
//!   runner.
//! - `SBUpdateProtocolManager`: the pure virtual methods of the C++ are
//!   `UpdateProtocolHooks`, `OneShotTimer` and `SimpleURLLoader` traits, and the
//!   clock is a `Clock` argument.
//! - `FieldTrialList` is a value that the caller owns, not a process global.
//!   Trials are created with their forced group only, and the random draw of
//!   `FieldTrial` is not made. The string form is the C++ one.
//! - `ForceTrialsAtStartup` and `SetTemporaryTrialOverrides` take the
//!   `Clock` and the `TaskQueue` for the eager commit of the prefs.
//! - `GetStudiesAvailableToForce` takes the Chromium version as an argument,
//!   since there is no `version_info` crate. A version that is not valid gives
//!   no studies, as the C++ does.
//! - `RefreshAndGetFieldTrialOverrides` returns the overrides and the restart
//!   flag as a pair, not through an out parameter.
//! - `RegisterFieldTrialInternalsPrefs` registers on a `PrefRegistrySimple`,
//!   which cannot be shared with a `PrefService`. The tests register the same
//!   three prefs on the `PrefRegistry` of their service instead: a string with
//!   the default "", a time of 0 stored as microseconds, and an integer 0. The
//!   function itself is not called by the tests.

pub mod feature_list_query_processor;
pub mod feature_processor_state;
pub mod field_trial;
pub mod field_trial_internals_utils;
pub mod hash_prefix_list;
pub mod sb_update_protocol_manager;
pub mod variations_layers;
