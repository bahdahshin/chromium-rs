// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part 5 of Chromium's `components/password_manager/core/browser`.
//!
//! The files of this slice are:
//!
//! - `form_parsing/password_field_prediction.{h,cc}`
//! - `form_saver.h`
//! - `leak_detection/leak_detection_request_factory.{h,cc}`
//! - `password_feature_manager.h`
//! - `password_form_digest.{h,cc}`
//! - `password_form_manager_for_ui.h`
//! - `password_manager_driver.h`
//! - `password_manager_metrics_util.{h,cc}`
//! - `password_store/password_store_change.{h,cc}`
//! - `shared_preferences_delegate.h`
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `LeakDetectionRequest` (`leak_detection_request.h`) is not ported in any
//!   crate. `DefaultLeakDetectionRequestFactory` takes the request class as a
//!   type parameter, and makes `R::default()` as `CreateNetworkRequest()` does
//!   in C++.
//! - `PasswordFormMetricsRecorder` (`password_form_metrics_recorder.h`) is not
//!   ported in any crate. `PasswordFormManagerForUI` has it as an associated type.
//! - The classes that `PasswordManagerDriver` returns pointers to
//!   (`PasswordGenerationFrameHelper`, `PasswordManagerInterface`,
//!   `PasswordAutofillManager`, `autofill::PasswordManagerDelegate` and
//!   `autofill::AutofillDriver`) are in other slices. They are associated types.
//! - `ui/accessibility/ax_tree_id.h` is included by `password_manager_driver.h`,
//!   but no method of the header uses it, so it is not ported.
//! - `Suggestion` and `SuggestionType` (`components/autofill/core/browser/suggestions`)
//!   are not ported in any crate. `suggestion.rs` has the fields and the
//!   enumerators that the metrics read. The other enumerators are `Other`.
//! - The enums `features_util::PasswordAccountStorageUserState` and
//!   `PasswordAccountStorageUsageLevel` are in `features/password_manager_features_util.h`,
//!   which is in another slice. Their values are in `features_util.rs`. The
//!   functions of that header are not ported here.
//! - `ukm::builders::*` (`services/metrics/public/cpp/ukm_builders.h`) are not
//!   ported. The UKM entries that the metrics functions record are the
//!   [`password_manager_metrics_util::UkmEntry`] values.
//! - The Android-only code of `password_manager_metrics_util.{h,cc}` and of
//!   `password_manager_driver.h` is not ported: `LogSharedPrefCredentialsAccessOutcome`,
//!   `LogTouchToFillPasswordGenerationTriggerOutcome`, their two enums, and
//!   `PasswordManagerDriver::TriggerFormSubmission`.
//!
//! ## Tests not ported
//!
//! None are known. The 5 tests of `password_field_prediction_unittest.cc` and
//! the 18 tests of `password_manager_metrics_util_unittest.cc` are ported. The
//! parameterized tests of that file (`LogDuplicateCredentialsMetricsTest` and
//! `CredentialManagerMetricsTest`) run all their cases in one Rust test each.
//!
//! ## Differences from the C++
//!
//! - The histograms, the user actions and the UKM entries are kept per thread,
//!   in the stores of `password_manager_metrics_util`. The functions read them
//!   with [`password_manager_metrics_util::histograms`],
//!   [`password_manager_metrics_util::user_actions`] and
//!   [`password_manager_metrics_util::ukm_entries`]. The `max` value of
//!   `UmaHistogramEnumeration` is not recorded, because the stand-in does not check
//!   buckets.
//! - The random numbers of `LogIsPasswordProtected` and of the UKM sampling in
//!   `LeakDialogMetricsRecorder` come from `chromium_base::token::SystemRandom`,
//!   as `base::RandIntInclusive` and `base::RandDouble` do. They cannot be fixed
//!   in a test.
//! - `TimeCallback` and `TimeCallbackMediumTimes` take the closure as a generic
//!   `FnOnce`, not as a variadic `OnceCallback`. They measure with
//!   `std::time::Instant` and record milliseconds.
//! - `PasswordFieldPrediction::type` is `field_type`, because `type` is a Rust
//!   keyword. `FormSaver::Clone()` is `clone_saver()`, because `Clone` is the name
//!   of a Rust trait. `PasswordManagerDriver::GeneratedPasswordAccepted` is two
//!   methods: `generated_password_accepted` and `generated_password_accepted_for_form`.
//! - Methods that return raw pointers return `Option<&mut ...>` or `Option<&...>`.
//!   `PasswordManagerDriver::AsWeakPtr()` is an associated function that takes
//!   the `Rc` of the driver, and returns a `std::rc::Weak`.
//! - `ConvertToFormPredictions` takes the `ObsoletePrimitives` that the form and
//!   field signatures need, and a `BTreeMap` instead of `base::flat_map`. A
//!   field that has no prediction is the `CHECK` failure of C++, which is a
//!   panic here.
//! - `GetServerType` skips a prediction whose raw type value is not a known
//!   `FieldType`. The C++ code casts the value, and none of its checks accepts
//!   such a value, so the result is the same.
//! - The counts that C++ converts with `static_cast<int>` are truncated to 32
//!   bits, as C++ does.
//! - `LogIfSavedPasswordWasGenerated` takes the `ProfileMetricsService` as a
//!   reference. The C++ `CHECK` that it is not null cannot fail here.
//! - `LeakDialogType`, `UIDismissalReason` and the other enums have CamelCase
//!   variant names. Their values are the C++ values. The `NUM_*` and `*_COUNT`
//!   constants that the functions use are constants. The `kMaxValue`
//!   enumerators are not ported, except
//!   `PASSWORD_MANAGER_CREDENTIAL_REMOVAL_REASON_MAX_VALUE`, and neither is
//!   `SUBMITTED_FORM_FRAME_COUNT` nor `ACCESS_PASSWORD_COUNT`.
//! - `PasswordFormDigest` and `PasswordStoreChange` are ported in
//!   `components-password-manager-s4`. `password_form_digest.rs` and
//!   `password_store_change.rs` give their C++ constructors and members their
//!   names in this slice, and call that crate.
//! - `SuggestionType`, `Suggestion` and `features_util` hold only what this slice reads.

pub mod features_util;
pub mod form_parsing;
pub mod form_saver;
pub mod leak_detection;
pub mod password_feature_manager;
pub mod password_form_digest;
pub mod password_form_manager_for_ui;
pub mod password_manager_driver;
pub mod password_manager_metrics_util;
pub mod password_store_change;
pub mod shared_preferences_delegate;
pub mod suggestion;
