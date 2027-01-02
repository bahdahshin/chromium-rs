// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/platform/text/hanging_punctuation.h`
//! and `hanging_punctuation.cc`.
//!
//! The Unicode general category comes from ICU (`u_charType`) in C++. ICU is
//! not in the tree, so the category is taken through [`CharacterCategories`].
//! The caller supplies the category of each code point, and the logic around
//! it is the same as in C++.

use std::ops::{BitAnd, BitAndAssign, BitOr, BitOrAssign, BitXor, BitXorAssign, Not};

/// `UChar32` of ICU: a code point, held in a 32-bit signed integer.
pub type UChar32 = i32;

/// The general categories that [`is_hanging_punctuation`] looks at, as
/// `UCharCategory` of ICU gives them. Every other category is [`Other`].
///
/// [`Other`]: GeneralCategory::Other
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeneralCategory {
    /// `U_START_PUNCTUATION` (Ps).
    StartPunctuation,
    /// `U_END_PUNCTUATION` (Pe).
    EndPunctuation,
    /// `U_INITIAL_PUNCTUATION` (Pi).
    InitialPunctuation,
    /// `U_FINAL_PUNCTUATION` (Pf).
    FinalPunctuation,
    /// Any other category.
    Other,
}

/// The ICU call `u_charType` that the C++ uses to find the category of a code
/// point. The caller supplies it.
pub trait CharacterCategories {
    /// Returns the general category of `ch`.
    fn general_category(&self, ch: UChar32) -> GeneralCategory;
}

/// `enum class HangingPunctuation : uint8_t`. The values are bit flags, and
/// they can be combined with the operators below.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HangingPunctuation(pub u8);

impl HangingPunctuation {
    /// `kNone`.
    pub const NONE: HangingPunctuation = HangingPunctuation(0);
    /// `kFirst`.
    pub const FIRST: HangingPunctuation = HangingPunctuation(1);
    /// `kLast`.
    pub const LAST: HangingPunctuation = HangingPunctuation(2);
    /// `kAllowEnd`.
    pub const ALLOW_END: HangingPunctuation = HangingPunctuation(4);
}

impl BitOr for HangingPunctuation {
    type Output = HangingPunctuation;
    fn bitor(self, rhs: HangingPunctuation) -> HangingPunctuation {
        HangingPunctuation(self.0 | rhs.0)
    }
}

impl BitOrAssign for HangingPunctuation {
    fn bitor_assign(&mut self, rhs: HangingPunctuation) {
        *self = *self | rhs;
    }
}

impl BitXor for HangingPunctuation {
    type Output = HangingPunctuation;
    fn bitxor(self, rhs: HangingPunctuation) -> HangingPunctuation {
        HangingPunctuation(self.0 ^ rhs.0)
    }
}

impl BitXorAssign for HangingPunctuation {
    fn bitxor_assign(&mut self, rhs: HangingPunctuation) {
        *self = *self ^ rhs;
    }
}

impl BitAnd for HangingPunctuation {
    type Output = HangingPunctuation;
    fn bitand(self, rhs: HangingPunctuation) -> HangingPunctuation {
        HangingPunctuation(self.0 & rhs.0)
    }
}

impl BitAndAssign for HangingPunctuation {
    fn bitand_assign(&mut self, rhs: HangingPunctuation) {
        *self = *self & rhs;
    }
}

impl Not for HangingPunctuation {
    type Output = HangingPunctuation;
    fn not(self) -> HangingPunctuation {
        HangingPunctuation(!self.0)
    }
}

const QUOTATION_MARK: UChar32 = 0x0022;
const APOSTROPHE: UChar32 = 0x0027;

