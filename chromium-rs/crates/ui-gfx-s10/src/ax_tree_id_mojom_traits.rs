// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/accessibility/mojom/ax_tree_id_mojom_traits.h` and `.cc`: the union
//! conversion of `ui::AXTreeID`.
//!
//! The `unknown` member is `uint8_t` in C++ and always 0. The token member is
//! a `base::UnguessableToken`, which is read from the mojom token with
//! `UnguessableToken::deserialize`: a zero token is rejected, as the C++ read
//! fails for it.

use chromium_base::token::UnguessableToken as BaseUnguessableToken;
use chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken;
use chromium_mojom::ui::accessibility::ax_enums::AXTreeIDType;
use chromium_mojom::ui::accessibility::mojom::ax_tree_id as mojom;
use ui_accessibility_s1::ax_tree_id::AXTreeID;

/// `UnionTraits<AXTreeIDDataView, AXTreeID>::unknown`: the value of the
/// unknown member, which is always 0.
pub fn ax_tree_id_unknown_member(_input: &AXTreeID) -> u8 {
    0
}

/// `UnionTraits<AXTreeIDDataView, AXTreeID>::token`.
///
/// # Panics
///
/// Panics if the ID is not a token, as the C++ `CHECK_EQ` does.
pub fn ax_tree_id_token_member(input: &AXTreeID) -> UnguessableToken {
    assert!(
        input.type_() == AXTreeIDType::kToken,
        "AXTreeID::token: the ID is not a token"
    );
    let Some(token) = input.token() else {
        panic!("AXTreeID::token: the ID has no token");
    };
    let token = token.token();
    UnguessableToken {
        high: token.high,
        low: token.low,
    }
}

/// The union value of `input`, with the tag that `GetTag` gives: `Unknown`
/// for the unknown type and `Token` for the token type.
pub fn ax_tree_id_to_mojom(input: &AXTreeID) -> mojom::AXTreeID {
    match input.type_() {
        AXTreeIDType::kUnknown => mojom::AXTreeID::Unknown(ax_tree_id_unknown_member(input)),
        AXTreeIDType::kToken => mojom::AXTreeID::Token(ax_tree_id_token_member(input)),
    }
}

/// `UnionTraits<AXTreeIDDataView, AXTreeID>::Read`: `None` when the token is
/// zero, which the C++ read rejects.
pub fn read_ax_tree_id(data: &mojom::AXTreeID) -> Option<AXTreeID> {
    match data {
        mojom::AXTreeID::Unknown(_) => Some(AXTreeID::default()),
        mojom::AXTreeID::Token(token) => {
            let token = BaseUnguessableToken::deserialize(token.high, token.low)?;
            Some(AXTreeID::from_token(token))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ui_accessibility_s1::ax_tree_id::ax_tree_id_unknown;

    #[test]
    fn empty_id_serializes_as_unknown_and_reads_back() {
        let input = AXTreeID::default();
        let mojom_value = ax_tree_id_to_mojom(&input);
        assert_eq!(mojom_value, mojom::AXTreeID::Unknown(0));
        let output = read_ax_tree_id(&mojom_value).expect("unknown reads");
        assert_eq!(input, output);
        assert_eq!("", output.to_string_id());
    }

    #[test]
    fn unknown_id_serializes_as_unknown_and_reads_back() {
        let input = ax_tree_id_unknown();
        let output = read_ax_tree_id(&ax_tree_id_to_mojom(&input)).expect("unknown reads");
        assert_eq!(input, output);
        assert_eq!("", output.to_string_id());
    }

    #[test]
    fn token_id_round_trips_with_a_32_character_string() {
        let input = AXTreeID::create_new_ax_tree_id();
        let mojom_value = ax_tree_id_to_mojom(&input);
        assert!(matches!(mojom_value, mojom::AXTreeID::Token(_)));
        let output = read_ax_tree_id(&mojom_value).expect("token reads");
        assert_eq!(input, output);
        assert_eq!(32, output.to_string_id().len());
    }

    #[test]
    fn zero_token_is_rejected() {
        let zero = mojom::AXTreeID::Token(UnguessableToken { high: 0, low: 0 });
        assert_eq!(read_ax_tree_id(&zero), None);
    }

    #[test]
    #[should_panic(expected = "not a token")]
    fn token_member_of_unknown_id_panics() {
        let _ = ax_tree_id_token_member(&AXTreeID::default());
    }
}
