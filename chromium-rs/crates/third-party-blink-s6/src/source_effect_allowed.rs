// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/common/page/source_effect_allowed_mojom_util.cc`.
//!
//! The enum `blink::mojom::SourceEffectAllowed` is defined in `drag.mojom`,
//! which is not in `chromium-mojom`, so the enum is written here with the
//! values of the mojom file.

/// The drag operations that a drag source allows (`blink::mojom::SourceEffectAllowed`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SourceEffectAllowed {
    #[default]
    Uninitialized,
    None,
    Copy,
    CopyLink,
    CopyMove,
    Link,
    LinkMove,
    Move,
    All,
}

/// `SourceEffectAllowedFromString`. Any other string gives `Uninitialized`.
pub fn source_effect_allowed_from_string(source_effect_allowed: &str) -> SourceEffectAllowed {
    match source_effect_allowed {
        "none" => SourceEffectAllowed::None,
        "copy" => SourceEffectAllowed::Copy,
        "copyLink" => SourceEffectAllowed::CopyLink,
        "copyMove" => SourceEffectAllowed::CopyMove,
        "link" => SourceEffectAllowed::Link,
        "linkMove" => SourceEffectAllowed::LinkMove,
        "move" => SourceEffectAllowed::Move,
        "all" => SourceEffectAllowed::All,
        _ => SourceEffectAllowed::Uninitialized,
    }
}

/// `SourceEffectAllowedToString`.
pub fn source_effect_allowed_to_string(source_effect_allowed: SourceEffectAllowed) -> &'static str {
    match source_effect_allowed {
        SourceEffectAllowed::None => "none",
        SourceEffectAllowed::Copy => "copy",
        SourceEffectAllowed::CopyLink => "copyLink",
        SourceEffectAllowed::CopyMove => "copyMove",
        SourceEffectAllowed::Link => "link",
        SourceEffectAllowed::LinkMove => "linkMove",
        SourceEffectAllowed::Move => "move",
        SourceEffectAllowed::All => "all",
        SourceEffectAllowed::Uninitialized => "uninitialized",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_string_matches_the_names_exactly() {
        assert_eq!(
            source_effect_allowed_from_string("none"),
            SourceEffectAllowed::None
        );
        assert_eq!(
            source_effect_allowed_from_string("copy"),
            SourceEffectAllowed::Copy
        );
        assert_eq!(
            source_effect_allowed_from_string("copyLink"),
            SourceEffectAllowed::CopyLink
        );
        assert_eq!(
            source_effect_allowed_from_string("copyMove"),
            SourceEffectAllowed::CopyMove
        );
        assert_eq!(
            source_effect_allowed_from_string("link"),
            SourceEffectAllowed::Link
        );
        assert_eq!(
            source_effect_allowed_from_string("linkMove"),
            SourceEffectAllowed::LinkMove
        );
        assert_eq!(
            source_effect_allowed_from_string("move"),
            SourceEffectAllowed::Move
        );
        assert_eq!(
            source_effect_allowed_from_string("all"),
            SourceEffectAllowed::All
        );
        assert_eq!(
            source_effect_allowed_from_string("uninitialized"),
            SourceEffectAllowed::Uninitialized
        );
        assert_eq!(
            source_effect_allowed_from_string(""),
            SourceEffectAllowed::Uninitialized
        );
        assert_eq!(
            source_effect_allowed_from_string("Copy"),
            SourceEffectAllowed::Uninitialized
        );
        assert_eq!(
            source_effect_allowed_from_string("copy "),
            SourceEffectAllowed::Uninitialized
        );
    }

    #[test]
    fn to_string_round_trips_every_value() {
        let all = [
            SourceEffectAllowed::None,
            SourceEffectAllowed::Copy,
            SourceEffectAllowed::CopyLink,
            SourceEffectAllowed::CopyMove,
            SourceEffectAllowed::Link,
            SourceEffectAllowed::LinkMove,
            SourceEffectAllowed::Move,
            SourceEffectAllowed::All,
        ];
        for value in all {
            assert_eq!(
                source_effect_allowed_from_string(source_effect_allowed_to_string(value)),
                value
            );
        }
        assert_eq!(
            source_effect_allowed_to_string(SourceEffectAllowed::Uninitialized),
            "uninitialized"
        );
    }
}
