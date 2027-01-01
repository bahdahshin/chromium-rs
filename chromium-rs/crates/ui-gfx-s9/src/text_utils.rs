// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/text_utils.h` and `text_utils.cc`: accelerator removal, word
//! boundaries, string size and the font-based alignment helpers.
//!
//! The C++ asks ICU for the general category of a code point (`u_charType`)
//! and asks the text layout for the width of a string. Neither is in the tree
//! as a crate, so both are traits ([`CharTypes`] and [`StringWidth`]) that the
//! caller supplies. `base::i18n::IsRTL()` is a parameter of
//! [`maybe_flip_for_rtl`]. The UTF-16 iterator of `base::i18n` is written here
//! as a private helper, because no crate has it.
//!
//! `GetStringWidth` and `GetStringWidthF` are declared in the header, but their
//! definitions are not in `text_utils.cc`, so they are not ported here. The
//! width comes from [`StringWidth::get_string_width`].

use ui_gfx_s1::geometry::insets::Insets;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::font_list::FontList;
use ui_gfx_s6::text_constants::HorizontalAlignment;

/// The general categories of `u_charType` that this file looks at. Every other
/// category is [`CharType::Other`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CharType {
    /// `U_NON_SPACING_MARK` (Mn).
    NonSpacingMark,
    /// `U_ENCLOSING_MARK` (Me).
    EnclosingMark,
    /// `U_COMBINING_SPACING_MARK` (Mc).
    CombiningSpacingMark,
    /// `U_SPACE_SEPARATOR` (Zs).
    SpaceSeparator,
    /// `U_LINE_SEPARATOR` (Zl).
    LineSeparator,
    /// `U_PARAGRAPH_SEPARATOR` (Zp).
    ParagraphSeparator,
    /// `U_CONTROL_CHAR` (Cc). This includes code point 0.
    ControlChar,
    /// Any other general category.
    Other,
}

/// `u_charType`: the general category of a code point.
pub trait CharTypes {
    fn char_type(&self, c: i32) -> CharType;
}

/// The text layout calls that this file makes.
pub trait StringWidth {
    /// `GetStringWidth`: the width of `text` in `font_list`, in pixels.
    fn get_string_width<F: FontList + ?Sized>(&self, text: &[u16], font_list: &F) -> i32;
}

const ACCELERATOR_CHAR: i32 = '&' as i32;
const OPEN_PARENTHESIS_CHAR: i32 = '(' as i32;
const CLOSE_PARENTHESIS_CHAR: i32 = ')' as i32;

fn is_lead(unit: u16) -> bool {
    (0xD800..=0xDBFF).contains(&unit)
}

fn is_trail(unit: u16) -> bool {
    (0xDC00..=0xDFFF).contains(&unit)
}

fn combine(lead: u16, trail: u16) -> i32 {
    ((i32::from(lead) - 0xD800) << 10) + (i32::from(trail) - 0xDC00) + 0x1_0000
}

/// `CBU16_NEXT` with start 0: the code point at `i` and the index after it.
/// Returns `(0, i)` past the end.
fn next_code_point(s: &[u16], i: usize) -> (i32, usize) {
    let Some(&lead) = s.get(i) else {
        return (0, i);
    };
    if is_lead(lead) {
        if let Some(&trail) = s.get(i + 1) {
            if is_trail(trail) {
                return (combine(lead, trail), i + 2);
            }
        }
    }
    (i32::from(lead), i + 1)
}

/// `CBU16_PREV` with start 0: the code point that ends before `i`, and its
/// starting index. `i` must be greater than 0.
fn previous_code_point(s: &[u16], i: usize) -> (i32, usize) {
    let j = i - 1;
    let c = s.get(j).copied().unwrap_or(0);
    if is_trail(c) && j > 0 {
        if let Some(&lead) = s.get(j - 1) {
            if is_lead(lead) {
                return (combine(lead, c), j - 1);
            }
        }
    }
    (i32::from(c), j)
}

/// `CBU16_SET_CP_START`: moves `i` back onto the start of its code point.
fn set_cp_start(s: &[u16], i: usize) -> usize {
    if i > 0 && i < s.len() {
        if let (Some(&lead), Some(&trail)) = (s.get(i - 1), s.get(i)) {
            if is_trail(trail) && is_lead(lead) {
                return i - 1;
            }
        }
    }
    i
}

/// `CBU16_SET_CP_LIMIT`: moves `i` forward to the limit of its code point.
fn set_cp_limit(s: &[u16], i: usize) -> usize {
    if i > 0 && i < s.len() {
        if let (Some(&lead), Some(&trail)) = (s.get(i - 1), s.get(i)) {
            if is_lead(lead) && is_trail(trail) {
                return i + 1;
            }
        }
    }
    i
}

/// `base::i18n::UTF16CharIterator`, without the offset that no caller of this
/// file reads.
struct Utf16CharIterator<'a> {
    s: &'a [u16],
    array_pos: usize,
    next_pos: usize,
    char_: i32,
}

impl<'a> Utf16CharIterator<'a> {
    fn at(s: &'a [u16], initial_pos: usize) -> Self {
        let mut it = Self {
            s,
            array_pos: initial_pos,
            next_pos: initial_pos,
            char_: 0,
        };
        if initial_pos < s.len() {
            it.read_char();
        }
        it
    }

    /// `UTF16CharIterator::LowerBound`: starts on the code point at `index`, or
    /// on the one before when `index` is the trail half of a pair.
    fn lower_bound(s: &'a [u16], index: usize) -> Self {
        Self::at(s, set_cp_start(s, index))
    }

    /// `UTF16CharIterator::UpperBound`: starts on the code point at `index`, or
    /// on the one after when `index` is the trail half of a pair.
    fn upper_bound(s: &'a [u16], index: usize) -> Self {
        Self::at(s, set_cp_limit(s, index))
    }

    fn read_char(&mut self) {
        let (c, next) = next_code_point(self.s, self.next_pos);
        self.char_ = c;
        self.next_pos = next;
    }

    fn array_pos(&self) -> usize {
        self.array_pos
    }

    fn get(&self) -> i32 {
        self.char_
    }

    fn start(&self) -> bool {
        self.array_pos == 0
    }

    fn end(&self) -> bool {
        self.array_pos == self.s.len()
    }

    /// `NextCodePoint`: 0 when the current code point is the last one.
    fn next_code_point(&self) -> i32 {
        if self.next_pos >= self.s.len() {
            return 0;
        }
        next_code_point(self.s, self.next_pos).0
    }

