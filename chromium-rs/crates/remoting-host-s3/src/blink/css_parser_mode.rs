// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/core/css/parser/css_parser_mode.h`.

/// `CSSParserMode`: the mode in which a CSS string is parsed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum CSSParserMode {
    HtmlStandardMode,
    HtmlQuirksMode,
    /// SVG attributes are parsed in quirks mode, but the rules differ a little.
    SvgAttributeMode,
    /// @font-face rules are tagged, so that CSSOM edits do not treat them as
    /// style rules.
    CssFontFaceRuleMode,
    /// @keyframes rules are tagged, so that CSSOM edits do not allow setting
    /// animation-* in their keyframes.
    CssKeyframeRuleMode,
    /// @property rules are tagged, so that edits through the inspector do not
    /// treat them as style rules.
    CssPropertyRuleMode,
    /// @font-palette-values rules are tagged, so that edits through the
    /// inspector do not treat them as style rules.
    CssFontPaletteValuesRuleMode,
    /// @position-try rules have limits on what they allow, also through CSSOM
    /// edits.
    CssPositionTryRuleMode,
    /// Within @function rules, only the 'result' descriptor and the local
    /// variables are allowed.
    CssFunctionDescriptorsMode,
    /// @counter-style rules are tagged, so that edits through the inspector do
    /// not treat them as style rules.
    CssCounterStyleRuleMode,
    /// User agent style sheets are parsed in standards mode, and they also
    /// allow internal properties and values.
    UaSheetMode,
}

/// The number of `CSSParserMode` values. `kNumCSSParserModes` in the C++.
pub const NUM_CSS_PARSER_MODES: usize = 11;

/// Whether `mode` is quirks mode.
pub fn is_quirks_mode_behavior(mode: CSSParserMode) -> bool {
    mode == CSSParserMode::HtmlQuirksMode
}

/// Whether `mode` is the user agent style sheet mode.
pub fn is_ua_sheet_behavior(mode: CSSParserMode) -> bool {
    mode == CSSParserMode::UaSheetMode
}

/// Whether the use counters count parsing in `mode`. The user agent style
/// sheet is not counted.
pub fn is_use_counter_enabled_for_mode(mode: CSSParserMode) -> bool {
    mode != CSSParserMode::UaSheetMode
}

/// Whether property parsing is deferred.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CSSDeferPropertyParsing {
    No,
    Yes,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quirks_and_ua_sheet_predicates() {
        assert!(is_quirks_mode_behavior(CSSParserMode::HtmlQuirksMode));
        assert!(!is_quirks_mode_behavior(CSSParserMode::HtmlStandardMode));
        assert!(is_ua_sheet_behavior(CSSParserMode::UaSheetMode));
        assert!(!is_use_counter_enabled_for_mode(CSSParserMode::UaSheetMode));
        assert!(is_use_counter_enabled_for_mode(
            CSSParserMode::SvgAttributeMode
        ));
        assert_eq!(11, NUM_CSS_PARSER_MODES);
    }
}
