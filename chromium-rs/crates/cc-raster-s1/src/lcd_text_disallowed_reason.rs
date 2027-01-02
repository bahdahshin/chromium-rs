// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/raster/lcd_text_disallowed_reason.h` and `.cc`.

use std::fmt;

/// `cc::LCDTextDisallowedReason`: why LCD text was not used for a layer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum LcdTextDisallowedReason {
    #[default]
    None = 0,
    Setting = 1,
    BackgroundColorNotOpaque = 2,
    ContentsNotOpaque = 3,
    NonIntegralTranslation = 4,
    NonIntegralXOffset = 5,
    NonIntegralYOffset = 6,
    WillChangeTransform = 7,
    PixelOrColorEffect = 8,
    TransformAnimation = 9,
    NoText = 10,
}

impl LcdTextDisallowedReason {
    /// `kMaxValue`: the last reason.
    pub const MAX_VALUE: LcdTextDisallowedReason = LcdTextDisallowedReason::NoText;
}

/// `kLCDTextDisallowedReasonCount`: the number of reasons, including `None`.
pub const LCD_TEXT_DISALLOWED_REASON_COUNT: usize = LcdTextDisallowedReason::MAX_VALUE as usize + 1;

/// `LCDTextDisallowedReasonToString`.
pub fn lcd_text_disallowed_reason_to_string(reason: LcdTextDisallowedReason) -> &'static str {
    match reason {
        LcdTextDisallowedReason::None => "none",
        LcdTextDisallowedReason::Setting => "setting",
        LcdTextDisallowedReason::BackgroundColorNotOpaque => "background-color-not-opaque",
        LcdTextDisallowedReason::ContentsNotOpaque => "contents-not-opaque",
        LcdTextDisallowedReason::NonIntegralTranslation => "non-integral-translation",
        LcdTextDisallowedReason::NonIntegralXOffset => "non-integral-x-offset",
        LcdTextDisallowedReason::NonIntegralYOffset => "non-integral-y-offset",
        LcdTextDisallowedReason::WillChangeTransform => "will-change-transform",
        LcdTextDisallowedReason::PixelOrColorEffect => "pixel-or-color-effect",
        LcdTextDisallowedReason::TransformAnimation => "transform-animation",
        LcdTextDisallowedReason::NoText => "no-text",
    }
}

/// `operator<<(std::ostream&, LCDTextDisallowedReason)`: writes the name.
impl fmt::Display for LcdTextDisallowedReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(lcd_text_disallowed_reason_to_string(*self))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_every_reason() {
        assert_eq!(
            lcd_text_disallowed_reason_to_string(LcdTextDisallowedReason::None),
            "none"
        );
        assert_eq!(
            lcd_text_disallowed_reason_to_string(LcdTextDisallowedReason::NonIntegralYOffset),
            "non-integral-y-offset"
        );
        assert_eq!(
            lcd_text_disallowed_reason_to_string(LcdTextDisallowedReason::NoText),
            "no-text"
        );
        assert_eq!(LCD_TEXT_DISALLOWED_REASON_COUNT, 11);
        assert_eq!(
            LcdTextDisallowedReason::PixelOrColorEffect.to_string(),
            "pixel-or-color-effect"
        );
    }
}
