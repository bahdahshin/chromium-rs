// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/accessibility/ax_tree_id.h` and `ax_tree_id.cc`.

use chromium_base::token::{SystemRandom, Token, UnguessableToken};
use chromium_mojom::ui::accessibility::ax_enums::AXTreeIDType;

/// A unique ID representing an accessibility tree.
///
/// `AXTreeID` is `Copy`, which replaces the C++ copy constructor and `swap`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AXTreeID {
    // The field order matches the C++ class, so the derived ordering is the
    // same as the defaulted `operator<=>` in C++.
    type_: AXTreeIDType,
    token: Option<UnguessableToken>,
}

impl Default for AXTreeID {
    /// Creates an unknown `AXTreeID`.
    fn default() -> Self {
        Self::with_type(AXTreeIDType::kUnknown)
    }
}

impl AXTreeID {
    /// `AXTreeID::AXTreeID(type)`: a token type gets a new random token.
    fn with_type(type_: AXTreeIDType) -> Self {
        let token = if type_ == AXTreeIDType::kToken {
            Some(UnguessableToken::create(&SystemRandom))
        } else {
            None
        };
        Self { type_, token }
    }

    /// `AXTreeID::CreateNewAXTreeID`.
    pub fn create_new_ax_tree_id() -> Self {
        Self::with_type(AXTreeIDType::kToken)
    }

    /// `AXTreeID::FromString`: unserializes an ID. An empty string gives the
    /// unknown ID.
    ///
    /// # Panics
    ///
    /// Panics if the string is not a valid token, as the C++ `CHECK` does.
    pub fn from_string(string: &str) -> Self {
        if string.is_empty() {
            return Self::default();
        }
        let token = Token::from_string(string)
            .and_then(|token| UnguessableToken::deserialize(token.high, token.low));
        let Some(token) = token else {
            panic!("AXTreeID::FromString: not a valid token");
        };
        Self {
            type_: AXTreeIDType::kToken,
            token: Some(token),
        }
    }

    /// `AXTreeID::FromToken`.
    pub fn from_token(token: UnguessableToken) -> Self {
        Self {
            type_: AXTreeIDType::kToken,
            token: Some(token),
        }
    }

    /// The type of the ID.
    pub fn type_(&self) -> AXTreeIDType {
        self.type_
    }

    /// The token, if the ID has one.
    pub fn token(&self) -> Option<UnguessableToken> {
        self.token
    }

    /// `AXTreeID::ToString`: the token as text, or the empty string for the
    /// unknown ID.
    pub fn to_string_id(&self) -> String {
        match self.type_ {
            AXTreeIDType::kUnknown => String::new(),
            AXTreeIDType::kToken => self
                .token
                .map(|token| token.to_string())
                .unwrap_or_default(),
        }
    }
}

/// `AXTreeIDHash`: a hash of a token ID, for hash maps.
///
/// The hash values are not the ones of C++ `UnguessableTokenHash`.
#[derive(Clone, Copy, Debug, Default)]
pub struct AXTreeIDHash;

impl AXTreeIDHash {
    /// Hashes the ID.
    ///
    /// # Panics
    ///
    /// Panics if the ID is not a token, as the C++ `CHECK` does.
    pub fn hash(&self, tree_id: &AXTreeID) -> u64 {
        assert!(
            tree_id.type_() == AXTreeIDType::kToken,
            "AXTreeIDHash: the ID has no token"
        );
        let Some(token) = tree_id.token() else {
            panic!("AXTreeIDHash: the ID has no token");
        };
        let token = token.token();
        token.high.rotate_left(32) ^ token.low
    }
}

/// `AXTreeIDUnknown()`: the value to use when an ID is unknown.
pub fn ax_tree_id_unknown() -> AXTreeID {
    AXTreeID::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_string_and_from_string() {
        let tree_id = AXTreeID::create_new_ax_tree_id();
        let new_tree_id = AXTreeID::from_string(&tree_id.to_string_id());
        assert_eq!(tree_id, new_tree_id);
    }

    #[test]
    fn to_token_and_from_token() {
        let tree_id = AXTreeID::create_new_ax_tree_id();
        let token = tree_id.token().expect("a token ID has a token");
        let new_tree_id = AXTreeID::from_token(token);
        assert_eq!(tree_id, new_tree_id);
    }

    #[test]
    fn unknown_id_has_empty_string() {
        assert_eq!(ax_tree_id_unknown().to_string_id(), "");
        assert_eq!(AXTreeID::from_string(""), ax_tree_id_unknown());
        assert_eq!(ax_tree_id_unknown().type_(), AXTreeIDType::kUnknown);
        assert_eq!(ax_tree_id_unknown().token(), None);
    }

    #[test]
    fn unknown_sorts_before_token() {
        let token_id = AXTreeID::create_new_ax_tree_id();
        assert!(ax_tree_id_unknown() < token_id);
    }

    #[test]
    fn hash_requires_token() {
        let token_id = AXTreeID::create_new_ax_tree_id();
        let _ = AXTreeIDHash.hash(&token_id);
    }

    #[test]
    #[should_panic]
    fn hash_of_unknown_id_panics() {
        let _ = AXTreeIDHash.hash(&ax_tree_id_unknown());
    }

    #[test]
    #[should_panic]
    fn from_string_rejects_invalid_text() {
        let _ = AXTreeID::from_string("not a token");
    }
}
