// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the `ui-color-s1` slice of Chromium's `ui/color` and
//! `ui/accessibility`.
//!
//! Covers `ui/color/color_id.h`, `ui/color/color_variant.{h,cc}`,
//! `ui/color/system_theme.h`, `ui/color/color_provider_key.{h,cc}`,
//! `ui/accessibility/ax_node_id_forward.h`,
//! `ui/accessibility/platform/inspect/ax_api_type.{h,cc}` and
//! `ui/accessibility/ax_mode.{h,cc}`.
//!
//! The Windows colour identifiers (`IS_WIN` branch of `color_id.h`) are
//! `other-system` and not ported. The Linux and ChromeOS identifiers are
//! ported, in [`color_id::linux`] and [`color_id::chromeos`].
//!
//! Modules: [`color_id`], [`color_variant`], [`system_theme`],
//! [`color_provider_key`], [`ax_node_id_forward`], [`ax_api_type`], [`ax_mode`].
//!
//! ## Not ported
//!
//! - `ui/color/color_id_macros.inc`: a preprocessor helper for the enum and the
//!   string table. The constants in [`color_id`] replace it.
//! - Windows: the `IS_WIN` identifiers in `color_id.h`.
//! - `ColorVariant::ToString` is ported as [`color_variant::ColorVariant::to_string_with`],
//!   which takes the colour names from a [`color_variant::ColorNames`] the
//!   caller supplies. The names (`SkColorName`, `ColorIdName`) are in
//!   `color_provider_utils.cc`, which is not in any slice yet.
//! - `ColorProvider` (`color_provider.h`) is not in any slice yet.
//!   [`color_variant::ColorProvider`] has the one call that `ColorVariant`
//!   makes, and [`color_provider_key::InitializerSupplier::add_color_mixers`]
//!   takes a `&mut dyn ColorProvider`. The port of `color_provider.h` implements
//!   the trait.
//! - `features::IsAccessibilityCheckAXNodeIDsEnabled` (in
//!   `accessibility_features.h`) is not in any slice yet.
//!   [`ax_node_id_forward::is_valid_ax_node_id_from_renderer`] takes it as a
//!   closure.
//! - `color_utils::HSL` (`ui/gfx/color_utils.h`) is not in any slice yet. The
//!   type [`color_provider_key::Hsl`] stands in for it.
//! - `AXMode`'s friend declaration for the Mojo `StructTraits` and the `mojom`
//!   forward declarations belong to the Mojo port, so they are not here.
//!
//! ## Tests not ported
//!
//! No test is left out. `ax_mode_unittest.cc` is ported as the `tests` module of
//! [`ax_mode`], and `color_provider_key_unittest.cc` as the `tests` module of
//! [`color_provider_key`].
//!
//! ## Differences from the C++
//!
//! - The `ColorIds` enum becomes constants. Each constant has the same value as
//!   in the C++ enum. Identifiers that exist only on ChromeOS or only on Linux
//!   take the same numbers in their own module, because those builds never
//!   contain both.
//! - `kUiColorsEnd` depends on the platform, so there is no common constant for
//!   it. It is `color_id::chromeos::UI_COLORS_END` or
//!   `color_id::linux::UI_COLORS_END`.
//! - `SystemTheme` always has the Linux values (`Gtk`, `Qt`), and
//!   `SYSTEM_THEME_MAX_VALUE` is `Qt`. The C++ `kMaxValue` is `kDefault` in builds
//!   without `IS_LINUX`, which this port does not model.
//! - `ColorVariant::ResolveToSkColor` returns `None` where C++ `CHECK`s that the
//!   provider is not null for a logical colour.
//! - `ColorVariant`'s `operator=` overloads become `From` impls, since Rust
//!   assignment takes a value of the type. `operator==` against `SkColor` and
//!   `ColorId` become `PartialEq` impls.
//! - `ColorProviderKey::custom_theme` is an `Arc`, which is what C++ does with
//!   `scoped_refptr`. `app_controller` is a `Weak`, which is unowned like the C++
//!   `raw_ptr`. Both compare by address, as in C++. `operator==` and `operator<`
//!   compare the same fields in the same order.
//! - The `ThemeInitializerSupplier` trait has `get_theme_type` as a required
//!   method. Its constructor's job is done by [`color_provider_key::ThemeInitializerBase`].
//! - `GetColor`, `GetTint`, `GetDisplayProperty` return `Option` instead of a
//!   `bool` with an out parameter.
//! - `AXApiType::Type::operator std::string_view` is [`ax_api_type::AxApiType::as_str`],
//!   which returns `None` for `kNone`, where C++ calls `NOTREACHED()`. `AXApiType::From`
//!   is [`ax_api_type::AxApiType::from_name`], which returns `None` for an
//!   unknown name. `operator std::string` is the `Display` impl, which writes
//!   nothing for `kNone`.
//! - `IsValidAXNodeIDFromRenderer` takes the feature check as a closure, so the
//!   feature is only read when the earlier tests fail, as in C++.
//! - `AXMode::ToString` and `operator<<` are one `Display` impl. The names are the
//!   C++ constant names. C++ `CHECK`s that every flag has a name; here every flag
//!   has one, so the check cannot fail.
//! - `BundleHistogramValue::kMaxValue` has the same value as `kFormControls`, and
//!   Rust does not allow two variants with one value. It is the constant
//!   `BUNDLE_HISTOGRAM_MAX_VALUE`.

pub mod ax_api_type;
pub mod ax_mode;
pub mod ax_node_id_forward;
pub mod color_id;
pub mod color_provider_key;
pub mod color_variant;
pub mod system_theme;