    /// `PreviousCodePoint`: 0 at the start.
    fn previous_code_point(&self) -> i32 {
        if self.array_pos == 0 {
            return 0;
        }
        previous_code_point(self.s, self.array_pos).0
    }

    fn advance(&mut self) -> bool {
        if self.array_pos >= self.s.len() {
            return false;
        }
        self.array_pos = self.next_pos;
        if self.next_pos < self.s.len() {
            self.read_char();
        }
        true
    }

    fn rewind(&mut self) -> bool {
        if self.array_pos == 0 {
            return false;
        }
        self.next_pos = self.array_pos;
        let (c, pos) = previous_code_point(self.s, self.array_pos);
        self.char_ = c;
        self.array_pos = pos;
        true
    }
}

/// `IsCombiningMark`: a non-spacing, enclosing or combining spacing mark.
fn is_combining_mark(types: &impl CharTypes, c: i32) -> bool {
    matches!(
        types.char_type(c),
        CharType::NonSpacingMark | CharType::EnclosingMark | CharType::CombiningSpacingMark
    )
}

/// `IsSpace`: a space, line or paragraph separator, or a control character.
/// The NUL character is not a space.
fn is_space(types: &impl CharTypes, c: i32) -> bool {
    if c == 0 {
        return false;
    }
    matches!(
        types.char_type(c),
        CharType::SpaceSeparator
            | CharType::LineSeparator
            | CharType::ParagraphSeparator
            | CharType::ControlChar
    )
}

/// `RemoveAcceleratorChar`. With `full_removal`, a CJK-style accelerator such as
/// "(&x)" is removed with the ampersand. Otherwise the position and span of the
/// last escaped character are reported, and nothing is removed from them.
fn remove_accelerator_char(
    full_removal: bool,
    s: &[u16],
    accelerated_char_pos: Option<&mut i32>,
    accelerated_char_span: Option<&mut i32>,
) -> Vec<u16> {
    // The states of a state machine looking for a CJK-style accelerator (i.e.
    // "(&x)"). `cjk_state` proceeds up from `FoundNothing` through these
    // states, resetting either when it sees a complete accelerator, or gives
    // up because the current character does not match.
    #[derive(Clone, Copy, PartialEq)]
    enum CjkState {
        Nothing,
        OpenParen,
        AcceleratorChar,
        Accelerator,
    }

    let mut escaped = false;
    let mut last_char_pos: i32 = -1;
    let mut last_char_span: i32 = 0;
    let mut cjk_state = CjkState::Nothing;
    let mut pre_cjk_size: usize = 0;
    let mut accelerator_removed: Vec<u16> = Vec::with_capacity(s.len());

    let mut chars = Utf16CharIterator::lower_bound(s, 0);
    while !chars.end() {
        let c = chars.get();
        let array_pos = chars.array_pos();
        chars.advance();

        if full_removal {
            if cjk_state == CjkState::Nothing && c == OPEN_PARENTHESIS_CHAR {
                pre_cjk_size = array_pos;
                cjk_state = CjkState::OpenParen;
            } else if cjk_state == CjkState::OpenParen && c == ACCELERATOR_CHAR {
                cjk_state = CjkState::AcceleratorChar;
            } else if cjk_state == CjkState::AcceleratorChar {
                // Accept any character as the accelerator.
                cjk_state = CjkState::Accelerator;
            } else if cjk_state == CjkState::Accelerator && c == CLOSE_PARENTHESIS_CHAR {
                cjk_state = CjkState::Nothing;
                accelerator_removed.truncate(pre_cjk_size);
                pre_cjk_size = 0;
                escaped = false;
                continue;
            } else {
                cjk_state = CjkState::Nothing;
            }
        }

        if c != ACCELERATOR_CHAR || escaped {
            let span = chars.array_pos() - array_pos;
            if escaped && c != ACCELERATOR_CHAR {
                last_char_pos = accelerator_removed.len() as i32;
                last_char_span = span as i32;
            }
            // The code point is one or two units of `s`, starting at
            // `array_pos`. Units past the end are not copied.
            for i in 0..span {
                if let Some(&unit) = s.get(array_pos + i) {
                    accelerator_removed.push(unit);
                }
            }
            escaped = false;
        } else {
            escaped = true;
        }
    }

    if !full_removal {
        if let Some(pos) = accelerated_char_pos {
            *pos = last_char_pos;
        }
        if let Some(span) = accelerated_char_span {
            *span = last_char_span;
        }
    }

    accelerator_removed
}

/// `LocateAndRemoveAcceleratorChar`: removes the ampersands that mark an
/// accelerator. The position and span of the accelerated character, in UTF-16
/// units, are written to the two outputs when they are given.
pub fn locate_and_remove_accelerator_char(
    s: &[u16],
    accelerated_char_pos: Option<&mut i32>,
    accelerated_char_span: Option<&mut i32>,
) -> Vec<u16> {
    remove_accelerator_char(false, s, accelerated_char_pos, accelerated_char_span)
}

/// `RemoveAccelerator`: removes the ampersands and the CJK-style accelerators.
pub fn remove_accelerator(s: &[u16]) -> Vec<u16> {
    remove_accelerator_char(true, s, None, None)
}

/// `FindValidBoundaryBefore`: the index of the code point boundary at or before
/// `index`, moved past combining marks. With `trim_whitespace`, spaces before
/// it are skipped too.
pub fn find_valid_boundary_before(
    types: &impl CharTypes,
    text: &[u16],
    index: usize,
    trim_whitespace: bool,
) -> usize {
    let mut it = Utf16CharIterator::lower_bound(text, index);

    // First, move left until we're positioned on a code point that is not a
    // combining mark.
    while !it.start() && is_combining_mark(types, it.get()) {
        it.rewind();
    }

    // Next, maybe trim whitespace to the left of the current position.
    if trim_whitespace {
        while !it.start() && is_space(types, it.previous_code_point()) {
            it.rewind();
        }
    }

    it.array_pos()
}

/// `FindValidBoundaryAfter`: the index of the code point boundary at or after
/// `index`, moved past combining marks. With `trim_whitespace`, spaces after it
/// are skipped too, unless a combining mark follows the space.
pub fn find_valid_boundary_after(
    types: &impl CharTypes,
    text: &[u16],
    index: usize,
    trim_whitespace: bool,
) -> usize {
    let mut it = Utf16CharIterator::upper_bound(text, index);

    // First, move right until we're positioned on a code point that is not a
    // combining mark.
    while !it.end() && is_combining_mark(types, it.get()) {
        it.advance();
    }

    // Next, maybe trim space at the current position. A mark combining with a
    // space is renderable, so spaces before a combining mark are not trimmed.
    if trim_whitespace {
        while !it.end()
            && is_space(types, it.get())
            && !is_combining_mark(types, it.next_code_point())
        {
            it.advance();
        }
    }

    it.array_pos()
}

