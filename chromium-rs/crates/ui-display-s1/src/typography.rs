// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/views/style/typography.h`.
//!
//! The header has two unscoped enums with explicit values, `TextContext` and
//! `TextStyle`, and no functions. They are `u32` constants here, with the values
//! that the C++ enumerators take. A `TEXT_CONTEXT_MAX` value of `0x1000` separates
//! them. The `VIEWS_..._START`, `_END` and `STYLE_OVERRIDE_TYPOGRAPHY_*` entries
//! are markers, as in C++.

/// `views::style::TextContext`, unscoped in C++. The values are `u32`.
/// `VIEWS_TEXT_CONTEXT_START`.
pub const VIEWS_TEXT_CONTEXT_START: u32 = 0;
/// `CONTEXT_BADGE`. Same as `VIEWS_TEXT_CONTEXT_START`.
pub const CONTEXT_BADGE: u32 = 0;
/// `CONTEXT_BUBBLE_FOOTER`.
pub const CONTEXT_BUBBLE_FOOTER: u32 = 1;
/// `CONTEXT_BUTTON`.
pub const CONTEXT_BUTTON: u32 = 2;
/// `CONTEXT_BUTTON_MD`.
pub const CONTEXT_BUTTON_MD: u32 = 3;
/// `CONTEXT_DIALOG_TITLE`.
pub const CONTEXT_DIALOG_TITLE: u32 = 4;
/// `CONTEXT_LABEL`.
pub const CONTEXT_LABEL: u32 = 5;
/// `CONTEXT_DIALOG_BODY_TEXT`.
pub const CONTEXT_DIALOG_BODY_TEXT: u32 = 6;
/// `CONTEXT_TABLE_ROW`.
pub const CONTEXT_TABLE_ROW: u32 = 7;
/// `CONTEXT_TEXTFIELD`.
pub const CONTEXT_TEXTFIELD: u32 = 8;
/// `CONTEXT_TEXTFIELD_PLACEHOLDER`.
pub const CONTEXT_TEXTFIELD_PLACEHOLDER: u32 = 9;
/// `CONTEXT_TEXTFIELD_SUPPORTING_TEXT`.
pub const CONTEXT_TEXTFIELD_SUPPORTING_TEXT: u32 = 10;
/// `CONTEXT_MENU`.
pub const CONTEXT_MENU: u32 = 11;
/// `CONTEXT_TOUCH_MENU`.
pub const CONTEXT_TOUCH_MENU: u32 = 12;
/// `VIEWS_TEXT_CONTEXT_END`.
pub const VIEWS_TEXT_CONTEXT_END: u32 = 13;
/// `TEXT_CONTEXT_MAX`.
pub const TEXT_CONTEXT_MAX: u32 = 4096;

