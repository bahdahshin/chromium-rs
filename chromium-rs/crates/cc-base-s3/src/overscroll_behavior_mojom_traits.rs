// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/mojom/overscroll_behavior_mojom_traits.h`.
//!
//! The C++ `EnumTraits` and `StructTraits` convert between the mojom types and
//! `cc::OverscrollBehavior`. No crate holds the generated mojom types of
//! `cc/mojom/overscroll_behavior.mojom`, so the wire types are defined here
//! with the mojom's names and values. The `Read` of `StructTraits` reads two
//! fields, so it is a plain conversion here.

use extensions_browser_s3::overscroll_behavior::{OverscrollBehavior, OverscrollType};

/// `cc.mojom.OverscrollBehaviorType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverscrollBehaviorType {
    None,
    Auto,
    Contain,
    Chain,
}

/// `cc.mojom.OverscrollBehavior`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OverscrollBehaviorData {
    pub x: OverscrollBehaviorType,
    pub y: OverscrollBehaviorType,
}

/// `EnumTraits<OverscrollBehaviorType, OverscrollBehavior::Type>::ToMojom`.
pub fn enum_to_mojom(input: OverscrollType) -> OverscrollBehaviorType {
    match input {
        OverscrollType::None => OverscrollBehaviorType::None,
        OverscrollType::Auto => OverscrollBehaviorType::Auto,
        OverscrollType::Contain => OverscrollBehaviorType::Contain,
        OverscrollType::Chain => OverscrollBehaviorType::Chain,
    }
}

/// `EnumTraits<OverscrollBehaviorType, OverscrollBehavior::Type>::FromMojom`.
pub fn enum_from_mojom(input: OverscrollBehaviorType) -> OverscrollType {
    match input {
        OverscrollBehaviorType::None => OverscrollType::None,
        OverscrollBehaviorType::Auto => OverscrollType::Auto,
        OverscrollBehaviorType::Contain => OverscrollType::Contain,
        OverscrollBehaviorType::Chain => OverscrollType::Chain,
    }
}

/// `StructTraits<OverscrollBehaviorDataView, OverscrollBehavior>::x`.
pub fn x(input: &OverscrollBehavior) -> OverscrollBehaviorType {
    enum_to_mojom(input.x)
}

/// `StructTraits<OverscrollBehaviorDataView, OverscrollBehavior>::y`.
pub fn y(input: &OverscrollBehavior) -> OverscrollBehaviorType {
    enum_to_mojom(input.y)
}

/// `StructTraits<OverscrollBehaviorDataView, OverscrollBehavior>::Read`: the
/// behaviour of the two fields of `data`.
pub fn read(data: OverscrollBehaviorData) -> OverscrollBehavior {
    OverscrollBehavior::with_axes(enum_from_mojom(data.x), enum_from_mojom(data.y))
}

/// The struct traits as the mojom data, with both fields.
pub fn to_mojom(input: &OverscrollBehavior) -> OverscrollBehaviorData {
    OverscrollBehaviorData {
        x: x(input),
        y: y(input),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TYPES: [OverscrollType; 4] = [
        OverscrollType::None,
        OverscrollType::Auto,
        OverscrollType::Contain,
        OverscrollType::Chain,
    ];

    #[test]
    fn enum_round_trip() {
        for kind in TYPES {
            assert_eq!(kind, enum_from_mojom(enum_to_mojom(kind)));
        }
    }

    #[test]
    fn struct_round_trip() {
        for x_kind in TYPES {
            for y_kind in TYPES {
                let input = OverscrollBehavior::with_axes(x_kind, y_kind);
                assert_eq!(input, read(to_mojom(&input)));
            }
        }
    }
}
