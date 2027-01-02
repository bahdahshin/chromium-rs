// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `third_party/blink/renderer/core/style/text_decoration_skip_spaces.h`.
//!
//! The C++ type is an `enum class` over `unsigned` whose operators combine the
//! bits, so a combination such as `kStart | kAll` is a value that the enum does
//! not name. It is a newtype over `u32` here, which keeps every value the
//! operators can make.

use std::ops::{BitAnd, BitAndAssign, BitOr, BitOrAssign, BitXor, BitXorAssign, Not};

/// `blink::TextDecorationSkipSpaces`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextDecorationSkipSpaces(u32);

impl TextDecorationSkipSpaces {
    pub const NONE: Self = Self(0);
    pub const START: Self = Self(1);
    pub const END: Self = Self(2);
    pub const ALL: Self = Self(4);
    pub const START_END: Self = Self(Self::START.0 | Self::END.0);

    /// The bits of the value, as the C++ `unsigned` holds them.
    pub const fn bits(self) -> u32 {
        self.0
    }
}

impl BitOr for TextDecorationSkipSpaces {
    type Output = Self;
    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

impl BitOrAssign for TextDecorationSkipSpaces {
    fn bitor_assign(&mut self, other: Self) {
        *self = *self | other;
    }
}

impl BitXor for TextDecorationSkipSpaces {
    type Output = Self;
    fn bitxor(self, other: Self) -> Self {
        Self(self.0 ^ other.0)
    }
}

impl BitXorAssign for TextDecorationSkipSpaces {
    fn bitxor_assign(&mut self, other: Self) {
        *self = *self ^ other;
    }
}

impl BitAnd for TextDecorationSkipSpaces {
    type Output = Self;
    fn bitand(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }
}

impl BitAndAssign for TextDecorationSkipSpaces {
    fn bitand_assign(&mut self, other: Self) {
        *self = *self & other;
    }
}

impl Not for TextDecorationSkipSpaces {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}
