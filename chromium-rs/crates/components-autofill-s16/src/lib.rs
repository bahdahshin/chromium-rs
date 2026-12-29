// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's payments requests, the Autofill mojom
//! traits, the password manager metrics recorder, and the omnibox zero suggest
//! cache interface and fallback prompts.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported
//!
//! - `components/autofill/core/browser/payments/payments_requests/get_unmask_details_request.{h,cc}`
//! - `components/autofill/core/browser/payments/payments_requests/opt_change_request.{h,cc}`
//! - `components/autofill/core/common/mojom/autofill_types_mojom_traits.{h,cc}`
//! - `components/password_manager/core/browser/password_manager_metrics_recorder.{h,cc}`
//! - `components/omnibox/browser/suggest_inventory_fallback_prompts.h`
//! - `components/omnibox/common/zero_suggest_cache_service_interface.{h,cc}`
//!
//! ## Not ported
//!
//! - The `DVLOG` lines of the payments requests. They only log.
//! - The move constructor and move assignment of `PasswordManagerMetricsRecorder`.
//!   They are defaulted in C++. In Rust a move leaves nothing behind, so the
//!   moved-from state of C++ (a null builder) does not exist here.
//! - The `base::i18n::LanguageTag` class. The `LanguageTag` of
//!   `components-autofill-s12` keeps the tag string only, and this crate uses it.
//! - The text of the grit string ids of `suggest_inventory_fallback_prompts.h`.
//!   The text lookup belongs to the caller.
//!
//! ## Tests not ported
//!
//! None. Every `TEST` and `TEST_F` of
//! `autofill_types_mojom_traits_unittest.cc` and
//! `password_manager_metrics_recorder_unittest.cc` is ported, under the same
//! name in snake case.
//!
//! The fixtures of the mojom tests are local copies of the helpers of
//! `autofill_test_util.cc` and `autofill_form_test_util.h` that the tests use.
//! The C++ `EXPECT_CHECK_DEATH` is `#[should_panic]`, with the message of the
//! `CHECK` as the expected text.
//!
//! ## Differences from the C++
//!
//! - The C++ `BuildChromeUserContext` reads the major version of the build.
//!   No crate ports `version_info::GetMajorVersionNumberAsInt`:
//!   `components/version_info/version_info.h` has only its header in a crate,
//!   with no code. So each payments request takes the version as the
//!   `chrome_major_version` constructor argument.
//! - In `GetUnmaskDetailsRequest::ParseResponse`, a `fido_eligible_card_id`
//!   value that is not a string is skipped.
//! - Histograms are per thread (see the `uma` module), and the UKM recorder is
//!   the one of this thread, as `ukm_recorder::get` returns it.
//! - The `Read` functions of the mojom traits return `Option`, not `bool`. The
//!   C++ `Read` that cannot fail returns the value.
//! - The generated Rust type of `mojo_base.mojom.String16` is `String`. A UTF-16
//!   value that has an unpaired surrogate is sent with U+FFFD in its place. A
//!   received `String` is kept exactly.
//! - `FormFieldData::autocomplete_attribute` is `Vec<u8>` here. It is sent with
//!   `String::from_utf8_lossy`, since Mojo strings are UTF-8.
//! - The fields that Mojo does not send (the host frame, the origin, the
//!   signatures of the host form, the backup password and the grouped
//!   affiliation flag, and the form URLs and version) are not sent. They read
//!   back as their defaults, as in C++.
//! - `CacheEntry::EstimateMemoryUsage` counts the capacity of the JSON buffer
//!   plus one. C++ counts nothing for a short string stored inline, which
//!   depends on the standard library. Rust has no such inline storage.
//! - The UKM names of `PageWithPassword` (`UserModifiedPasswordField`,
//!   `FormManagerAvailable`, `ProvisionalSaveFailure` and `PageLevelUserAction`)
//!   are the names of the generated setters. `ukm.xml` is not in the source tree,
//!   so they are not compared with it.
//! - The deprecated `kShowAllPasswordsWhileNoneAreSuggested` value of
//!   `PageLevelUserAction` is not ported, as the C++ header marks it deprecated.
//! - `ZeroSuggestCacheServiceInterface` takes `Rc<dyn Observer>`, as the
//!   observer lists of this port do, not a raw pointer.

pub mod autofill_types_mojom_traits;
mod dict_util;
pub mod get_unmask_details_request;
pub mod opt_change_request;
pub mod password_manager_metrics_recorder;
pub mod suggest_inventory_fallback_prompts;
pub mod uma;
pub mod zero_suggest_cache_service_interface;