/// `IsHangingPunctuation`: whether `ch` hangs in the `mask` mode. The mask
/// must be exactly one of the three modes. A combined mask and `NONE` match
/// nothing, as in C++.
pub fn is_hanging_punctuation(
    ch: UChar32,
    mask: HangingPunctuation,
    categories: &dyn CharacterCategories,
) -> bool {
    // https://drafts.csswg.org/css-text/#hanging-punctuation-property
    if mask == HangingPunctuation::FIRST {
        if ch == QUOTATION_MARK || ch == APOSTROPHE || ch == 0x3000
        // IDEOGRAPHIC SPACE
        {
            return true;
        }
        let category = categories.general_category(ch);
        return matches!(
            category,
            GeneralCategory::StartPunctuation
                | GeneralCategory::InitialPunctuation
                | GeneralCategory::FinalPunctuation
        );
    }
    if mask == HangingPunctuation::LAST {
        if ch == QUOTATION_MARK || ch == APOSTROPHE {
            return true;
        }
        let category = categories.general_category(ch);
        return matches!(
            category,
            GeneralCategory::EndPunctuation
                | GeneralCategory::InitialPunctuation
                | GeneralCategory::FinalPunctuation
        );
    }
    if mask == HangingPunctuation::ALLOW_END {
        return matches!(
            ch,
            0x002C // , COMMA
                | 0x002E // . FULL STOP
                | 0x060C // ، ARABIC COMMA
                | 0x06D4 // ۔ ARABIC FULL STOP
                | 0x3001 // 、 IDEOGRAPHIC COMMA
                | 0x3002 // 。 IDEOGRAPHIC FULL STOP
                | 0xFF0C // ， FULLWIDTH COMMA
                | 0xFF0E // ． FULLWIDTH FULL STOP
                | 0xFE50 // ﹐ SMALL COMMA
                | 0xFE51 // ﹑ SMALL IDEOGRAPHIC COMMA
                | 0xFE52 // ﹒ SMALL FULL STOP
                | 0xFF61 // ｡ HALFWIDTH IDEOGRAPHIC FULL STOP
                | 0xFF64 // ､ HALFWIDTH IDEOGRAPHIC COMMA
        );
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The general categories of the code points that the tests use, as ICU
    /// gives them. Every other code point is `Other`.
    struct TestCategories;

    impl CharacterCategories for TestCategories {
        fn general_category(&self, ch: UChar32) -> GeneralCategory {
            match ch {
                0x0028 | 0x005B | 0x007B => GeneralCategory::StartPunctuation,
                0x2018 | 0x201C => GeneralCategory::InitialPunctuation,
                0x0029 | 0x005D | 0x007D => GeneralCategory::EndPunctuation,
                0x2019 | 0x201D => GeneralCategory::FinalPunctuation,
                _ => GeneralCategory::Other,
            }
        }
    }

    fn hangs(ch: UChar32, mask: HangingPunctuation) -> bool {
        is_hanging_punctuation(ch, mask, &TestCategories)
    }

    #[test]
    fn first_mode() {
        let m = HangingPunctuation::FIRST;
        assert!(hangs(0x0028, m));
        assert!(hangs(0x005B, m));
        assert!(hangs(0x007B, m));
        assert!(hangs(0x2018, m));
        assert!(hangs(0x201C, m));
        assert!(hangs(0x0027, m));
        assert!(hangs(0x0022, m));
        assert!(hangs(0x3000, m));
        assert!(!hangs('A' as UChar32, m));
        assert!(!hangs('.' as UChar32, m));
        assert!(!hangs(0x0029, m));
    }

    #[test]
    fn last_mode() {
        let m = HangingPunctuation::LAST;
        assert!(hangs(0x0029, m));
        assert!(hangs(0x005D, m));
        assert!(hangs(0x007D, m));
        assert!(hangs(0x2019, m));
        assert!(hangs(0x201D, m));
        assert!(hangs(0x0027, m));
        assert!(hangs(0x0022, m));
        assert!(!hangs(0x3000, m));
        assert!(!hangs('A' as UChar32, m));
        assert!(!hangs('.' as UChar32, m));
        assert!(!hangs(0x0028, m));
    }

    #[test]
    fn allow_end_mode() {
        let m = HangingPunctuation::ALLOW_END;
        for ch in [
            0x002C, 0x002E, 0x060C, 0x06D4, 0x3001, 0x3002, 0xFF0C, 0xFF0E, 0xFE50, 0xFE51, 0xFE52,
            0xFF61, 0xFF64,
        ] {
            assert!(hangs(ch, m), "{ch:#x}");
        }
        assert!(!hangs('A' as UChar32, m));
        assert!(!hangs('(' as UChar32, m));
        assert!(!hangs(0x2010, m));
    }

    #[test]
    fn none_and_combined_masks_match_nothing() {
        assert!(!hangs(0x0028, HangingPunctuation::NONE));
        assert!(!hangs(
            0x0022,
            HangingPunctuation::FIRST | HangingPunctuation::LAST
        ));
        assert!(!hangs(
            0x002C,
            HangingPunctuation::FIRST | HangingPunctuation::ALLOW_END
        ));
    }

    #[test]
    fn flag_operators() {
        let mut m = HangingPunctuation::FIRST;
        m |= HangingPunctuation::LAST;
        assert_eq!(m, HangingPunctuation(3));
        m ^= HangingPunctuation::FIRST;
        assert_eq!(m, HangingPunctuation::LAST);
        m &= HangingPunctuation::ALLOW_END;
        assert_eq!(m, HangingPunctuation::NONE);
        assert_eq!(!HangingPunctuation::NONE, HangingPunctuation(0xFF));
    }
}
