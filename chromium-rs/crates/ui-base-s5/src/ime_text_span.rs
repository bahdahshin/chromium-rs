// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui::ImeTextSpan`: a span of composition text with a marker style.
//!
//! The C++ constructor has default arguments. In Rust the defaults are the
//! `Default` value, and a span is built with struct update syntax:
//! `ImeTextSpan { start_offset: 1, ..ImeTextSpan::default() }`.
//! The C++ field `type` is `type_` here.

use third_party_api::skia::Color;

/// `SK_ColorTRANSPARENT`.
const TRANSPARENT: Color = third_party_api::skia::COLOR_TRANSPARENT;

/// `ImeTextSpan::Type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImeTextSpanType {
    /// A composition marker.
    #[default]
    Composition,
    /// A suggestion marker that is not cleared after the user picks a
    /// replacement.
    Suggestion,
    /// A suggestion marker that is cleared after the user picks a replacement,
    /// and ignored where spell checking is disabled.
    MisspellingSuggestion,
    /// An autocorrect marker that is not cleared by itself.
    Autocorrect,
    /// A grammar marker that is not cleared by itself.
    GrammarSuggestion,
}

/// `ImeTextSpan::Thickness`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImeTextSpanThickness {
    #[default]
    None,
    Thin,
    Thick,
}

/// `ImeTextSpan::UnderlineStyle`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImeTextSpanUnderlineStyle {
    #[default]
    None,
    Solid,
    Dot,
    Dash,
    Squiggle,
}

/// `ui::ImeTextSpan`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImeTextSpan {
    pub type_: ImeTextSpanType,
    pub start_offset: usize,
    pub end_offset: usize,
    pub underline_color: Color,
    pub thickness: ImeTextSpanThickness,
    pub underline_style: ImeTextSpanUnderlineStyle,
    pub text_color: Color,
    pub background_color: Color,
    pub suggestion_highlight_color: Color,
    pub remove_on_finish_composing: bool,
    pub interim_char_selection: bool,
    pub suggestions: Vec<String>,
    pub should_hide_suggestion_menu: bool,
}

impl Default for ImeTextSpan {
    /// The default constructor of the C++ class.
    fn default() -> Self {
        Self {
            type_: ImeTextSpanType::Composition,
            start_offset: 0,
            end_offset: 0,
            underline_color: TRANSPARENT,
            thickness: ImeTextSpanThickness::Thin,
            underline_style: ImeTextSpanUnderlineStyle::Solid,
            text_color: TRANSPARENT,
            background_color: TRANSPARENT,
            suggestion_highlight_color: TRANSPARENT,
            remove_on_finish_composing: false,
            interim_char_selection: false,
            suggestions: Vec::new(),
            should_hide_suggestion_menu: false,
        }
    }
}

/// `ui::ImeTextSpans`.
pub type ImeTextSpans = Vec<ImeTextSpan>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_cpp_constructor() {
        let span = ImeTextSpan::default();
        assert_eq!(span.type_, ImeTextSpanType::Composition);
        assert_eq!(span.start_offset, 0);
        assert_eq!(span.end_offset, 0);
        assert_eq!(span.underline_color, TRANSPARENT);
        assert_eq!(span.thickness, ImeTextSpanThickness::Thin);
        assert_eq!(span.underline_style, ImeTextSpanUnderlineStyle::Solid);
        assert_eq!(span.text_color, TRANSPARENT);
        assert_eq!(span.background_color, TRANSPARENT);
        assert_eq!(span.suggestion_highlight_color, TRANSPARENT);
        assert!(!span.remove_on_finish_composing);
        assert!(!span.interim_char_selection);
        assert!(span.suggestions.is_empty());
        assert!(!span.should_hide_suggestion_menu);
    }

    #[test]
    fn copy_and_equality_compare_every_field() {
        let span = ImeTextSpan {
            type_: ImeTextSpanType::MisspellingSuggestion,
            start_offset: 2,
            end_offset: 5,
            suggestions: vec!["a".to_owned()],
            ..ImeTextSpan::default()
        };
        let copy = span.clone();
        assert_eq!(span, copy);
        let changed = ImeTextSpan {
            should_hide_suggestion_menu: true,
            ..copy
        };
        assert_ne!(span, changed);
    }
}
