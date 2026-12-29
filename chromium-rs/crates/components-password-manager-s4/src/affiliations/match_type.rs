// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/affiliations/core/browser/match_type.h`.
//!
//! The C++ `enum class MatchType` is used as a bit set: the values are combined
//! with `|`, so the type is a newtype over the integer, and not a Rust enum.

use std::ops::{BitAnd, BitOr};

/// `affiliations::MatchType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MatchType(i32);

impl MatchType {
    /// `MatchType::kExact`: the default match type, identical to the requested URL.
    pub const EXACT: MatchType = MatchType(0);
    /// `MatchType::kAffiliated`: affiliated with the requested URL.
    pub const AFFILIATED: MatchType = MatchType(1 << 1);
    /// `MatchType::kPSL`: the same eTLD+1 as the requested URL.
    pub const PSL: MatchType = MatchType(1 << 2);
    /// `MatchType::kGrouped`: grouped with the requested URL.
    pub const GROUPED: MatchType = MatchType(1 << 3);

    /// `static_cast<int>(match_type)`.
    pub const fn to_int(self) -> i32 {
        self.0
    }

    /// Makes a match type from its integer value. The value is kept as it is,
    /// as `static_cast<MatchType>(int)` does.
    pub const fn from_int(value: i32) -> MatchType {
        MatchType(value)
    }
}

impl BitOr for MatchType {
    type Output = MatchType;

    /// `operator|(MatchType, MatchType)`.
    fn bitor(self, rhs: MatchType) -> MatchType {
        MatchType(self.0 | rhs.0)
    }
}

impl BitAnd for MatchType {
    type Output = MatchType;

    /// `operator&(MatchType, MatchType)`.
    fn bitand(self, rhs: MatchType) -> MatchType {
        MatchType(self.0 & rhs.0)
    }
}

/// `operator|=(std::optional<MatchType>&, MatchType)`: an unset value becomes
/// `rhs`, a set value is combined with it.
pub fn or_assign_optional(lhs: &mut Option<MatchType>, rhs: MatchType) {
    *lhs = Some(match *lhs {
        Some(value) => value | rhs,
        None => rhs,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_the_cpp_enum() {
        assert_eq!(MatchType::EXACT.to_int(), 0);
        assert_eq!(MatchType::AFFILIATED.to_int(), 2);
        assert_eq!(MatchType::PSL.to_int(), 4);
        assert_eq!(MatchType::GROUPED.to_int(), 8);
    }

    #[test]
    fn or_assign_sets_and_combines() {
        let mut value = None;
        or_assign_optional(&mut value, MatchType::PSL);
        assert_eq!(value, Some(MatchType::PSL));
        or_assign_optional(&mut value, MatchType::GROUPED);
        assert_eq!(value, Some(MatchType::PSL | MatchType::GROUPED));
        assert_eq!(
            (MatchType::PSL | MatchType::GROUPED) & MatchType::PSL,
            MatchType::PSL
        );
    }
}
