// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `printing/backend/printing_restrictions.h` and
//! `printing/backend/printing_restrictions.cc`.
//!
//! The ChromeOS names are here on every platform, since the Linux and ChromeOS
//! side is ported.

pub use chromium_mojom::printing::mojom::print::{
    ColorModeRestriction, DuplexModeRestriction, PinModeRestriction,
};

/// `printing::kAllowedColorModes`.
pub const K_ALLOWED_COLOR_MODES: &str = "allowedColorModes";
/// `printing::kAllowedDuplexModes`.
pub const K_ALLOWED_DUPLEX_MODES: &str = "allowedDuplexModes";
/// `printing::kAllowedPinModes`.
pub const K_ALLOWED_PIN_MODES: &str = "allowedPinModes";
/// `printing::kDefaultColorMode`.
pub const K_DEFAULT_COLOR_MODE: &str = "defaultColorMode";
/// `printing::kDefaultDuplexMode`.
pub const K_DEFAULT_DUPLEX_MODE: &str = "defaultDuplexMode";
/// `printing::kDefaultPinMode`.
pub const K_DEFAULT_PIN_MODE: &str = "defaultPinMode";

/// `printing::BackgroundGraphicsModeRestriction`.
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BackgroundGraphicsModeRestriction {
    #[default]
    kUnset = 0,
    kEnabled = 1,
    kDisabled = 2,
}

/// `printing::kPaperSizeName`.
pub const K_PAPER_SIZE_NAME: &str = "name";
/// `printing::kPaperSizeNameCustomOption`.
pub const K_PAPER_SIZE_NAME_CUSTOM_OPTION: &str = "custom";
/// `printing::kPaperSizeCustomSize`.
pub const K_PAPER_SIZE_CUSTOM_SIZE: &str = "custom_size";
/// `printing::kPaperSizeWidth`.
pub const K_PAPER_SIZE_WIDTH: &str = "width";
/// `printing::kPaperSizeHeight`.
pub const K_PAPER_SIZE_HEIGHT: &str = "height";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constants_match_the_cpp_values() {
        assert_eq!(K_ALLOWED_COLOR_MODES, "allowedColorModes");
        assert_eq!(K_ALLOWED_DUPLEX_MODES, "allowedDuplexModes");
        assert_eq!(K_ALLOWED_PIN_MODES, "allowedPinModes");
        assert_eq!(K_DEFAULT_COLOR_MODE, "defaultColorMode");
        assert_eq!(K_DEFAULT_DUPLEX_MODE, "defaultDuplexMode");
        assert_eq!(K_DEFAULT_PIN_MODE, "defaultPinMode");
        assert_eq!(K_PAPER_SIZE_NAME, "name");
        assert_eq!(K_PAPER_SIZE_NAME_CUSTOM_OPTION, "custom");
        assert_eq!(K_PAPER_SIZE_CUSTOM_SIZE, "custom_size");
        assert_eq!(K_PAPER_SIZE_WIDTH, "width");
        assert_eq!(K_PAPER_SIZE_HEIGHT, "height");
    }

    #[test]
    fn background_graphics_mode_values() {
        assert_eq!(BackgroundGraphicsModeRestriction::kUnset as i32, 0);
        assert_eq!(BackgroundGraphicsModeRestriction::kEnabled as i32, 1);
        assert_eq!(BackgroundGraphicsModeRestriction::kDisabled as i32, 2);
    }
}
