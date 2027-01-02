// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/tab_groups/token_id.h`: `TokenId<T>`, a typed wrapper
//! around `base::Token`.
//!
//! The C++ template takes the derived class as `T` and calls its private
//! constructor. In Rust, the derived type implements [`TokenIdType`].
//!
//! ## Differences from the C++
//!
//! - `GenerateNew` takes the random source as a parameter. The C++ calls
//!   `base::Token::CreateRandom()`.
//! - `operator<<` is the `Display` of [`Token`], which gives the same text as
//!   `ToString()`.

use std::hash::{Hash, Hasher};
use std::marker::PhantomData;

use chromium_base::token::{Random, Token};

/// A type that is a `TokenId<Self>`, such as a tab group id.
pub trait TokenIdType: Sized {
    /// The constructor of the derived class that takes a `TokenId`.
    fn from_token_id(id: TokenId<Self>) -> Self;

    /// The `TokenId` that this value wraps.
    fn token_id(&self) -> &TokenId<Self>;
}

/// `tab_groups::TokenId<T>`.
pub struct TokenId<T> {
    token: Token,
    marker: PhantomData<fn() -> T>,
}

impl<T> TokenId<T> {
    fn new(token: Token) -> Self {
        Self {
            token,
            marker: PhantomData,
        }
    }

    /// The wrapped token.
    pub fn token(&self) -> Token {
        self.token
    }

    /// Whether the token is zero.
    pub fn is_empty(&self) -> bool {
        self.token.is_zero()
    }

    /// `ToString()`: the text of the token.
    pub fn to_string_token(&self) -> String {
        self.token.to_string()
    }
}

impl<T: TokenIdType> TokenId<T> {
    /// `TokenId::GenerateNew`. The token is random, built from two values of
    /// `random`.
    pub fn generate_new(random: &dyn Random) -> T {
        let token = Token {
            high: random.next_u64(),
            low: random.next_u64(),
        };
        T::from_token_id(TokenId::new(token))
    }

    /// `TokenId::FromRawToken`. Use only with a token from [`TokenId::token`]
    /// of a valid id.
    pub fn from_raw_token(token: Token) -> T {
        T::from_token_id(TokenId::new(token))
    }

    /// `TokenId::FromOptionalToken`.
    pub fn from_optional_token(token: Option<Token>) -> Option<T> {
        token.map(Self::from_raw_token)
    }

    /// `TokenId::ToOptionalToken`.
    pub fn to_optional_token(token_id: Option<&T>) -> Option<Token> {
        token_id.map(|id| id.token_id().token())
    }

    /// `TokenId::CreateEmpty`. Use only to fill the id in later by reference.
    pub fn create_empty() -> T {
        T::from_token_id(TokenId::new(Token::default()))
    }
}

// The derives would require `T` to implement the same traits, so these are
// written out.

impl<T> Clone for TokenId<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for TokenId<T> {}

impl<T> PartialEq for TokenId<T> {
    fn eq(&self, other: &Self) -> bool {
        self.token == other.token
    }
}

impl<T> Eq for TokenId<T> {}

impl<T> PartialOrd for TokenId<T> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl<T> Ord for TokenId<T> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.token.cmp(&other.token)
    }
}

impl<T> Hash for TokenId<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.token.hash(state);
    }
}

impl<T> std::fmt::Debug for TokenId<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "TokenId({})", self.token)
    }
}

impl<T> std::fmt::Display for TokenId<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.token)
    }
}

/// `tab_groups::TokenIdHash<T>`: the hash of the token.
pub fn token_id_hash<T>(token_id: &TokenId<T>) -> u64 {
    use std::collections::hash_map::DefaultHasher;
    let mut hasher = DefaultHasher::new();
    token_id.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq)]
    struct Group(TokenId<Group>);

    impl TokenIdType for Group {
        fn from_token_id(id: TokenId<Self>) -> Self {
            Group(id)
        }

        fn token_id(&self) -> &TokenId<Self> {
            &self.0
        }
    }

    /// A random source with fixed values.
    struct FixedRandom;

    impl Random for FixedRandom {
        fn next_u64(&self) -> u64 {
            0x0102_0304_0506_0708
        }
    }

    #[test]
    fn generate_new_uses_the_random_source() {
        let group = TokenId::<Group>::generate_new(&FixedRandom);
        assert_eq!(
            group.token_id().token(),
            Token {
                high: 0x0102_0304_0506_0708,
                low: 0x0102_0304_0506_0708
            }
        );
        assert!(!group.token_id().is_empty());
    }

    #[test]
    fn from_raw_token_and_optional_conversions() {
        let token = Token { high: 1, low: 2 };
        let group = TokenId::<Group>::from_raw_token(token);
        assert_eq!(group.token_id().token(), token);
        assert_eq!(
            TokenId::<Group>::to_optional_token(Some(&group)),
            Some(token)
        );
        assert_eq!(TokenId::<Group>::to_optional_token(None), None);
        assert!(TokenId::<Group>::from_optional_token(None).is_none());
        let from_some = TokenId::<Group>::from_optional_token(Some(token));
        assert_eq!(from_some.map(|g| g.token_id().token()), Some(token));
    }

    #[test]
    fn create_empty_is_empty() {
        let group = TokenId::<Group>::create_empty();
        assert!(group.token_id().is_empty());
        assert_eq!(
            group.token_id().to_string_token(),
            Token::default().to_string()
        );
    }

    #[test]
    fn ordering_and_hash_follow_the_token() {
        let a = TokenId::<Group>::from_raw_token(Token { high: 0, low: 1 });
        let b = TokenId::<Group>::from_raw_token(Token { high: 0, low: 2 });
        assert!(a.token_id() < b.token_id());
        assert_eq!(
            token_id_hash(a.token_id()),
            token_id_hash(&a.token_id().clone())
        );
        assert_ne!(token_id_hash(a.token_id()), token_id_hash(b.token_id()));
    }
}
