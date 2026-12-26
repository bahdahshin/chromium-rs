// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/sync/protocol` and
//! `components/commerce/core`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/sync/protocol/proto_enum_conversions.h` and `.cc`: [`proto_enum_conversions`].
//! - `components/commerce/core/commerce_feature_list.h` and `.cc`: [`commerce_feature_list`].
//!
//! ## Not ported
//!
//! - `proto_enum_conversions.h`: the `#include`s of the protocol headers, and
//!   the `static_assert`s of `ASSERT_ENUM_BOUNDS`. The enum types are in
//!   `chromium_proto`.
//! - `commerce_feature_list.h`: the `FeatureEntry` include from
//!   `components/webui/flags`, which the declarations do not use.
//! - `commerce_feature_list.cc`: the Android and iOS branches. These are the
//!   Android-only map entries of `GetAllowedCountryToLocaleMap`, the iOS-only
//!   entries, and the `#if BUILDFLAG(IS_ANDROID)` parts of the other functions.
//!   The branches for Android, iOS and Fuchsia of the discount behaviour
//!   parameters and of `kDiscountOnShoppyPage` are left out. The Linux values
//!   are used. They are the same as the Windows and macOS values.
//! - `commerce_feature_list.h` declares `isContextualConsentEnabled()`. No
//!   `.cc` file defines it, so there is nothing to port.
//! - `commerce_feature_list.h` and `.cc` use `commerce_heuristics_data.h`,
//!   `components/search/ntp_features.h` and `base::i18n::LanguageTag`, which
//!   no crate has. [`commerce_feature_list`] has a stand-in for each one, with
//!   only what the file uses: `commerce_heuristics`, `ntp_features` and the
//!   `locale_tag` argument, which takes `LanguageTag::tag_string()`.
//! - RE2 (`third_party/re2`) is not in the crates. The engine is the
//!   [`re2::Re2Engine`] trait, which the caller supplies.
//!
//! ## Tests not ported
//!
//! - `proto_enum_conversions_unittest.cc`: all 32 tests are ported.
//! - `commerce_feature_list_unittest.cc`: all 8 tests are ported. The
//!   `PopulateDataFromComponent` calls of five tests are replaced by the values
//!   that the JSON gives, set in [`commerce_heuristics::CommerceHeuristicsData`].
//!   The JSON loader is in `commerce_heuristics_data.cc`, which no slice ports.
//!   The `ScopedFeatureList` calls are replaced by building a `FeatureList`.
//!   The engine of those tests is a literal substring matcher, which gives the
//!   same results for their patterns, since they are plain words.
//!
//! ## Differences from the C++
//!
//! - The C++ reads process globals: the feature list, the heuristics singleton
//!   and the RE2 objects. Here they are passed in through
//!   [`commerce_feature_list::Context`] or as arguments.
//! - `GetRulePartnerMerchantPattern` builds its RE2 once per process, on first
//!   use. Here the pattern is built on each call, so a change of the feature
//!   parameter is seen at once.
//! - `GetAllowedCountryToLocaleMap` is keyed by feature name, not by the address
//!   of the feature.
//! - A value that is not listed in the `switch` of a `ProtoEnumToString` is
//!   undefined in C++. Most of these functions then call `NOTREACHED()`. Four
//!   (`ThemeSpecifics`, `SharedUrlContext`, `SkillSource` and
//!   `AutofillValuableMetadataSpecifics`) have no return after the `switch`.
//!   Here such a value gives an empty string, and nothing panics.

pub mod commerce_feature_list;
pub mod commerce_heuristics;
pub mod proto_enum_conversions;
pub mod re2;
