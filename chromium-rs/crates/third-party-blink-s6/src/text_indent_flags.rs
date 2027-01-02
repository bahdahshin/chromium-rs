// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/core/style/text_indent_flags.h`.
//!
//! The C++ `enum class TextIndentFlags : uint8_t` is a bit set, so it is a
//! struct over `u8`. The operators are the inline functions of the header.

use std::ops::{BitAnd, BitOr, BitOrAssign, Not};

/// The flags of the `text-indent` property.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TextIndentFlags(pub u8);

impl TextIndentFlags {
    pub const DEFAULT: Self = Self(0);
    pub const EACH_LINE: Self = Self(1 << 0);
    pub const HANGING: Self = Self(1 << 1);
}

impl BitOr for TextIndentFlags {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl BitAnd for TextIndentFlags {
    type Output = Self;

    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

impl BitOrAssign for TextIndentFlags {
    fn bitor_assign(&mut self, rhs: Self) {
        *self = *self | rhs;
    }
}

/// `operator!`: true when no flag is set.
impl Not for TextIndentFlags {
    type Output = bool;

    fn not(self) -> bool {
        self.0 == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values() {
        assert_eq!(TextIndentFlags::EACH_LINE.0, 1);
        assert_eq!(TextIndentFlags::HANGING.0, 2);
    }

    #[test]
    fn or_and_not() {
        let mut flags = TextIndentFlags::DEFAULT;
        assert!(!flags);
        flags |= TextIndentFlags::HANGING;
        assert_eq!(flags.0, 2);
        assert_eq!((flags | TextIndentFlags::EACH_LINE).0, 3);
        assert_eq!((flags & TextIndentFlags::EACH_LINE).0, 0);
        assert_eq!((flags & TextIndentFlags::HANGING).0, 2);
    }
}
