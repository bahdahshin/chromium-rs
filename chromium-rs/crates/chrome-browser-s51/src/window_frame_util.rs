// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/frame/window_frame_util.h` and `.cc`.

use ui_gfx_s1::geometry::size::Size;

/// `SkAlpha`: an 8-bit alpha value.
pub type SkAlpha = u8;

/// `SK_AlphaOPAQUE`. Skia's `SkColor.h` is not in the source tree. The value
/// is the one the other ports of this workspace use.
const SK_ALPHA_OPAQUE: SkAlpha = 255;

/// `WindowFrameUtil`: static helpers for the window frame. The C++ class has
/// only static members and a private constructor, so it has no instances.
#[derive(Debug)]
pub struct WindowFrameUtil(());

impl WindowFrameUtil {
    pub const WINDOWS_CAPTION_BUTTON_WIDTH: i32 = 45;
    pub const WINDOWS_CAPTION_BUTTON_HEIGHT_RESTORED: i32 = 29;
    pub const WINDOWS_CAPTION_BUTTON_VISUAL_SPACING: i32 = 1;

    /// `WindowFrameUtil::CalculateWindowsCaptionButtonBackgroundAlpha`.
    /// Returns the alpha that the WindowsCaptionButton should use to blend the
    /// color provided by the theme in determining the button's 'base color'.
    pub fn calculate_windows_caption_button_background_alpha(theme_alpha: SkAlpha) -> SkAlpha {
        if theme_alpha == SK_ALPHA_OPAQUE {
            0xCC
        } else {
            theme_alpha
        }
    }

    /// `WindowFrameUtil::GetWindowsCaptionButtonAreaSize`. Returns the size of
    /// the area occupied by the caption buttons in the glass browser frame view.
    pub fn get_windows_caption_button_area_size() -> Size {
        // The C++ comment asks for this to be computed from the buttons.
        const NUM_BUTTONS: i32 = 3;
        Size::new(
            (NUM_BUTTONS * Self::WINDOWS_CAPTION_BUTTON_WIDTH)
                + ((NUM_BUTTONS - 1) * Self::WINDOWS_CAPTION_BUTTON_VISUAL_SPACING),
            Self::WINDOWS_CAPTION_BUTTON_HEIGHT_RESTORED,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculate_background_alpha() {
        assert_eq!(
            WindowFrameUtil::calculate_windows_caption_button_background_alpha(255),
            0xCC
        );
        assert_eq!(
            WindowFrameUtil::calculate_windows_caption_button_background_alpha(0),
            0
        );
        assert_eq!(
            WindowFrameUtil::calculate_windows_caption_button_background_alpha(0x80),
            0x80
        );
    }

    #[test]
    fn caption_button_area_size() {
        // 3 * 45 + 2 * 1 = 137 wide, 29 high.
        assert_eq!(
            WindowFrameUtil::get_windows_caption_button_area_size(),
            Size::new(137, 29)
        );
    }
}