/// `MaybeFlipForRTL`: left and right swap in a right-to-left locale. The
/// caller passes `base::i18n::IsRTL()` as `is_rtl`.
pub fn maybe_flip_for_rtl(is_rtl: bool, alignment: HorizontalAlignment) -> HorizontalAlignment {
    if is_rtl {
        match alignment {
            HorizontalAlignment::AlignLeft => return HorizontalAlignment::AlignRight,
            HorizontalAlignment::AlignRight => return HorizontalAlignment::AlignLeft,
            _ => {}
        }
    }
    alignment
}

/// `GetStringSize`: the width of `text` and the height of `font_list`.
pub fn get_string_size<W: StringWidth, F: FontList + ?Sized>(
    widths: &W,
    text: &[u16],
    font_list: &F,
) -> Size {
    Size::new(
        widths.get_string_width(text, font_list),
        font_list.get_height(),
    )
}

/// `AdjustVisualBorderForFont`: shrinks the top and bottom of the padding by
/// the space that the font has above the capitals and below the baseline. The
/// result is never negative.
pub fn adjust_visual_border_for_font<F: FontList + ?Sized>(
    font_list: &F,
    desired_visual_padding: &Insets,
) -> Insets {
    let mut result = *desired_visual_padding;
    let baseline = font_list.get_baseline();
    let leading_space = baseline - font_list.get_cap_height();
    let descender = font_list.get_height() - baseline;
    result.set_top(0.max(result.top() - leading_space));
    result.set_bottom(0.max(result.bottom() - descender));
    result
}