/// `views::style::TextStyle`, unscoped in C++. The values are `u32`.
/// `VIEWS_TEXT_STYLE_START`. Same as `TEXT_CONTEXT_MAX`.
pub const VIEWS_TEXT_STYLE_START: u32 = 4096;
/// `STYLE_PRIMARY`. Same as `VIEWS_TEXT_STYLE_START`.
pub const STYLE_PRIMARY: u32 = 4096;
/// `STYLE_SECONDARY`.
pub const STYLE_SECONDARY: u32 = 4097;
/// `STYLE_HINT`.
pub const STYLE_HINT: u32 = 4098;
/// `STYLE_SELECTED`.
pub const STYLE_SELECTED: u32 = 4099;
/// `STYLE_HIGHLIGHTED`.
pub const STYLE_HIGHLIGHTED: u32 = 4100;
/// `STYLE_DIALOG_BUTTON_DEFAULT`.
pub const STYLE_DIALOG_BUTTON_DEFAULT: u32 = 4101;
/// `STYLE_DIALOG_BUTTON_TONAL`.
pub const STYLE_DIALOG_BUTTON_TONAL: u32 = 4102;
/// `STYLE_DISABLED`.
pub const STYLE_DISABLED: u32 = 4103;
/// `STYLE_EMPHASIZED`.
pub const STYLE_EMPHASIZED: u32 = 4104;
/// `STYLE_EMPHASIZED_SECONDARY`.
pub const STYLE_EMPHASIZED_SECONDARY: u32 = 4105;
/// `STYLE_INVALID`.
pub const STYLE_INVALID: u32 = 4106;
/// `STYLE_LINK`.
pub const STYLE_LINK: u32 = 4107;
/// `STYLE_LINK_DISABLED`.
pub const STYLE_LINK_DISABLED: u32 = 4108;
/// `STYLE_LINK_PRESSED`.
pub const STYLE_LINK_PRESSED: u32 = 4109;
/// `STYLE_TAB_ACTIVE`.
pub const STYLE_TAB_ACTIVE: u32 = 4110;
/// `STYLE_PRIMARY_MONOSPACED`.
pub const STYLE_PRIMARY_MONOSPACED: u32 = 4111;
/// `STYLE_SECONDARY_MONOSPACED`.
pub const STYLE_SECONDARY_MONOSPACED: u32 = 4112;
/// `STYLE_OVERRIDE_TYPOGRAPHY_START`.
pub const STYLE_OVERRIDE_TYPOGRAPHY_START: u32 = 4113;
/// `STYLE_HEADLINE_1`.
pub const STYLE_HEADLINE_1: u32 = 4114;
/// `STYLE_HEADLINE_2`.
pub const STYLE_HEADLINE_2: u32 = 4115;
/// `STYLE_HEADLINE_3`.
pub const STYLE_HEADLINE_3: u32 = 4116;
/// `STYLE_HEADLINE_4`.
pub const STYLE_HEADLINE_4: u32 = 4117;
/// `STYLE_HEADLINE_4_BOLD`.
pub const STYLE_HEADLINE_4_BOLD: u32 = 4118;
/// `STYLE_HEADLINE_5`.
pub const STYLE_HEADLINE_5: u32 = 4119;
/// `STYLE_BODY_1`.
pub const STYLE_BODY_1: u32 = 4120;
/// `STYLE_BODY_1_EMPHASIS`.
pub const STYLE_BODY_1_EMPHASIS: u32 = 4121;
/// `STYLE_BODY_1_MEDIUM`. Same as `STYLE_BODY_1_EMPHASIS`.
pub const STYLE_BODY_1_MEDIUM: u32 = 4121;
/// `STYLE_BODY_1_BOLD`.
pub const STYLE_BODY_1_BOLD: u32 = 4122;
/// `STYLE_BODY_2`.
pub const STYLE_BODY_2: u32 = 4123;
/// `STYLE_BODY_2_EMPHASIS`.
pub const STYLE_BODY_2_EMPHASIS: u32 = 4124;
/// `STYLE_BODY_2_MEDIUM`. Same as `STYLE_BODY_2_EMPHASIS`.
pub const STYLE_BODY_2_MEDIUM: u32 = 4124;
/// `STYLE_BODY_2_BOLD`.
pub const STYLE_BODY_2_BOLD: u32 = 4125;
/// `STYLE_BODY_3`.
pub const STYLE_BODY_3: u32 = 4126;
/// `STYLE_BODY_3_EMPHASIS`.
pub const STYLE_BODY_3_EMPHASIS: u32 = 4127;
/// `STYLE_BODY_3_MEDIUM`. Same as `STYLE_BODY_3_EMPHASIS`.
pub const STYLE_BODY_3_MEDIUM: u32 = 4127;
/// `STYLE_BODY_3_BOLD`.
pub const STYLE_BODY_3_BOLD: u32 = 4128;
/// `STYLE_BODY_4`.
pub const STYLE_BODY_4: u32 = 4129;
/// `STYLE_BODY_4_EMPHASIS`.
pub const STYLE_BODY_4_EMPHASIS: u32 = 4130;
/// `STYLE_BODY_4_MEDIUM`. Same as `STYLE_BODY_4_EMPHASIS`.
pub const STYLE_BODY_4_MEDIUM: u32 = 4130;
/// `STYLE_BODY_4_BOLD`.
pub const STYLE_BODY_4_BOLD: u32 = 4131;
/// `STYLE_BODY_5`.
pub const STYLE_BODY_5: u32 = 4132;
/// `STYLE_BODY_5_EMPHASIS`.
pub const STYLE_BODY_5_EMPHASIS: u32 = 4133;
/// `STYLE_BODY_5_MEDIUM`. Same as `STYLE_BODY_5_EMPHASIS`.
pub const STYLE_BODY_5_MEDIUM: u32 = 4133;
/// `STYLE_BODY_5_BOLD`.
pub const STYLE_BODY_5_BOLD: u32 = 4134;
/// `STYLE_CAPTION`.
pub const STYLE_CAPTION: u32 = 4135;
/// `STYLE_CAPTION_EMPHASIS`.
pub const STYLE_CAPTION_EMPHASIS: u32 = 4136;
/// `STYLE_CAPTION_MEDIUM`. Same as `STYLE_CAPTION_EMPHASIS`.
pub const STYLE_CAPTION_MEDIUM: u32 = 4136;
/// `STYLE_CAPTION_BOLD`.
pub const STYLE_CAPTION_BOLD: u32 = 4137;
/// `STYLE_LINK_2`.
pub const STYLE_LINK_2: u32 = 4138;
/// `STYLE_LINK_3`.
pub const STYLE_LINK_3: u32 = 4139;
/// `STYLE_LINK_4`.
pub const STYLE_LINK_4: u32 = 4140;
/// `STYLE_LINK_5`.
pub const STYLE_LINK_5: u32 = 4141;
/// `STYLE_OVERRIDE_TYPOGRAPHY_END`.
pub const STYLE_OVERRIDE_TYPOGRAPHY_END: u32 = 4142;
/// `VIEWS_TEXT_STYLE_END`.
pub const VIEWS_TEXT_STYLE_END: u32 = 4143;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_context_values_start_at_zero_and_end_before_the_style_range() {
        assert_eq!(VIEWS_TEXT_CONTEXT_START, 0);
        assert_eq!(CONTEXT_BADGE, 0);
        assert_eq!(CONTEXT_TOUCH_MENU, 12);
        assert_eq!(VIEWS_TEXT_CONTEXT_END, 13);
        assert_eq!(TEXT_CONTEXT_MAX, 0x1000);
    }

    #[test]
    fn text_style_values_start_at_text_context_max() {
        assert_eq!(VIEWS_TEXT_STYLE_START, TEXT_CONTEXT_MAX);
        assert_eq!(STYLE_PRIMARY, TEXT_CONTEXT_MAX);
        assert_eq!(STYLE_SECONDARY, TEXT_CONTEXT_MAX + 1);
        assert_eq!(STYLE_OVERRIDE_TYPOGRAPHY_START + 1, STYLE_HEADLINE_1);
        assert_eq!(STYLE_LINK_5 + 1, STYLE_OVERRIDE_TYPOGRAPHY_END);
        assert_eq!(STYLE_OVERRIDE_TYPOGRAPHY_END + 1, VIEWS_TEXT_STYLE_END);
    }

    #[test]
    fn medium_and_emphasis_are_the_same_style() {
        assert_eq!(STYLE_BODY_1_MEDIUM, STYLE_BODY_1_EMPHASIS);
        assert_eq!(STYLE_BODY_2_MEDIUM, STYLE_BODY_2_EMPHASIS);
        assert_eq!(STYLE_BODY_3_MEDIUM, STYLE_BODY_3_EMPHASIS);
        assert_eq!(STYLE_BODY_4_MEDIUM, STYLE_BODY_4_EMPHASIS);
        assert_eq!(STYLE_BODY_5_MEDIUM, STYLE_BODY_5_EMPHASIS);
        assert_eq!(STYLE_CAPTION_MEDIUM, STYLE_CAPTION_EMPHASIS);
    }
}
