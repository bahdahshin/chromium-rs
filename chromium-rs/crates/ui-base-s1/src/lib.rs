// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the `ui-base-s1` slice of Chromium's `ui/base` and
//! `ui/display`.
//!
//! Covers these files, one module for each pair with the same name:
//!
//! - `ui/base/l10n/localized_strings.h`: [`localized_strings`]
//! - `ui/base/models/image_model.h`: [`image_model`]
//! - `ui/base/resource/resource_scale_factor.{h,cc}`: [`resource_scale_factor`]
//! - `ui/base/page_transition_types.{h,cc}`: [`page_transition_types`]
//! - `ui/base/ime/text_input_type.h`: [`text_input_type`]
//! - `ui/base/ui_base_types.h`: [`ui_base_types`]
//! - `ui/base/class_property.{h,cc}`: [`class_property`]
//! - `ui/base/device_form_factor.{h,cc}`: [`device_form_factor`]
//! - `ui/base/ui_base_features.{h,cc}`: [`ui_base_features`]
//! - `ui/display/types/display_constants.{h,cc}`: [`display_constants`]
//! - `ui/display/screen_info.{h,cc}`: [`screen_info`]
//! - `ui/display/screen_infos.{h,cc}`: [`screen_infos`]
//!
//! The Linux and ChromeOS sides are ported. Windows, Apple, Android and Fuchsia
//! functions are left out, and the functions that exist only for those systems
//! are marked `other-system` in `PORTED.tsv`. Some feature constants of those
//! systems are written out as well, with the system named in their doc comment.
//!
//! ## Not ported
//!
//! - `ui/base/l10n/localized_strings.cc` and `l10n_util.cc` are not in this
//!   slice. [`localized_strings::StringResources`] is the trait that the caller
//!   implements instead. `FormatString`, the ICU plural and the resource
//!   bundle functions are its required methods.
//! - `ImageModel::FromResourceId` (needs the resource bundle) and
//!   `ImageModel::Rasterize` (paints vector icons with `gfx::CreateVectorIcon`,
//!   which is in `ui/gfx` and not ported). `gfx::VectorIcon` itself is not
//!   ported: [`image_model::VectorIcon`] is a stand-in that is named by a static
//!   reference.
//! - `ClassPropertyCaster<T*>`, which stores a raw pointer as an `int64_t`, and
//!   the setters for an unowned pointer property. They need unsafe code. Owned
//!   properties are ported as [`class_property::OwnedClassProperty`].
//! - `features::IsMacDirectTouchEventsEnabled` and
//!   `features::IgnoreMacOSVersionForMacDirectTouchEventsForTesting` (Apple,
//!   `other-system`).
//! - The `ShortcutMappingPrefDelegate` class (`shortcut_mapping_pref_delegate.h`)
//!   is not in any slice. [`ui_base_features::ShortcutMappingPrefDelegate`] is
//!   the trait that the ChromeOS check takes instead.
//! - `display::ScreenInfo`'s default constructor, because `DisplayColorSpaces`
//!   (`ui-gfx-s3`) has no constructor yet. [`screen_info::ScreenInfo::new`]
//!   takes the colour spaces.
//! - `display::GetDeviceFormFactor` is ported for Linux and ChromeOS only, where
//!   the header says the answer is always `DEVICE_FORM_FACTOR_DESKTOP`.
//!
//! ## Tests not ported
//!
//! - `l10n/localized_strings_unittest.cc`: each test needs the resource bundle,
//!   ICU or the death test macros. Only the placeholder behaviour is covered, by
//!   a test in [`localized_strings`] that has its own resources.
//! - `models/image_model_unittest.cc`: the `Rasterize` tests and the tests that
//!   need `gfx::test::CreateImage` are not ported. The rest are in
//!   [`image_model`].
//! - `class_property_unittest.cc`: the tests that store string pointers
//!   (`const char*`), the tests that check C++ move-assignment (`was_move_assigned`),
//!   and the death test on raw owned pointers are not ported. Their behaviour is
//!   covered by the other tests in [`class_property`].
//! - `resource/resource_scale_factor_unittest.cc` is ported in
//!   [`resource_scale_factor`].
//!
//! ## Differences from the C++
//!
//! - Feature flags are read from a `chromium_base::feature::FeatureList` that
//!   the caller passes. The C++ static caches are not kept. The defaults are
//!   the Linux defaults. Four features differ on ChromeOS, and their doc
//!   comments say so.
//! - Enum values are Rust names: `TextInputType::Password` for
//!   `TEXT_INPUT_TYPE_PASSWORD`. Constants that have no enum are `SCREAMING_CASE`.
//! - Where C++ `CHECK`s fail on bad input, the Rust function returns `None` or
//!   `false` instead of aborting: `page_transition_from_int`,
//!   `ScreenInfos::current`, and `ScreenInfos::mutable_current`. The `CHECK`s
//!   that are not fatal yet are skipped.
//! - `PageTransition` is a newtype over `i32` with bit operations. Equality with
//!   integers is not deleted: use `page_transition_core_type_is`.
//! - `gfx::Size` has no constant constructor, so the sizes of the C++ constants
//!   in `display_constants` are `(width, height)` pairs.
//! - Owned properties are boxed values of any `'static` type. Their deallocation
//!   is by drop. `AcquireAllPropertiesFrom` drops the old value of a key that
//!   both handlers hold.
//! - `PropertyHandler::GetProperty` does not search the parents for a cascading
//!   scalar property. The C++ does, through the virtual `GetParentHandler`. Use
//!   `get_property_with_parents` for that, and give the parent link.
//! - The `ColorVariant` and `ColorProvider` types come from `ui-color-s1`.
//!   `ImageModel` uses them for the colour of a vector icon and for the
//!   generator.
//! - The types of `ui_base_types.h` are the same on every build, except that
//!   `WindowManagerCapabilities` (Linux) and the Android values of
//!   `WindowResizePrecheckResult` are always present. The C++ includes them only
//!   on the platform that has them.
//! - `ResourceScaleFactor` and its functions are the ones of `ui-gfx-s1`, which
//!   holds the state of the supported scales. [`resource_scale_factor`] wraps
//!   them under the C++ names.

pub mod class_property;
pub mod device_form_factor;
pub mod display_constants;
pub mod image_model;
pub mod localized_strings;
pub mod page_transition_types;
pub mod resource_scale_factor;
pub mod screen_info;
pub mod screen_infos;
pub mod text_input_type;
pub mod ui_base_features;
pub mod ui_base_types;
