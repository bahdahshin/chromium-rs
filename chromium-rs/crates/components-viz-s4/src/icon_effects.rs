// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/app_service/public/cpp/icon_effects.h`.

use std::ops::{BitAnd, BitAndAssign, BitOr, BitOrAssign};

/// `apps::IconEffects`: a bit mask of icon effects. The effects are applied in
/// numerical order, low to high. It is always resize-and-then-badge and never
/// badge-and-then-resize, which can matter if the badge has a fixed size.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct IconEffects(u32);

impl IconEffects {
    pub const NONE: IconEffects = IconEffects(0x00);
    /// Icon should have Material Design style. Resize and add padding if
    /// necessary.
    pub const MD_ICON_STYLE: IconEffects = IconEffects(0x01);
    /// Another (Android) app has the same name.
    pub const CHROME_BADGE: IconEffects = IconEffects(0x02);
    /// Disabled apps are grayed out and badged.
    pub const BLOCKED: IconEffects = IconEffects(0x04);
    /// Bookmark apps get round corners.
    pub const ROUND_CORNERS: IconEffects = IconEffects(0x08);
    /// Paused apps are grayed out and badged to indicate they cannot be launched.
    pub const PAUSED: IconEffects = IconEffects(0x10);
    /// Add the white background to the standard icon.
    pub const CROS_STANDARD_BACKGROUND: IconEffects = IconEffects(0x40);
    /// Apply the mask to the standard icon.
    pub const CROS_STANDARD_MASK: IconEffects = IconEffects(0x80);
    /// Add the white background, maybe shrink the icon, and apply the mask to
    /// the standard icon. This effect combines `CROS_STANDARD_BACKGROUND` and
    /// `CROS_STANDARD_MASK` together.
    pub const CROS_STANDARD_ICON: IconEffects = IconEffects(0x100);

    /// The bits of the mask, as `static_cast<uint32_t>` gives them.
    pub const fn bits(self) -> u32 {
        self.0
    }

    /// An `IconEffects` with the given bits.
    pub const fn from_bits(bits: u32) -> IconEffects {
        IconEffects(bits)
    }
}

/// `operator|`.
impl BitOr for IconEffects {
    type Output = IconEffects;
    fn bitor(self, other: IconEffects) -> IconEffects {
        IconEffects(self.0 | other.0)
    }
}

/// `operator|=`.
impl BitOrAssign for IconEffects {
    fn bitor_assign(&mut self, other: IconEffects) {
        *self = *self | other;
    }
}

/// `operator&` with a `uint32_t`, as in C++.
impl BitAnd<u32> for IconEffects {
    type Output = IconEffects;
    fn bitand(self, other: u32) -> IconEffects {
        IconEffects(self.0 & other)
    }
}

/// `operator&=` with a `uint32_t`, as in C++.
impl BitAndAssign<u32> for IconEffects {
    fn bitand_assign(&mut self, other: u32) {
        *self = *self & other;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_cpp() {
        assert_eq!(IconEffects::NONE.bits(), 0x00);
        assert_eq!(IconEffects::MD_ICON_STYLE.bits(), 0x01);
        assert_eq!(IconEffects::CHROME_BADGE.bits(), 0x02);
        assert_eq!(IconEffects::BLOCKED.bits(), 0x04);
        assert_eq!(IconEffects::ROUND_CORNERS.bits(), 0x08);
        assert_eq!(IconEffects::PAUSED.bits(), 0x10);
        assert_eq!(IconEffects::CROS_STANDARD_BACKGROUND.bits(), 0x40);
        assert_eq!(IconEffects::CROS_STANDARD_MASK.bits(), 0x80);
        assert_eq!(IconEffects::CROS_STANDARD_ICON.bits(), 0x100);
    }

    #[test]
    fn or_and_and_operators() {
        let mut effects = IconEffects::NONE;
        effects |= IconEffects::BLOCKED | IconEffects::PAUSED;
        assert_eq!(effects.bits(), 0x14);
        effects &= 0x04;
        assert_eq!(effects, IconEffects::BLOCKED);
        assert_eq!((IconEffects::PAUSED & 0x04).bits(), 0);
    }
}
