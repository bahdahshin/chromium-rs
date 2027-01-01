// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/platform/fonts/font_fallback_priority.h`.
//!
//! The enum says how a character is looked up in the fallback fonts: as text,
//! or as emoji in text or emoji presentation, with or without a variation
//! selector.

/// `FontFallbackPriority`. The values are stored as `uint32_t` in C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum FontFallbackPriority {
    /// For regular non-symbols text, normal text fallback in
    /// `FontFallbackIterator`.
    Text = 0,
    /// For emoji in text presentation.
    EmojiText = 1,
    /// For emoji in text presentation with variation selector 15.
    EmojiTextWithVs = 2,
    /// For emoji in emoji presentation.
    EmojiEmoji = 3,
    /// For emoji in emoji presentation with variation selector 16.
    EmojiEmojiWithVs = 4,
    /// Not a valid priority.
    Invalid = 5,
}

impl FontFallbackPriority {
    /// `kMaxEnumValue`: the largest value that can be returned for non-empty
    /// inputs.
    pub const MAX_ENUM_VALUE: Self = Self::EmojiEmojiWithVs;
}

/// `IsNonTextFallbackPriority`.
pub fn is_non_text_fallback_priority(fallback_priority: FontFallbackPriority) -> bool {
    matches!(
        fallback_priority,
        FontFallbackPriority::EmojiText
            | FontFallbackPriority::EmojiEmoji
            | FontFallbackPriority::EmojiTextWithVs
            | FontFallbackPriority::EmojiEmojiWithVs
    )
}

/// `HasVsFallbackPriority`.
pub fn has_vs_fallback_priority(fallback_priority: FontFallbackPriority) -> bool {
    matches!(
        fallback_priority,
        FontFallbackPriority::EmojiTextWithVs | FontFallbackPriority::EmojiEmojiWithVs
    )
}

/// `IsEmojiPresentationEmoji`.
pub fn is_emoji_presentation_emoji(fallback_priority: FontFallbackPriority) -> bool {
    matches!(
        fallback_priority,
        FontFallbackPriority::EmojiEmoji | FontFallbackPriority::EmojiEmojiWithVs
    )
}

/// `IsTextPresentationEmoji`.
pub fn is_text_presentation_emoji(fallback_priority: FontFallbackPriority) -> bool {
    matches!(
        fallback_priority,
        FontFallbackPriority::EmojiText | FontFallbackPriority::EmojiTextWithVs
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_text_priorities_are_the_emoji_ones() {
        assert!(!is_non_text_fallback_priority(FontFallbackPriority::Text));
        assert!(is_non_text_fallback_priority(
            FontFallbackPriority::EmojiText
        ));
        assert!(is_non_text_fallback_priority(
            FontFallbackPriority::EmojiTextWithVs
        ));
        assert!(is_non_text_fallback_priority(
            FontFallbackPriority::EmojiEmoji
        ));
        assert!(is_non_text_fallback_priority(
            FontFallbackPriority::EmojiEmojiWithVs
        ));
        assert!(!is_non_text_fallback_priority(
            FontFallbackPriority::Invalid
        ));
    }

    #[test]
    fn vs_priorities() {
        assert!(!has_vs_fallback_priority(FontFallbackPriority::EmojiText));
        assert!(has_vs_fallback_priority(
            FontFallbackPriority::EmojiTextWithVs
        ));
        assert!(!has_vs_fallback_priority(FontFallbackPriority::EmojiEmoji));
        assert!(has_vs_fallback_priority(
            FontFallbackPriority::EmojiEmojiWithVs
        ));
    }

    #[test]
    fn presentation_priorities() {
        assert!(is_emoji_presentation_emoji(
            FontFallbackPriority::EmojiEmoji
        ));
        assert!(is_emoji_presentation_emoji(
            FontFallbackPriority::EmojiEmojiWithVs
        ));
        assert!(!is_emoji_presentation_emoji(
            FontFallbackPriority::EmojiText
        ));
        assert!(is_text_presentation_emoji(FontFallbackPriority::EmojiText));
        assert!(is_text_presentation_emoji(
            FontFallbackPriority::EmojiTextWithVs
        ));
        assert!(!is_text_presentation_emoji(
            FontFallbackPriority::EmojiEmoji
        ));
    }

    #[test]
    fn max_enum_value_is_the_largest_valid_value() {
        assert_eq!(FontFallbackPriority::MAX_ENUM_VALUE as u32, 4);
        assert_eq!(FontFallbackPriority::Invalid as u32, 5);
    }
}
