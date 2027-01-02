// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/ash_typography.h` and `.cc`: the font styles of the Ash
//! text contexts.
//!
//! The C++ contexts and styles are ints that continue the numbering of
//! `views::style` (`ui/views/style/typography.h`). The Rust contexts and styles
//! are enums, since no code reads their numbers. A `views` style that is not an
//! Ash style is `None` where a style is taken.

use ui_base_s2::resource_bundle::FontDetails;
use ui_color_s1::color_id::{ColorId, COLOR_ALERT_HIGH_SEVERITY};
use ui_gfx_s2::font::Weight;

/// `ash::AshTextContext`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AshTextContext {
    /// A button that appears in the launcher's status area.
    LauncherButton,
    /// Text label that used in launcher nudge label. Medium weight. 13pt size.
    LauncherNudgeLabel,
    /// A button that appears within a row of the tray popup.
    TrayPopupButton,
    /// A headline label that appears in a larger window.
    HeadlineOversized,
    /// Title label in the Sharesheet bubble. Medium weight. Usually 16pt.
    SharesheetBubbleTitle,
    /// Body text label in the Sharesheet bubble. Medium weight. Usually 14pt.
    SharesheetBubbleBody,
    /// Body text label in the Sharesheet bubble. Usually 13pt.
    SharesheetBubbleBodySecondary,
    /// Text label in the Sharesheet bubble for small text. Usually 10pt.
    SharesheetBubbleSmall,
    /// A month label that appears in the Calendar view.
    CalendarLabel,
    /// Date text in the Calendar view.
    CalendarDate,
    /// Title and details text label used in search result view. Usually 14 pt.
    SearchResultView,
    /// Big title text label used in search result view. Usually 36 pt.
    SearchResultBigTitle,
    /// Big title superscript text label used in search result view.
    SearchResultBigTitleSuperscript,
    /// Details text label used for inline answer search result view.
    SearchResultViewInlineAnswerDetails,
    /// Label text for search result view categories. Usually 13 pt.
    SearchResultCategoryLabel,
    /// Headline text. Usually 20pt. Never multi-line.
    Headline,
}

/// `ash::AshTextStyle`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AshTextStyle {
    /// Used to strongly draw attention to a section or body of text.
    Highlight,
    /// Text styling specifically for the Chrome OS sharesheet.
    Sharesheet,
    /// Text styling for launcher's search result view.
    Launcher,
    /// Text styling for alert message.
    Alert,
}

/// The text lookup that `GetLineHeight` needs: the height of the font list
/// that `ui::ResourceBundle` makes for `details`.
pub trait FontListHeights {
    /// Returns `ResourceBundle::GetFontListForDetails(details).GetHeight()`.
    fn font_list_height(&self, details: &FontDetails) -> i32;
}

/// `ash::ApplyAshFontStyles`. `style` is `None` for a `views` style.
pub fn apply_ash_font_styles(
    context: AshTextContext,
    style: Option<AshTextStyle>,
    details: &mut FontDetails,
) {
    match context {
        AshTextContext::SearchResultViewInlineAnswerDetails => {}
        AshTextContext::LauncherNudgeLabel => details.size_delta = 1,
        AshTextContext::SharesheetBubbleSmall => details.size_delta = -2,
        AshTextContext::SharesheetBubbleBodySecondary => details.size_delta = 1,
        AshTextContext::SearchResultCategoryLabel => details.size_delta = 1,
        AshTextContext::LauncherButton
        | AshTextContext::SharesheetBubbleBody
        | AshTextContext::CalendarDate
        | AshTextContext::SearchResultView => details.size_delta = 2,
        AshTextContext::SharesheetBubbleTitle => {
            details.typeface = "Google Sans".to_string();
            details.size_delta = 4;
        }
        AshTextContext::TrayPopupButton => details.weight = Weight::Medium,
        AshTextContext::CalendarLabel => details.size_delta = 6,
        AshTextContext::HeadlineOversized => details.size_delta = 15,
        AshTextContext::SearchResultBigTitle => details.size_delta = 24,
        AshTextContext::SearchResultBigTitleSuperscript => details.size_delta = 6,
        AshTextContext::Headline => details.size_delta = 8,
    }
    match style {
        Some(AshTextStyle::Highlight) => details.weight = Weight::Bold,
        Some(AshTextStyle::Sharesheet) => {
            debug_assert!(matches!(
                context,
                AshTextContext::SharesheetBubbleTitle
                    | AshTextContext::SharesheetBubbleBody
                    | AshTextContext::SharesheetBubbleBodySecondary
                    | AshTextContext::SharesheetBubbleSmall
            ));
            details.weight = Weight::Medium;
        }
        // The default font is used for the launcher, as the C++ does.
        Some(AshTextStyle::Launcher) | Some(AshTextStyle::Alert) | None => {}
    }
}

