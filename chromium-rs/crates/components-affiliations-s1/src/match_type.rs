// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/affiliations/core/browser/match_type.h`.

use std::ops::{BitAnd, BitOr};

/// `affiliations::MatchType`: how a credential or domain matched a given origin.
///
/// The C++ enum is a bitmask, and combinations of its values are used (the
/// `|` of two values is a value that the enum does not name). A Rust enum could
/// not hold those, so this is a newtype over the same integers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MatchType(i32);

impl MatchType {
    /// `MatchType::kExact`: identical to the requested URL.
    pub const EXACT: MatchType = MatchType(0);
    /// `MatchType::kAffiliated`: affiliated with the requested URL, according
    /// to the affiliation service.
    pub const AFFILIATED: MatchType = MatchType(1 << 1);
    /// `MatchType::kPSL`: the same eTLD+1 as the requested URL.
    pub const PSL: MatchType = MatchType(1 << 2);
    /// `MatchType::kGrouped`: grouped with the requested URL, according to the
    /// affiliation service.
    pub const GROUPED: MatchType = MatchType(1 << 3);

    /// The integer value of the bitmask, as the C++ enum has it.
    pub const fn bits(self) -> i32 {
        self.0
    }
}

/// `operator&` for `MatchType`.
impl BitAnd for MatchType {
    type Output = MatchType;

    fn bitand(self, rhs: MatchType) -> MatchType {
        MatchType(self.0 & rhs.0)
    }
}

/// `operator|` for `MatchType`.
impl BitOr for MatchType {
    type Output = MatchType;

    fn bitor(self, rhs: MatchType) -> MatchType {
        MatchType(self.0 | rhs.0)
    }
}

/// `operator|=` for `std::optional<MatchType>`: an empty option takes `rhs`,
/// and a present one is or-ed with it.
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
        assert_eq!(MatchType::EXACT.bits(), 0);
        assert_eq!(MatchType::AFFILIATED.bits(), 2);
        assert_eq!(MatchType::PSL.bits(), 4);
        assert_eq!(MatchType::GROUPED.bits(), 8);
    }

    #[test]
    fn bit_operators_combine_flags() {
        let combined = MatchType::AFFILIATED | MatchType::PSL;
        assert_eq!(combined.bits(), 6);
        assert_eq!((combined & MatchType::PSL).bits(), 4);
        assert_eq!((combined & MatchType::GROUPED).bits(), 0);
    }

    #[test]
    fn or_assign_optional_starts_from_rhs() {
        let mut lhs: Option<MatchType> = None;
        or_assign_optional(&mut lhs, MatchType::PSL);
        assert_eq!(lhs, Some(MatchType::PSL));
        or_assign_optional(&mut lhs, MatchType::GROUPED);
        assert_eq!(lhs.map(MatchType::bits), Some(12));
    }
}
