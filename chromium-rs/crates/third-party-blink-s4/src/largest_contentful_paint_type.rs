// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/performance/largest_contentful_paint_type.h`.
//!
//! The C++ is an `enum class` used as a set of bit flags, and its operators
//! may produce any combination of bits. A Rust enum cannot hold such values,
//! so [`LargestContentfulPaintType`] is a newtype over the `u32` bits, with
//! one associated constant for each enumerator.

/// A set of largest-contentful-paint types, as bit flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct LargestContentfulPaintType(u32);

impl LargestContentfulPaintType {
    pub const NONE: Self = Self(0);
    pub const IMAGE: Self = Self(1 << 0);
    pub const TEXT: Self = Self(1 << 1);
    pub const ANIMATED_IMAGE: Self = Self(1 << 2);
    pub const VIDEO: Self = Self(1 << 3);
    pub const DATA_URI: Self = Self(1 << 4);
    pub const PNG: Self = Self(1 << 5);
    pub const JPG: Self = Self(1 << 6);
    pub const WEB_P: Self = Self(1 << 7);
    pub const SVG: Self = Self(1 << 8);
    pub const GIF: Self = Self(1 << 9);
    pub const AVIF: Self = Self(1 << 10);
    /// Not yet supported.
    pub const FULL_VIEWPORT: Self = Self(1 << 11);
    pub const AFTER_MOUSEOVER: Self = Self(1 << 12);
    /// The LCP image is cross-origin with the root document.
    pub const CROSS_ORIGIN: Self = Self(1 << 13);

    /// Returns the bits, as `static_cast<uint32_t>` does in C++.
    pub fn bits(self) -> u32 {
        self.0
    }

    /// Creates a value from raw bits, as `static_cast<LargestContentfulPaintType>`
    /// does in C++. Every bit pattern is kept.
    pub fn from_bits(bits: u32) -> Self {
        Self(bits)
    }
}

impl std::ops::BitAnd for LargestContentfulPaintType {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

impl std::ops::BitOr for LargestContentfulPaintType {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl std::ops::BitAndAssign for LargestContentfulPaintType {
    fn bitand_assign(&mut self, rhs: Self) {
        *self = *self & rhs;
    }
}

impl std::ops::BitOrAssign for LargestContentfulPaintType {
    fn bitor_assign(&mut self, rhs: Self) {
        *self = *self | rhs;
    }
}

/// Returns the UKM flags of `type`: its bits, widened to `u64`.
pub fn largest_contentful_paint_type_to_ukm_flags(r#type: LargestContentfulPaintType) -> u64 {
    u64::from(r#type.bits())
}