/// `ash::GetLineHeight`. `fonts` looks up the height of the font list of the
/// headline. Returns `None` for contexts without a line height.
pub fn get_line_height(context: AshTextContext, fonts: &dyn FontListHeights) -> Option<i32> {
    match context {
        AshTextContext::Headline => {
            let mut details = FontDetails::new(String::new(), 0, Weight::Normal);
            // The template style is `views::style::STYLE_PRIMARY`, which is not
            // an Ash style, so no Ash style applies.
            apply_ash_font_styles(AshTextContext::Headline, None, &mut details);
            Some(fonts.font_list_height(&details) + 8)
        }
        _ => None,
    }
}

/// `ash::GetColorId`. Only `AshTextStyle::Alert` has a color.
pub fn get_color_id(style: AshTextStyle) -> Option<ColorId> {
    match style {
        AshTextStyle::Alert => Some(COLOR_ALERT_HIGH_SEVERITY),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FixedHeights(i32);

    impl FontListHeights for FixedHeights {
        fn font_list_height(&self, _details: &FontDetails) -> i32 {
            self.0
        }
    }

    fn details() -> FontDetails {
        FontDetails::new(String::new(), 0, Weight::Normal)
    }

    #[test]
    fn size_deltas_per_context() {
        let mut d = details();
        apply_ash_font_styles(AshTextContext::SharesheetBubbleSmall, None, &mut d);
        assert_eq!(d.size_delta, -2);
        let mut d = details();
        apply_ash_font_styles(AshTextContext::CalendarLabel, None, &mut d);
        assert_eq!(d.size_delta, 6);
        let mut d = details();
        apply_ash_font_styles(AshTextContext::SearchResultBigTitle, None, &mut d);
        assert_eq!(d.size_delta, 24);
        let mut d = details();
        apply_ash_font_styles(AshTextContext::Headline, None, &mut d);
        assert_eq!(d.size_delta, 8);
    }

    #[test]
    fn title_sets_typeface_and_weight_comes_from_style() {
        let mut d = details();
        apply_ash_font_styles(
            AshTextContext::SharesheetBubbleTitle,
            Some(AshTextStyle::Sharesheet),
            &mut d,
        );
        assert_eq!(d.typeface, "Google Sans");
        assert_eq!(d.size_delta, 4);
        assert_eq!(d.weight, Weight::Medium);
    }

    #[test]
    fn highlight_is_bold_and_tray_button_is_medium() {
        let mut d = details();
        apply_ash_font_styles(
            AshTextContext::Headline,
            Some(AshTextStyle::Highlight),
            &mut d,
        );
        assert_eq!(d.weight, Weight::Bold);
        let mut d = details();
        apply_ash_font_styles(AshTextContext::TrayPopupButton, None, &mut d);
        assert_eq!(d.weight, Weight::Medium);
        assert_eq!(d.size_delta, 0);
    }

    #[test]
    fn line_height_is_headline_font_list_plus_eight() {
        assert_eq!(
            get_line_height(AshTextContext::Headline, &FixedHeights(20)),
            Some(28)
        );
        assert_eq!(
            get_line_height(AshTextContext::CalendarDate, &FixedHeights(20)),
            None
        );
    }

    #[test]
    fn only_alert_has_a_color() {
        assert_eq!(
            get_color_id(AshTextStyle::Alert),
            Some(COLOR_ALERT_HIGH_SEVERITY)
        );
        assert_eq!(get_color_id(AshTextStyle::Launcher), None);
    }
}
