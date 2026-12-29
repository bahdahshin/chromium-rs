// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/color/color_variant.h` and `ui/color/color_variant.cc`: a colour that is
//! either a physical `SkColor` or a logical [`ColorId`] that a colour provider
//! resolves.
//!
//! `ui::ColorProvider` (`color_provider.h`) and the colour names of
//! `color_provider_utils.h` are not in any slice yet. The two traits in this
//! module are the parts of them that this file needs. The ports of those files
//! implement them.

use third_party_api::skia::Color;
use ui_gfx_s2::color_palette::PLACEHOLDER_COLOR;

use crate::color_id::ColorId;

/// The part of `ui::ColorProvider` that a [`ColorVariant`] uses.
pub trait ColorProvider {
    /// `ColorProvider::GetColor`: the colour that the provider has for `id`.
    fn get_color(&self, id: ColorId) -> Color;
}

/// The colour names of `ui::SkColorName` and `ui::ColorIdName`
/// (`color_provider_utils.h`).
pub trait ColorNames {
    /// `ui::SkColorName`.
    fn sk_color_name(&self, color: Color) -> String;
    /// `ui::ColorIdName`.
    fn color_id_name(&self, color_id: ColorId) -> String;
}

/// `ui::ColorVariant`: a colour stored either as a [`ColorId`] (logical) or as
/// an `SkColor` (physical).
///
/// The default is the placeholder colour, as in C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorVariant {
    /// A logical colour, a [`ColorId`] that needs a colour provider.
    Logical(ColorId),
    /// A physical colour, an `SkColor`.
    Physical(Color),
}

impl Default for ColorVariant {
    fn default() -> Self {
        ColorVariant::Physical(PLACEHOLDER_COLOR)
    }
}

impl From<Color> for ColorVariant {
    fn from(color: Color) -> Self {
        ColorVariant::Physical(color)
    }
}

impl From<ColorId> for ColorVariant {
    fn from(color_id: ColorId) -> Self {
        ColorVariant::Logical(color_id)
    }
}

impl PartialEq<Color> for ColorVariant {
    fn eq(&self, other: &Color) -> bool {
        self.sk_color() == Some(*other)
    }
}

impl PartialEq<ColorId> for ColorVariant {
    fn eq(&self, other: &ColorId) -> bool {
        self.color_id() == Some(*other)
    }
}

impl ColorVariant {
    /// `ColorVariant::IsLogical`: true if this holds a [`ColorId`].
    pub fn is_logical(&self) -> bool {
        self.color_id().is_some()
    }

    /// `ColorVariant::IsPhysical`: true if this holds an `SkColor`.
    pub fn is_physical(&self) -> bool {
        self.sk_color().is_some()
    }

    /// `ColorVariant::ResolveToSkColor`. A physical colour is returned as it is.
    /// A logical colour is looked up in `color_provider`.
    ///
    /// The C++ `CHECK`s that the provider is not null for a logical colour. This
    /// returns `None` instead, so the caller decides what to do.
    pub fn resolve_to_sk_color(&self, color_provider: Option<&dyn ColorProvider>) -> Option<Color> {
        match *self {
            ColorVariant::Physical(color) => Some(color),
            ColorVariant::Logical(color_id) => color_provider.map(|p| p.get_color(color_id)),
        }
    }

    /// `ColorVariant::ToString`: the name of the colour, from `names`.
    pub fn to_string_with(&self, names: &dyn ColorNames) -> String {
        match *self {
            ColorVariant::Physical(color) => names.sk_color_name(color),
            ColorVariant::Logical(color_id) => names.color_id_name(color_id),
        }
    }

    /// `ColorVariant::GetSkColor`: the physical colour, if this holds one.
    fn sk_color(&self) -> Option<Color> {
        match *self {
            ColorVariant::Physical(color) => Some(color),
            ColorVariant::Logical(_) => None,
        }
    }

    /// `ColorVariant::GetColorId`: the logical colour, if this holds one.
    fn color_id(&self) -> Option<ColorId> {
        match *self {
            ColorVariant::Logical(color_id) => Some(color_id),
            ColorVariant::Physical(_) => None,
        }
    }
}
