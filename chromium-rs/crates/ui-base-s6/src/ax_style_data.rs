// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui::AXStyleData`: the style ranges of the text of an accessibility node.
//! Port of `ui/accessibility/platform/ax_style_data.{h,cc}`.
//!
//! Strings that the C++ keeps as `std::u16string` are `Vec<u16>`, and the
//! `std::string` keys are `Vec<u8>`. The float keys of `text_sizes` are
//! [`FloatKey`]s, which compare the bits of the value.

use std::collections::HashMap;
use std::hash::Hash;

use chromium_mojom::ui::accessibility::ax_enums::{TextPosition, TextStyle};

/// Pairs of start and end indices.
pub type RangePairs = Vec<(i32, i32)>;

/// A float used as a map key. Zero and negative zero are the same key, as they
/// are in the C++ map. NaN is the same key as NaN with the same bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FloatKey(u32);

impl FloatKey {
    /// Makes the key for `value`.
    pub fn new(value: f32) -> Self {
        if value == 0.0 {
            Self(0)
        } else {
            Self(value.to_bits())
        }
    }

    /// The value of the key.
    pub fn value(self) -> f32 {
        f32::from_bits(self.0)
    }
}

/// `ui::AXStyleData`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AXStyleData {
    /// Suggestions, with the suggestion text as the key.
    pub suggestions: Option<HashMap<Vec<u16>, RangePairs>>,
    /// Links with the target url as the map key.
    pub links: Option<HashMap<Vec<u16>, RangePairs>>,
    pub text_sizes: Option<HashMap<FloatKey, RangePairs>>,
    pub text_styles: Option<HashMap<TextStyle, RangePairs>>,
    pub text_positions: Option<HashMap<TextPosition, RangePairs>>,
    pub foreground_colors: Option<HashMap<i32, RangePairs>>,
    pub background_colors: Option<HashMap<i32, RangePairs>>,
    pub font_families: Option<HashMap<Vec<u8>, RangePairs>>,
    pub locales: Option<HashMap<Vec<u8>, RangePairs>>,
}