/// `GetFontCapHeightCenterOffset`: the vertical offset that centers the capitals
/// of `to_center` on those of `original_font`. `original_font` is assumed to
/// start at zero.
pub fn get_font_cap_height_center_offset<A: FontList + ?Sized, B: FontList + ?Sized>(
    original_font: &A,
    to_center: &B,
) -> i32 {
    let original_cap_height = original_font.get_cap_height();
    let original_cap_leading = original_font.get_baseline() - original_cap_height;
    let to_center_cap_height = to_center.get_cap_height();
    let to_center_leading = to_center.get_baseline() - to_center_cap_height;

    let cap_height_diff = original_cap_height - to_center_cap_height;
    // `base::ClampRound` of a float: rounds half away from zero, and clamps.
    let new_cap_top = original_cap_leading + (cap_height_diff as f32 / 2.0f32).round() as i32;
    let new_top = new_cap_top - to_center_leading;

    // Since we assume the old font starts at zero, the new top is the adjustment.
    new_top
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use ui_gfx_s2::font::{font_style, Font, PlatformFont, Weight};
    use ui_gfx_s2::font_render_params::FontRenderParams;

    use super::*;

    /// A font whose metrics follow its size: the height is `size * 4 / 3`,
    /// the baseline is `size` and the cap height is `size * 3 / 4`. So the
    /// baseline is above the capitals and above the descender, as the tests
    /// assume of the default font.
    #[derive(Debug)]
    struct FakePlatformFont {
        size: i32,
        style: i32,
        weight: Weight,
        params: FontRenderParams,
    }

    impl PlatformFont for FakePlatformFont {
        fn derive_font(&self, size_delta: i32, style: i32, weight: Weight) -> Font {
            Font::from_platform_font(Rc::new(FakePlatformFont {
                size: self.size + size_delta,
                style,
                weight,
                params: FontRenderParams::default(),
            }))
        }
        fn get_height(&self) -> i32 {
            self.size * 4 / 3
        }
        fn get_baseline(&self) -> i32 {
            self.size
        }
        fn get_cap_height(&self) -> i32 {
            self.size * 3 / 4
        }
        fn get_expected_text_width(&self, length: i32) -> i32 {
            length * 6
        }
        fn get_style(&self) -> i32 {
            self.style
        }
        fn get_font_name(&self) -> &str {
            "fake"
        }
        fn get_actual_font_name(&self) -> String {
            "fake".to_string()
        }
        fn get_actual_font_names(&self) -> Vec<String> {
            vec!["fake".to_string()]
        }
        fn get_font_size(&self) -> i32 {
            self.size
        }
        fn get_weight(&self) -> Weight {
            self.weight
        }
        fn get_font_render_params(&self) -> &FontRenderParams {
            &self.params
        }
    }

    /// A font list over one fake font of 12 pixels.
    #[derive(Clone)]
    struct FakeFontList {
        primary: Font,
    }

    impl FakeFontList {
        fn new(size: i32) -> Self {
            Self {
                primary: Font::from_platform_font(Rc::new(FakePlatformFont {
                    size,
                    style: font_style::NORMAL,
                    weight: Weight::Normal,
                    params: FontRenderParams::default(),
                })),
            }
        }
    }

    impl FontList for FakeFontList {
        // The tests do not parse descriptions, so this always fails.
        fn parse_description(
            _description: &str,
            _families_out: &mut Vec<String>,
            _style_out: &mut i32,
            _size_pixels_out: &mut i32,
            _weight_out: &mut Weight,
        ) -> bool {
            false
        }
        fn derive(&self, size_delta: i32, font_style: i32, weight: Weight) -> Self {
            FakeFontList {
                primary: self.primary.derive(size_delta, font_style, weight),
            }
        }
        fn derive_with_size_delta(&self, size_delta: i32) -> Self {
            self.derive(size_delta, self.get_font_style(), self.get_font_weight())
        }
        fn derive_with_style(&self, font_style: i32) -> Self {
            self.derive(0, font_style, self.get_font_weight())
        }
        fn derive_with_weight(&self, weight: Weight) -> Self {
            self.derive(0, self.get_font_style(), weight)
        }
        fn derive_with_height_upper_bound(&self, _height: i32) -> Self {
            self.clone()
        }
        fn get_height(&self) -> i32 {
            self.primary.get_height()
        }
        fn get_baseline(&self) -> i32 {
            self.primary.get_baseline()
        }
        fn get_cap_height(&self) -> i32 {
            self.primary.get_cap_height()
        }
        fn get_expected_text_width(&self, length: i32) -> i32 {
            self.primary.get_expected_text_width(length)
        }
        fn get_font_style(&self) -> i32 {
            self.primary.get_style()
        }
        fn get_font_size(&self) -> i32 {
            self.primary.get_font_size()
        }
        fn get_font_weight(&self) -> Weight {
            self.primary.get_weight()
        }
        fn get_fonts(&self) -> &[Font] {
            std::slice::from_ref(&self.primary)
        }
        fn get_primary_font(&self) -> &Font {
            &self.primary
        }
        fn first_available_or_first(font_name_list: &str) -> String {
            font_name_list
                .split(',')
                .next()
                .unwrap_or_default()
                .to_string()
        }
    }

    /// Stands in for the text layout: one pixel per UTF-16 unit, times six.
    struct FakeStringWidth;

    impl StringWidth for FakeStringWidth {
        fn get_string_width<F: FontList + ?Sized>(&self, text: &[u16], _font_list: &F) -> i32 {
            i32::try_from(text.len())
                .unwrap_or(i32::MAX)
                .saturating_mul(6)
        }
    }

    /// The general categories of the code points that these tests use. Every
    /// other code point is `Other`.
    struct FakeCharTypes;

    impl CharTypes for FakeCharTypes {
        fn char_type(&self, c: i32) -> CharType {
            match c {
                0x00..=0x1F | 0x7F..=0x9F => CharType::ControlChar,
                0x20 | 0xA0 => CharType::SpaceSeparator,
                0x2028 => CharType::LineSeparator,
                0x2029 => CharType::ParagraphSeparator,
                0x0300..=0x036F => CharType::NonSpacingMark,
                0x1D165..=0x1D16E => CharType::CombiningSpacingMark,
                _ => CharType::Other,
            }
        }
    }

    fn utf16(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn get_string_width_grows_with_the_text() {
        let widths = FakeStringWidth;
        let font_list = FakeFontList::new(12);
        assert_eq!(widths.get_string_width(&[], &font_list), 0);
        assert!(
            widths.get_string_width(&utf16("a"), &font_list)
                > widths.get_string_width(&[], &font_list)
        );
        assert!(
            widths.get_string_width(&utf16("ab"), &font_list)
                > widths.get_string_width(&utf16("a"), &font_list)
        );
        assert!(
            widths.get_string_width(&utf16("abc"), &font_list)
                > widths.get_string_width(&utf16("ab"), &font_list)
        );
    }

    #[test]
    fn get_string_size_matches_width_and_height() {
        let widths = FakeStringWidth;
        let font_list = FakeFontList::new(12);
        for string in ["", "a", "abc"] {
            let text = utf16(string);
            let size = get_string_size(&widths, &text, &font_list);
            assert_eq!(
                widths.get_string_width(&text, &font_list),
                size.width(),
                "input string is {string:?}"
            );
            assert_eq!(
                font_list.get_height(),
                size.height(),
                "input string is {string:?}"
            );
        }
    }

    #[test]
    fn adjust_visual_border_for_font_border_larger_than_font() {
        let font_list = FakeFontList::new(12);
        // The default font has leading space and space for the descender.
        assert!(font_list.get_baseline() > font_list.get_cap_height());
        assert!(font_list.get_baseline() < font_list.get_height());

        // A large border extends outside the leading and descender areas.
        let original_border = Insets::tlbr(20, 20, 20, 20);
        let result = adjust_visual_border_for_font(&font_list, &original_border);
        assert_eq!(result.left(), original_border.left());
        assert_eq!(result.right(), original_border.right());
        assert!(result.top() < original_border.top());
        assert!(result.bottom() < original_border.bottom());
    }

    #[test]
    fn adjust_visual_border_for_font_border_smaller_than_font() {
        let font_list = FakeFontList::new(12);
        assert!(font_list.get_baseline() > font_list.get_cap_height());
        assert!(font_list.get_baseline() < font_list.get_height());

        // A small vertical component goes to zero: it overlaps the leading and
        // descender areas of the font.
        let small_vertical_insets = Insets::tlbr(1, 20, 1, 20);
        let result = adjust_visual_border_for_font(&font_list, &small_vertical_insets);
        assert_eq!(result.left(), small_vertical_insets.left());
        assert_eq!(result.right(), small_vertical_insets.right());
        assert_eq!(result.top(), 0);
        assert_eq!(result.bottom(), 0);
    }

    #[test]
    fn get_font_cap_height_center_offset_second_font_is_smaller() {
        let original_font = FakeFontList::new(12);
        let smaller_font = original_font.derive_with_size_delta(-3);
        assert!(smaller_font.get_cap_height() < original_font.get_cap_height());
        assert!(get_font_cap_height_center_offset(&original_font, &smaller_font) > 0);
    }

    #[test]
    fn get_font_cap_height_center_offset_second_font_is_larger() {
        let original_font = FakeFontList::new(12);
        let larger_font = original_font.derive_with_size_delta(3);
        assert!(larger_font.get_cap_height() > original_font.get_cap_height());
        assert!(get_font_cap_height_center_offset(&original_font, &larger_font) < 0);
    }

    #[test]
    fn get_font_cap_height_center_offset_same_size() {
        let original_font = FakeFontList::new(12);
        assert_eq!(
            get_font_cap_height_center_offset(&original_font, &original_font),
            0
        );
    }

    /// One case of `RemoveAcceleratorChar`: the input, the position and span
    /// that `LocateAndRemoveAcceleratorChar` reports, and the two outputs.
    struct RemoveAcceleratorCharData {
        input: &'static str,
        accelerated_char_pos: i32,
        accelerated_char_span: i32,
        output_locate_and_strip: &'static str,
        output_full_strip: &'static str,
        name: &'static str,
    }

    const REMOVE_ACCELERATOR_CASES: &[RemoveAcceleratorCharData] = &[
        RemoveAcceleratorCharData {
            input: "",
            accelerated_char_pos: -1,
            accelerated_char_span: 0,
            output_locate_and_strip: "",
            output_full_strip: "",
            name: "EmptyString",
        },
        RemoveAcceleratorCharData {
            input: "&",
            accelerated_char_pos: -1,
            accelerated_char_span: 0,
            output_locate_and_strip: "",
            output_full_strip: "",
            name: "AcceleratorCharOnly",
        },
        RemoveAcceleratorCharData {
            input: "no accelerator",
            accelerated_char_pos: -1,
            accelerated_char_span: 0,
            output_locate_and_strip: "no accelerator",
            output_full_strip: "no accelerator",
            name: "NoAccelerator",
        },
        RemoveAcceleratorCharData {
            input: "&one accelerator",
            accelerated_char_pos: 0,
            accelerated_char_span: 1,
            output_locate_and_strip: "one accelerator",
            output_full_strip: "one accelerator",
            name: "OneAccelerator_Start",
        },
        RemoveAcceleratorCharData {
            input: "one &accelerator",
            accelerated_char_pos: 4,
            accelerated_char_span: 1,
            output_locate_and_strip: "one accelerator",
            output_full_strip: "one accelerator",
            name: "OneAccelerator_Middle",
        },
        RemoveAcceleratorCharData {
            input: "one accelerator&",
            accelerated_char_pos: -1,
            accelerated_char_span: 0,
            output_locate_and_strip: "one accelerator",
            output_full_strip: "one accelerator",
            name: "OneAccelerator_End",
        },
        RemoveAcceleratorCharData {
            input: "&two &accelerators",
            accelerated_char_pos: 4,
            accelerated_char_span: 1,
            output_locate_and_strip: "two accelerators",
            output_full_strip: "two accelerators",
            name: "TwoAccelerators_OneAtStart",
        },
        RemoveAcceleratorCharData {
            input: "two &accelerators&",
            accelerated_char_pos: 4,
            accelerated_char_span: 1,
            output_locate_and_strip: "two accelerators",
            output_full_strip: "two accelerators",
            name: "TwoAccelerators_OneAtEnd",
        },
        RemoveAcceleratorCharData {
            input: "two& &accelerators",
            accelerated_char_pos: 4,
            accelerated_char_span: 1,
            output_locate_and_strip: "two accelerators",
            output_full_strip: "two accelerators",
            name: "TwoAccelerators_SpaceBetween",
        },
        RemoveAcceleratorCharData {
            input: "&&escaping",
            accelerated_char_pos: -1,
            accelerated_char_span: 0,
            output_locate_and_strip: "&escaping",
            output_full_strip: "&escaping",
            name: "Escape_Start",
        },
        RemoveAcceleratorCharData {
            input: "escap&&ing",
            accelerated_char_pos: -1,
            accelerated_char_span: 0,
            output_locate_and_strip: "escap&ing",
            output_full_strip: "escap&ing",
            name: "Escape_Middle",
        },
        RemoveAcceleratorCharData {
            input: "escaping&&",
            accelerated_char_pos: -1,
            accelerated_char_span: 0,
            output_locate_and_strip: "escaping&",
            output_full_strip: "escaping&",
            name: "Escape_End",
        },
        RemoveAcceleratorCharData {
            input: "accelerator(&A)",
            accelerated_char_pos: 12,
            accelerated_char_span: 1,
            output_locate_and_strip: "accelerator(A)",
            output_full_strip: "accelerator",
            name: "CJK_Style",
        },
        RemoveAcceleratorCharData {
            input: "accelerator(&A)...",
            accelerated_char_pos: 12,
            accelerated_char_span: 1,
            output_locate_and_strip: "accelerator(A)...",
            output_full_strip: "accelerator...",
            name: "CJK_StyleEllipsis",
        },
        RemoveAcceleratorCharData {
            input: "accelerator(paren",
            accelerated_char_pos: -1,
            accelerated_char_span: 0,
            output_locate_and_strip: "accelerator(paren",
            output_full_strip: "accelerator(paren",
            name: "CJK_OpenParen",
        },
        RemoveAcceleratorCharData {
            input: "accelerator(&paren",
            accelerated_char_pos: 12,
            accelerated_char_span: 1,
            output_locate_and_strip: "accelerator(paren",
            output_full_strip: "accelerator(paren",
            name: "CJK_NoClosingParen",
        },
        RemoveAcceleratorCharData {
            input: "accelerator(&paren)",
            accelerated_char_pos: 12,
            accelerated_char_span: 1,
            output_locate_and_strip: "accelerator(paren)",
            output_full_strip: "accelerator(paren)",
            name: "CJK_LateClosingParen",
        },
        RemoveAcceleratorCharData {
            input: "accelerator&paren)",
            accelerated_char_pos: 11,
            accelerated_char_span: 1,
            output_locate_and_strip: "acceleratorparen)",
            output_full_strip: "acceleratorparen)",
            name: "CJK_NoOpeningParen",
        },
        RemoveAcceleratorCharData {
            input: "accelerator(P)",
            accelerated_char_pos: -1,
            accelerated_char_span: 0,
            output_locate_and_strip: "accelerator(P)",
            output_full_strip: "accelerator(P)",
            name: "CJK_JustParens",
        },
        RemoveAcceleratorCharData {
            input: "accelerator(&)",
            accelerated_char_pos: 12,
            accelerated_char_span: 1,
            output_locate_and_strip: "accelerator()",
            output_full_strip: "accelerator()",
            name: "CJK_MissingAccelerator",
        },
        RemoveAcceleratorCharData {
            input: "&mix&&ed",
            accelerated_char_pos: 0,
            accelerated_char_span: 1,
            output_locate_and_strip: "mix&ed",
            output_full_strip: "mix&ed",
            name: "Mixed_EscapeAfterAccelerator",
        },
        RemoveAcceleratorCharData {
            input: "&&m&ix&&e&d&",
            accelerated_char_pos: 6,
            accelerated_char_span: 1,
            output_locate_and_strip: "&mix&ed",
            output_full_strip: "&mix&ed",
            name: "Mixed_MiddleAcceleratorSkipped",
        },
        RemoveAcceleratorCharData {
            input: "&&m&&ix&ed&&",
            accelerated_char_pos: 5,
            accelerated_char_span: 1,
            output_locate_and_strip: "&m&ixed&",
            output_full_strip: "&m&ixed&",
            name: "Mixed_OneAccelerator",
        },
        RemoveAcceleratorCharData {
            input: "&m&&ix&ed&&",
            accelerated_char_pos: 4,
            accelerated_char_span: 1,
            output_locate_and_strip: "m&ixed&",
            output_full_strip: "m&ixed&",
            name: "Mixed_InitialAcceleratorSkipped",
        },
        // U+1D49C MATHEMATICAL SCRIPT CAPITAL A, which occupies two UTF-16 units.
        RemoveAcceleratorCharData {
            input: "&\u{1D49C}",
            accelerated_char_pos: 0,
            accelerated_char_span: 2,
            output_locate_and_strip: "\u{1D49C}",
            output_full_strip: "\u{1D49C}",
            name: "MultibyteAccelerator_Start",
        },
        RemoveAcceleratorCharData {
            input: "Test&\u{1D49C}ing",
            accelerated_char_pos: 4,
            accelerated_char_span: 2,
            output_locate_and_strip: "Test\u{1D49C}ing",
            output_full_strip: "Test\u{1D49C}ing",
            name: "MultibyteAccelerator_Middle",
        },
        RemoveAcceleratorCharData {
            input: "Test\u{1D49C}&ing",
            accelerated_char_pos: 6,
            accelerated_char_span: 1,
            output_locate_and_strip: "Test\u{1D49C}ing",
            output_full_strip: "Test\u{1D49C}ing",
            name: "OneAccelerator_AfterMultibyte",
        },
        RemoveAcceleratorCharData {
            input: "Test&\u{1D49C}&ing",
            accelerated_char_pos: 6,
            accelerated_char_span: 1,
            output_locate_and_strip: "Test\u{1D49C}ing",
            output_full_strip: "Test\u{1D49C}ing",
            name: "MultibyteAccelerator_Skipped",
        },
        RemoveAcceleratorCharData {
            input: "Test&\u{1D49C}&&ing",
            accelerated_char_pos: 4,
            accelerated_char_span: 2,
            output_locate_and_strip: "Test\u{1D49C}&ing",
            output_full_strip: "Test\u{1D49C}&ing",
            name: "MultibyteAccelerator_EscapeAfter",
        },
        RemoveAcceleratorCharData {
            input: "Test&\u{1D49C}&\u{1D49C}ing",
            accelerated_char_pos: 6,
            accelerated_char_span: 2,
            output_locate_and_strip: "Test\u{1D49C}\u{1D49C}ing",
            output_full_strip: "Test\u{1D49C}\u{1D49C}ing",
            name: "MultibyteAccelerator_AfterMultibyteAccelerator",
        },
        RemoveAcceleratorCharData {
            input: "accelerator(&\u{1D49C})",
            accelerated_char_pos: 12,
            accelerated_char_span: 2,
            output_locate_and_strip: "accelerator(\u{1D49C})",
            output_full_strip: "accelerator",
            name: "MultibyteAccelerator_CJK",
        },
    ];

    #[test]
    fn remove_accelerator_char() {
        for data in REMOVE_ACCELERATOR_CASES {
            let mut accelerated_char_pos = 0;
            let mut accelerated_char_span = 0;
            let input = utf16(data.input);
            let result_locate_and_strip = locate_and_remove_accelerator_char(
                &input,
                Some(&mut accelerated_char_pos),
                Some(&mut accelerated_char_span),
            );
            let result_full_strip = remove_accelerator(&input);
            assert_eq!(
                result_locate_and_strip,
                utf16(data.output_locate_and_strip),
                "{}",
                data.name
            );
            assert_eq!(
                result_full_strip,
                utf16(data.output_full_strip),
                "{}",
                data.name
            );
            assert_eq!(
                accelerated_char_pos, data.accelerated_char_pos,
                "{}",
                data.name
            );
            assert_eq!(
                accelerated_char_span, data.accelerated_char_span,
                "{}",
                data.name
            );
        }
    }

    /// One case of `FindValidBoundaryBefore` or `FindValidBoundaryAfter`.
    struct FindValidBoundaryData {
        input: &'static str,
        index_in: usize,
        trim_whitespace: bool,
        index_out: usize,
        name: &'static str,
    }

    const FIND_VALID_BOUNDARY_BEFORE_CASES: &[FindValidBoundaryData] = &[
        FindValidBoundaryData {
            input: "",
            index_in: 0,
            trim_whitespace: false,
            index_out: 0,
            name: "Empty",
        },
        FindValidBoundaryData {
            input: "word",
            index_in: 0,
            trim_whitespace: false,
            index_out: 0,
            name: "StartOfString",
        },
        FindValidBoundaryData {
            input: "word",
            index_in: 4,
            trim_whitespace: false,
            index_out: 4,
            name: "EndOfString",
        },
        FindValidBoundaryData {
            input: "word",
            index_in: 2,
            trim_whitespace: false,
            index_out: 2,
            name: "MiddleOfString_OnValidCharacter",
        },
        FindValidBoundaryData {
            input: "w\u{10437}d",
            index_in: 2,
            trim_whitespace: false,
            index_out: 1,
            name: "MiddleOfString_OnSurrogatePair",
        },
        FindValidBoundaryData {
            input: "w\u{10437}d",
            index_in: 1,
            trim_whitespace: false,
            index_out: 1,
            name: "MiddleOfString_BeforeSurrogatePair",
        },
        FindValidBoundaryData {
            input: "w\u{10437}d",
            index_in: 3,
            trim_whitespace: false,
            index_out: 3,
            name: "MiddleOfString_AfterSurrogatePair",
        },
        FindValidBoundaryData {
            input: "wo d",
            index_in: 3,
            trim_whitespace: false,
            index_out: 3,
            name: "MiddleOfString_OnSpace_NoTrim",
        },
        FindValidBoundaryData {
            input: "wo d",
            index_in: 3,
            trim_whitespace: true,
            index_out: 2,
            name: "MiddleOfString_OnSpace_Trim",
        },
        FindValidBoundaryData {
            input: "wo d",
            index_in: 2,
            trim_whitespace: false,
            index_out: 2,
            name: "MiddleOfString_LeftOfSpace_NoTrim",
        },
        FindValidBoundaryData {
            input: "wo d",
            index_in: 2,
            trim_whitespace: true,
            index_out: 2,
            name: "MiddleOfString_LeftOfSpace_Trim",
        },
        FindValidBoundaryData {
            input: "wo\td",
            index_in: 3,
            trim_whitespace: false,
            index_out: 3,
            name: "MiddleOfString_OnTab_NoTrim",
        },
        FindValidBoundaryData {
            input: "wo\td",
            index_in: 3,
            trim_whitespace: true,
            index_out: 2,
            name: "MiddleOfString_OnTab_Trim",
        },
        FindValidBoundaryData {
            input: "w  d",
            index_in: 3,
            trim_whitespace: false,
            index_out: 3,
            name: "MiddleOfString_MultipleWhitespace_NoTrim",
        },
        FindValidBoundaryData {
            input: "w  d",
            index_in: 3,
            trim_whitespace: true,
            index_out: 1,
            name: "MiddleOfString_MultipleWhitespace_Trim",
        },
        FindValidBoundaryData {
            input: "w  d",
            index_in: 2,
            trim_whitespace: false,
            index_out: 2,
            name: "MiddleOfString_MiddleOfWhitespace_NoTrim",
        },
        FindValidBoundaryData {
            input: "w  d",
            index_in: 2,
            trim_whitespace: true,
            index_out: 1,
            name: "MiddleOfString_MiddleOfWhitespace_Trim",
        },
        FindValidBoundaryData {
            input: "w  ",
            index_in: 3,
            trim_whitespace: false,
            index_out: 3,
            name: "EndOfString_Whitespace_NoTrim",
        },
        FindValidBoundaryData {
            input: "w  ",
            index_in: 3,
            trim_whitespace: true,
            index_out: 1,
            name: "EndOfString_Whitespace_Trim",
        },
        FindValidBoundaryData {
            input: "  d",
            index_in: 2,
            trim_whitespace: false,
            index_out: 2,
            name: "MiddleOfString_Whitespace_NoTrim",
        },
        FindValidBoundaryData {
            input: "  d",
            index_in: 2,
            trim_whitespace: true,
            index_out: 0,
            name: "MiddleOfString_Whitespace_Trim",
        },
        // COMBINING GRAVE ACCENT (U+0300)
        FindValidBoundaryData {
            input: "wo\u{300}d",
            index_in: 2,
            trim_whitespace: false,
            index_out: 1,
            name: "MiddleOfString_OnCombiningMark",
        },
        FindValidBoundaryData {
            input: "wo\u{300}d",
            index_in: 1,
            trim_whitespace: false,
            index_out: 1,
            name: "MiddleOfString_BeforeCombiningMark",
        },
        FindValidBoundaryData {
            input: "wo\u{300}d",
            index_in: 3,
            trim_whitespace: false,
            index_out: 3,
            name: "MiddleOfString_AfterCombiningMark",
        },
        FindValidBoundaryData {
            input: "w o\u{300}d",
            index_in: 3,
            trim_whitespace: true,
            index_out: 1,
            name: "MiddleOfString_SpaceAndCombinginMark_Trim",
        },
        FindValidBoundaryData {
            input: "wo\u{300} d",
            index_in: 3,
            trim_whitespace: true,
            index_out: 3,
            name: "MiddleOfString_CombiningMarkAndSpace_Trim",
        },
        FindValidBoundaryData {
            input: "w \u{300}d",
            index_in: 3,
            trim_whitespace: true,
            index_out: 3,
            name: "MiddleOfString_AfterSpaceWithCombiningMark_Trim",
        },
        FindValidBoundaryData {
            input: "w \u{300}d",
            index_in: 2,
            trim_whitespace: true,
            index_out: 1,
            name: "MiddleOfString_OnSpaceWithCombiningMark_Trim",
        },
        FindValidBoundaryData {
            input: "w \u{300} d",
            index_in: 4,
            trim_whitespace: true,
            index_out: 3,
            name: "MiddleOfString_AfterSpaceAfterSpaceWithCombiningMark_Trim",
        },
        // MUSICAL SYMBOL G CLEF (U+1D11E) + MUSICAL SYMBOL COMBINING FLAG-1 (U+1D16E)
        FindValidBoundaryData {
            input: "w\u{1D11E}\u{1D16E}d",
            index_in: 1,
            trim_whitespace: false,
            index_out: 1,
            name: "MiddleOfString_BeforeCombiningSurrogate",
        },
        FindValidBoundaryData {
            input: "w\u{1D11E}\u{1D16E}d",
            index_in: 2,
            trim_whitespace: false,
            index_out: 1,
            name: "MiddleOfString_OnCombiningSurrogate_Pos1",
        },
        FindValidBoundaryData {
            input: "w\u{1D11E}\u{1D16E}d",
            index_in: 3,
            trim_whitespace: false,
            index_out: 1,
            name: "MiddleOfString_OnCombiningSurrogate_Pos2",
        },
        FindValidBoundaryData {
            input: "w\u{1D11E}\u{1D16E}d",
            index_in: 4,
            trim_whitespace: false,
            index_out: 1,
            name: "MiddleOfString_OnCombiningSurrogate_Pos3",
        },
        FindValidBoundaryData {
            input: "w\u{1D11E}\u{1D16E}d",
            index_in: 5,
            trim_whitespace: false,
            index_out: 5,
            name: "MiddleOfString_AfterCombiningSurrogate",
        },
    ];

    const FIND_VALID_BOUNDARY_AFTER_CASES: &[FindValidBoundaryData] = &[
        FindValidBoundaryData {
            input: "",
            index_in: 0,
            trim_whitespace: false,
            index_out: 0,
            name: "Empty",
        },
        FindValidBoundaryData {
            input: "word",
            index_in: 0,
            trim_whitespace: false,
            index_out: 0,
            name: "StartOfString",
        },
        FindValidBoundaryData {
            input: "word",
            index_in: 4,
            trim_whitespace: false,
            index_out: 4,
            name: "EndOfString",
        },
        FindValidBoundaryData {
            input: "word",
            index_in: 2,
            trim_whitespace: false,
            index_out: 2,
            name: "MiddleOfString_OnValidCharacter",
        },
        FindValidBoundaryData {
            input: "w\u{10437}d",
            index_in: 2,
            trim_whitespace: false,
            index_out: 3,
            name: "MiddleOfString_OnSurrogatePair",
        },
        FindValidBoundaryData {
            input: "w\u{10437}d",
            index_in: 1,
            trim_whitespace: false,
            index_out: 1,
            name: "MiddleOfString_BeforeSurrogatePair",
        },
        FindValidBoundaryData {
            input: "w\u{10437}d",
            index_in: 3,
            trim_whitespace: false,
            index_out: 3,
            name: "MiddleOfString_AfterSurrogatePair",
        },
        FindValidBoundaryData {
            input: "wo d",
            index_in: 2,
            trim_whitespace: false,
            index_out: 2,
            name: "MiddleOfString_OnSpace_NoTrim",
        },
        FindValidBoundaryData {
            input: "wo d",
            index_in: 2,
            trim_whitespace: true,
            index_out: 3,
            name: "MiddleOfString_OnSpace_Trim",
        },
        FindValidBoundaryData {
            input: "wo d",
            index_in: 3,
            trim_whitespace: false,
            index_out: 3,
            name: "MiddleOfString_RightOfSpace_NoTrim",
        },
        FindValidBoundaryData {
            input: "wo d",
            index_in: 3,
            trim_whitespace: true,
            index_out: 3,
            name: "MiddleOfString_RightOfSpace_Trim",
        },
        FindValidBoundaryData {
            input: "wo\td",
            index_in: 2,
            trim_whitespace: false,
            index_out: 2,
            name: "MiddleOfString_OnTab_NoTrim",
        },
        FindValidBoundaryData {
            input: "wo\td",
            index_in: 2,
            trim_whitespace: true,
            index_out: 3,
            name: "MiddleOfString_OnTab_Trim",
        },
        FindValidBoundaryData {
            input: "w  d",
            index_in: 1,
            trim_whitespace: false,
            index_out: 1,
            name: "MiddleOfString_MultipleWhitespace_NoTrim",
        },
        FindValidBoundaryData {
            input: "w  d",
            index_in: 1,
            trim_whitespace: true,
            index_out: 3,
            name: "MiddleOfString_MultipleWhitespace_Trim",
        },
        FindValidBoundaryData {
            input: "w  d",
            index_in: 2,
            trim_whitespace: false,
            index_out: 2,
            name: "MiddleOfString_MiddleOfWhitespace_NoTrim",
        },
        FindValidBoundaryData {
            input: "w  d",
            index_in: 2,
            trim_whitespace: true,
            index_out: 3,
            name: "MiddleOfString_MiddleOfWhitespace_Trim",
        },
        FindValidBoundaryData {
            input: "w  ",
            index_in: 1,
            trim_whitespace: false,
            index_out: 1,
            name: "MiddleOfString_Whitespace_NoTrim",
        },
        FindValidBoundaryData {
            input: "w  ",
            index_in: 1,
            trim_whitespace: true,
            index_out: 3,
            name: "MiddleOfString_Whitespace_Trim",
        },
        FindValidBoundaryData {
            input: "  d",
            index_in: 0,
            trim_whitespace: false,
            index_out: 0,
            name: "StartOfString_Whitespace_NoTrim",
        },
        FindValidBoundaryData {
            input: "  d",
            index_in: 0,
            trim_whitespace: true,
            index_out: 2,
            name: "StartOfString_Whitespace_Trim",
        },
        // COMBINING GRAVE ACCENT (U+0300)
        FindValidBoundaryData {
            input: "wo\u{300}d",
            index_in: 2,
            trim_whitespace: false,
            index_out: 3,
            name: "MiddleOfString_OnCombiningMark",
        },
        FindValidBoundaryData {
            input: "wo\u{300}d",
            index_in: 1,
            trim_whitespace: false,
            index_out: 1,
            name: "MiddleOfString_BeforeCombiningMark",
        },
        FindValidBoundaryData {
            input: "wo\u{300}d",
            index_in: 3,
            trim_whitespace: false,
            index_out: 3,
            name: "MiddleOfString_AfterCombiningMark",
        },
        FindValidBoundaryData {
            input: "w o\u{300}d",
            index_in: 1,
            trim_whitespace: true,
            index_out: 2,
            name: "MiddleOfString_SpaceAndCombinginMark_Trim",
        },
        FindValidBoundaryData {
            input: "wo\u{300} d",
            index_in: 1,
            trim_whitespace: true,
            index_out: 1,
            name: "MiddleOfString_BeforeCombiningMarkAndSpace_Trim",
        },
        FindValidBoundaryData {
            input: "wo\u{300} d",
            index_in: 2,
            trim_whitespace: true,
            index_out: 4,
            name: "MiddleOfString_OnCombiningMarkAndSpace_Trim",
        },
        FindValidBoundaryData {
            input: "w \u{300}d",
            index_in: 1,
            trim_whitespace: true,
            index_out: 1,
            name: "MiddleOfString_BeforeSpaceWithCombiningMark_Trim",
        },
        FindValidBoundaryData {
            input: "w \u{300}d",
            index_in: 2,
            trim_whitespace: true,
            index_out: 3,
            name: "MiddleOfString_OnSpaceWithCombiningMark_Trim",
        },
        FindValidBoundaryData {
            input: "w  \u{300}d",
            index_in: 1,
            trim_whitespace: true,
            index_out: 2,
            name: "MiddleOfString_BeforeSpaceBeforeSpaceWithCombiningMark_Trim",
        },
        // MUSICAL SYMBOL G CLEF (U+1D11E) + MUSICAL SYMBOL COMBINING FLAG-1 (U+1D16E)
        FindValidBoundaryData {
            input: "w\u{1D11E}\u{1D16E}d",
            index_in: 1,
            trim_whitespace: false,
            index_out: 1,
            name: "MiddleOfString_BeforeCombiningSurrogate",
        },
        FindValidBoundaryData {
            input: "w\u{1D11E}\u{1D16E}d",
            index_in: 2,
            trim_whitespace: false,
            index_out: 5,
            name: "MiddleOfString_OnCombiningSurrogate_Pos1",
        },
        FindValidBoundaryData {
            input: "w\u{1D11E}\u{1D16E}d",
            index_in: 3,
            trim_whitespace: false,
            index_out: 5,
            name: "MiddleOfString_OnCombiningSurrogate_Pos2",
        },
        FindValidBoundaryData {
            input: "w\u{1D11E}\u{1D16E}d",
            index_in: 4,
            trim_whitespace: false,
            index_out: 5,
            name: "MiddleOfString_OnCombiningSurrogate_Pos3",
        },
        FindValidBoundaryData {
            input: "w\u{1D11E}\u{1D16E}d",
            index_in: 5,
            trim_whitespace: false,
            index_out: 5,
            name: "MiddleOfString_AfterCombiningSurrogate",
        },
    ];

    #[test]
    fn find_valid_boundary_before_cases() {
        for data in FIND_VALID_BOUNDARY_BEFORE_CASES {
            let input = utf16(data.input);
            let result = super::find_valid_boundary_before(
                &FakeCharTypes,
                &input,
                data.index_in,
                data.trim_whitespace,
            );
            assert_eq!(data.index_out, result, "{}", data.name);
        }
    }

    #[test]
    fn find_valid_boundary_after_cases() {
        for data in FIND_VALID_BOUNDARY_AFTER_CASES {
            let input = utf16(data.input);
            let result = super::find_valid_boundary_after(
                &FakeCharTypes,
                &input,
                data.index_in,
                data.trim_whitespace,
            );
            assert_eq!(data.index_out, result, "{}", data.name);
        }
    }

    #[test]
    fn maybe_flip_for_rtl_swaps_left_and_right_only_in_rtl() {
        assert_eq!(
            maybe_flip_for_rtl(true, HorizontalAlignment::AlignLeft),
            HorizontalAlignment::AlignRight
        );
        assert_eq!(
            maybe_flip_for_rtl(true, HorizontalAlignment::AlignRight),
            HorizontalAlignment::AlignLeft
        );
        assert_eq!(
            maybe_flip_for_rtl(true, HorizontalAlignment::AlignCenter),
            HorizontalAlignment::AlignCenter
        );
        assert_eq!(
            maybe_flip_for_rtl(true, HorizontalAlignment::AlignToHead),
            HorizontalAlignment::AlignToHead
        );
        assert_eq!(
            maybe_flip_for_rtl(false, HorizontalAlignment::AlignLeft),
            HorizontalAlignment::AlignLeft
        );
        assert_eq!(
            maybe_flip_for_rtl(false, HorizontalAlignment::AlignRight),
            HorizontalAlignment::AlignRight
        );
    }
}
