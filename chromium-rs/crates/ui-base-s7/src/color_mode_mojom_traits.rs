// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Conversions between `ui::ColorProviderKey::ColorMode` and the mojom enum
//! `ui::mojom::ColorMode` of `ui/base/mojom/color_mode.mojom`.

use ui_color_s1::color_provider_key::ColorMode;

/// `ui::mojom::ColorMode`, in the order of the declaration of
/// `color_mode.mojom`: `kLight` is 0 and `kDark` is 1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum MojomColorMode {
    /// Uses light colours.
    #[default]
    Light = 0,
    /// Uses dark colours.
    Dark = 1,
}

/// `EnumTraits<ui::mojom::ColorMode, ui::ColorProviderKey::ColorMode>::ToMojom`.
pub fn to_mojom(disposition: ColorMode) -> MojomColorMode {
    match disposition {
        ColorMode::Light => MojomColorMode::Light,
        ColorMode::Dark => MojomColorMode::Dark,
    }
}

/// `EnumTraits<ui::mojom::ColorMode, ui::ColorProviderKey::ColorMode>::FromMojom`.
pub fn from_mojom(disposition: MojomColorMode) -> ColorMode {
    match disposition {
        MojomColorMode::Light => ColorMode::Light,
        MojomColorMode::Dark => ColorMode::Dark,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_directions_map_each_value() {
        assert_eq!(to_mojom(ColorMode::Light), MojomColorMode::Light);
        assert_eq!(to_mojom(ColorMode::Dark), MojomColorMode::Dark);
        assert_eq!(from_mojom(MojomColorMode::Light), ColorMode::Light);
        assert_eq!(from_mojom(MojomColorMode::Dark), ColorMode::Dark);
        assert_eq!(MojomColorMode::Dark as i32, 1);
    }
}