impl AXStyleData {
    /// Adds a range with the given value to `field`. `start` must be less
    /// than or equal to `end`. The indices may be negative, for temporary
    /// negative intermediate values. The caller makes sure that the indices
    /// are not negative when they are used. The new range is appended to the
    /// value's ranges: nothing is sorted, merged or deduplicated.
    ///
    /// # Panics
    ///
    /// Panics if `start` is greater than `end`.
    pub fn add_range<K: Eq + Hash>(
        field: &mut Option<HashMap<K, RangePairs>>,
        value: K,
        start: i32,
        end: i32,
    ) {
        assert!(start <= end, "start must be less than or equal to end");
        field
            .get_or_insert_with(HashMap::new)
            .entry(value)
            .or_default()
            .push((start, end));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ranges(pairs: &[(i32, i32)]) -> RangePairs {
        pairs.to_vec()
    }

    #[test]
    fn add_range_all_fields() {
        let mut style_data = AXStyleData::default();

        AXStyleData::add_range(&mut style_data.suggestions, Vec::new(), 5, 10);
        let expected = HashMap::from([(Vec::new(), ranges(&[(5, 10)]))]);
        assert_eq!(style_data.suggestions, Some(expected));

        let example: Vec<u16> = "example.com".encode_utf16().collect();
        let other: Vec<u16> = "other.com".encode_utf16().collect();
        AXStyleData::add_range(&mut style_data.links, example.clone(), 8, 12);
        AXStyleData::add_range(&mut style_data.links, other.clone(), 3, 7);
        let expected = HashMap::from([(example, ranges(&[(8, 12)])), (other, ranges(&[(3, 7)]))]);
        assert_eq!(style_data.links, Some(expected));

        AXStyleData::add_range(&mut style_data.text_sizes, FloatKey::new(24.0), 15, 20);
        AXStyleData::add_range(&mut style_data.text_sizes, FloatKey::new(24.0), 18, 23);
        let expected = HashMap::from([(FloatKey::new(24.0), ranges(&[(15, 20), (18, 23)]))]);
        assert_eq!(style_data.text_sizes, Some(expected));

        AXStyleData::add_range(&mut style_data.text_styles, TextStyle::kBold, 5, 10);
        AXStyleData::add_range(&mut style_data.text_styles, TextStyle::kItalic, 10, 20);
        let expected = HashMap::from([
            (TextStyle::kBold, ranges(&[(5, 10)])),
            (TextStyle::kItalic, ranges(&[(10, 20)])),
        ]);
        assert_eq!(style_data.text_styles, Some(expected));

        AXStyleData::add_range(
            &mut style_data.text_positions,
            TextPosition::kSuperscript,
            5,
            10,
        );
        let expected = HashMap::from([(TextPosition::kSuperscript, ranges(&[(5, 10)]))]);
        assert_eq!(style_data.text_positions, Some(expected));

        AXStyleData::add_range(
            &mut style_data.foreground_colors,
            0xFF0000FFu32 as i32,
            5,
            10,
        );
        AXStyleData::add_range(
            &mut style_data.foreground_colors,
            0xFF000000u32 as i32,
            10,
            20,
        );
        AXStyleData::add_range(
            &mut style_data.foreground_colors,
            0xFF0000FFu32 as i32,
            20,
            30,
        );
        let expected = HashMap::from([
            (0xFF0000FFu32 as i32, ranges(&[(5, 10), (20, 30)])),
            (0xFF000000u32 as i32, ranges(&[(10, 20)])),
        ]);
        assert_eq!(style_data.foreground_colors, Some(expected));

        let red = 0xFFFF0000u32 as i32;
        AXStyleData::add_range(&mut style_data.background_colors, red, 5, 20);
        AXStyleData::add_range(&mut style_data.background_colors, red, 20, 30);
        AXStyleData::add_range(&mut style_data.background_colors, red, 10, 10);
        let expected = HashMap::from([(red, ranges(&[(5, 20), (20, 30), (10, 10)]))]);
        assert_eq!(style_data.background_colors, Some(expected));

        AXStyleData::add_range(&mut style_data.font_families, b"Serif".to_vec(), 5, 10);
        let expected = HashMap::from([(b"Serif".to_vec(), ranges(&[(5, 10)]))]);
        assert_eq!(style_data.font_families, Some(expected));

        AXStyleData::add_range(&mut style_data.locales, b"zh-TW".to_vec(), 5, 10);
        let expected = HashMap::from([(b"zh-TW".to_vec(), ranges(&[(5, 10)]))]);
        assert_eq!(style_data.locales, Some(expected));
    }

    #[test]
    fn add_range() {
        let mut style_data = AXStyleData::default();
        AXStyleData::add_range(&mut style_data.text_sizes, FloatKey::new(24.0), 10, 20);
        AXStyleData::add_range(&mut style_data.text_sizes, FloatKey::new(24.0), 30, 40);
        let expected = HashMap::from([(FloatKey::new(24.0), ranges(&[(10, 20), (30, 40)]))]);
        assert_eq!(style_data.text_sizes, Some(expected));
    }

    #[test]
    fn add_range_empty_range() {
        let mut style_data = AXStyleData::default();
        AXStyleData::add_range(&mut style_data.text_sizes, FloatKey::new(24.0), 10, 10);
        let expected = HashMap::from([(FloatKey::new(24.0), ranges(&[(10, 10)]))]);
        assert_eq!(style_data.text_sizes, Some(expected));
    }

    #[test]
    fn add_range_same_range() {
        let mut style_data = AXStyleData::default();
        AXStyleData::add_range(&mut style_data.text_sizes, FloatKey::new(24.0), 10, 20);
        AXStyleData::add_range(&mut style_data.text_sizes, FloatKey::new(24.0), 10, 20);
        let expected = HashMap::from([(FloatKey::new(24.0), ranges(&[(10, 20), (10, 20)]))]);
        assert_eq!(style_data.text_sizes, Some(expected));
    }

    #[test]
    fn add_range_consecutive_ranges() {
        let mut style_data = AXStyleData::default();
        AXStyleData::add_range(&mut style_data.text_sizes, FloatKey::new(24.0), 10, 20);
        AXStyleData::add_range(&mut style_data.text_sizes, FloatKey::new(24.0), 20, 30);
        let expected = HashMap::from([(FloatKey::new(24.0), ranges(&[(10, 20), (20, 30)]))]);
        assert_eq!(style_data.text_sizes, Some(expected));
    }

    #[test]
    fn add_range_overlapping_ranges() {
        let mut style_data = AXStyleData::default();
        AXStyleData::add_range(&mut style_data.text_sizes, FloatKey::new(24.0), 10, 30);
        AXStyleData::add_range(&mut style_data.text_sizes, FloatKey::new(24.0), 20, 40);
        let expected = HashMap::from([(FloatKey::new(24.0), ranges(&[(10, 30), (20, 40)]))]);
        assert_eq!(style_data.text_sizes, Some(expected));
    }

    #[test]
    #[should_panic]
    fn add_range_start_after_end_panics() {
        let mut style_data = AXStyleData::default();
        AXStyleData::add_range(&mut style_data.text_sizes, FloatKey::new(24.0), 11, 10);
    }
}
