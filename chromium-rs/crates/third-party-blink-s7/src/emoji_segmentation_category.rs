// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/platform/text/emoji_segmentation_category.h`.
//!
//! The categories must match those of the emoji segmenter's scanner, which is
//! generated code. The C++ comparison operators with a `uint8_t` are kept as
//! methods, since Rust's operators take the same type on both sides.

/// `EmojiSegmentationCategory`: the category of a character for the emoji
/// segmenter. The values are `uint8_t` in C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum EmojiSegmentationCategory {
    Emoji = 0,
    EmojiTextPresentation = 1,
    EmojiEmojiPresentation = 2,
    EmojiModifierBase = 3,
    EmojiModifier = 4,
    EmojiVsBase = 5,
    RegionalIndicator = 6,
    KeycapBase = 7,
    CombiningEnclosingKeycap = 8,
    CombiningEnclosingCircleBackslash = 9,
    Zwj = 10,
    Vs15 = 11,
    Vs16 = 12,
    TagBase = 13,
    TagSequence = 14,
    TagTerm = 15,
    /// `kMaxCategory`.
    MaxCategory = 16,
    /// `kInvalidCacheEntry`.
    InvalidCacheEntry = 17,
}

impl EmojiSegmentationCategory {
    /// The value of the category, as a `uint8_t`.
    pub fn value(self) -> u8 {
        self as u8
    }

    /// `operator<(EmojiSegmentationCategory, uint8_t)`.
    pub fn lt_u8(self, b: u8) -> bool {
        self.value() < b
    }

    /// `operator>(EmojiSegmentationCategory, uint8_t)`.
    pub fn gt_u8(self, b: u8) -> bool {
        self.value() > b
    }

    /// `operator<=(EmojiSegmentationCategory, uint8_t)`.
    pub fn le_u8(self, b: u8) -> bool {
        self.value() <= b
    }

    /// `operator-(EmojiSegmentationCategory, uint8_t)`. The C++ difference is
    /// computed as an `int` and converted back to `uint8_t`, which wraps around.
    pub fn sub_u8(self, b: u8) -> u8 {
        self.value().wrapping_sub(b)
    }
}

/// `operator<=(uint8_t, EmojiSegmentationCategory)`.
pub fn u8_le_category(a: u8, b: EmojiSegmentationCategory) -> bool {
    a <= b.value()
}

/// `IsEmojiPresentationCategory`: whether a string with characters of this
/// category may produce emoji presentation, and so must be run through the
/// Ragel emoji presentation scanner.
pub fn is_emoji_presentation_category(emoji: EmojiSegmentationCategory) -> bool {
    emoji != EmojiSegmentationCategory::MaxCategory
        && emoji != EmojiSegmentationCategory::KeycapBase
        && emoji != EmojiSegmentationCategory::EmojiTextPresentation
        && emoji != EmojiSegmentationCategory::Vs15
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comparisons_with_u8() {
        let category = EmojiSegmentationCategory::EmojiModifier;
        assert!(category.lt_u8(5));
        assert!(!category.lt_u8(4));
        assert!(category.gt_u8(3));
        assert!(!category.gt_u8(4));
        assert!(category.le_u8(4));
        assert!(!category.le_u8(3));
        assert!(u8_le_category(4, category));
        assert!(!u8_le_category(5, category));
    }

    #[test]
    fn difference_with_u8_wraps_like_uint8() {
        assert_eq!(EmojiSegmentationCategory::TagTerm.sub_u8(5), 10);
        assert_eq!(EmojiSegmentationCategory::Emoji.sub_u8(1), 255);
    }

    #[test]
    fn presentation_categories() {
        assert!(is_emoji_presentation_category(
            EmojiSegmentationCategory::Emoji
        ));
        assert!(is_emoji_presentation_category(
            EmojiSegmentationCategory::Zwj
        ));
        assert!(!is_emoji_presentation_category(
            EmojiSegmentationCategory::MaxCategory
        ));
        assert!(!is_emoji_presentation_category(
            EmojiSegmentationCategory::KeycapBase
        ));
        assert!(!is_emoji_presentation_category(
            EmojiSegmentationCategory::EmojiTextPresentation
        ));
        assert!(!is_emoji_presentation_category(
            EmojiSegmentationCategory::Vs15
        ));
        assert!(is_emoji_presentation_category(
            EmojiSegmentationCategory::Vs16
        ));
    }

    #[test]
    fn values_match_the_segmenter() {
        assert_eq!(EmojiSegmentationCategory::TagTerm.value(), 15);
        assert_eq!(EmojiSegmentationCategory::MaxCategory.value(), 16);
        assert_eq!(EmojiSegmentationCategory::InvalidCacheEntry.value(), 17);
    }
}
