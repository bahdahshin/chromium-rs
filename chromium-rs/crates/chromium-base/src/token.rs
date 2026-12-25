// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `base::Token`, `base::UnguessableToken` and random numbers.

use std::cell::Cell;
use std::fmt;
use std::hash::{BuildHasher, Hasher, RandomState};

/// A source of random numbers, so that tests can fix them.
pub trait Random {
    /// `base::RandUint64()`.
    fn next_u64(&self) -> u64;

    /// `base::RandInt(min, max)`, both included. Returns `min` if `max` is less.
    fn int_in(&self, min: i32, max: i32) -> i32 {
        let range = (i64::from(max) - i64::from(min)).max(0) as u64 + 1;
        // Numbers past the last full range would make the first ones likelier.
        let limit = u64::MAX - u64::MAX % range;
        let mut number = self.next_u64();
        while number >= limit {
            number = self.next_u64();
        }
        (i64::from(min) + (number % range) as i64) as i32
    }

    /// `base::RandDouble()`: at least 0 and less than 1.
    fn double(&self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Differs in each run. **Not suitable for keys or other secrets.**
#[derive(Clone, Debug, Default)]
pub struct SystemRandom;

impl Random for SystemRandom {
    fn next_u64(&self) -> u64 {
        // Each state is seeded differently.
        RandomState::new().build_hasher().finish()
    }
}

/// Repeats the same sequence for the same seed.
#[derive(Debug, Default)]
pub struct TestRandom(pub Cell<u64>);

impl Random for TestRandom {
    fn next_u64(&self) -> u64 {
        // SplitMix64.
        let state = self.0.get().wrapping_add(0x9e37_79b9_7f4a_7c15);
        self.0.set(state);
        let mut z = state;
        z = (z ^ z >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ z >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ z >> 31
    }
}

/// `base::Token`: a 128-bit number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Token {
    pub high: u64,
    pub low: u64,
}

impl Token {
    pub fn is_zero(self) -> bool {
        self == Self::default()
    }
    /// Reads 32 upper case hexadecimal digits, as `Display` writes them.
    pub fn from_string(text: &str) -> Option<Self> {
        let valid = |c: u8| c.is_ascii_digit() || (b'A'..=b'F').contains(&c);
        if text.len() != 32 || !text.bytes().all(valid) {
            return None;
        }
        let number = u128::from_str_radix(text, 16).ok()?;
        Some(Self {
            high: (number >> 64) as u64,
            low: number as u64,
        })
    }
}

impl fmt::Display for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:016X}{:016X}", self.high, self.low)
    }
}

/// `base::UnguessableToken`: a token that is never zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UnguessableToken(Token);

impl UnguessableToken {
    pub fn create(random: &dyn Random) -> Self {
        loop {
            let token = Token {
                high: random.next_u64(),
                low: random.next_u64(),
            };
            if !token.is_zero() {
                return Self(token);
            }
        }
    }
    /// `None` for zero, like in C++.
    pub fn deserialize(high: u64, low: u64) -> Option<Self> {
        let token = Token { high, low };
        (!token.is_zero()).then_some(Self(token))
    }
    pub fn token(self) -> Token {
        self.0
    }
}

impl fmt::Display for UnguessableToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_as_text() {
        let token = Token { high: 1, low: 0xab };
        let text = "000000000000000100000000000000AB";
        assert_eq!(text, token.to_string());
        assert_eq!(Some(token), Token::from_string(text));
        assert_eq!(None, Token::from_string(&text.to_lowercase()));
        assert_eq!(None, Token::from_string("1"));
        assert_eq!(None, UnguessableToken::deserialize(0, 0));
    }

    #[test]
    fn random_numbers_stay_in_range() {
        let random = TestRandom::default();
        let numbers: Vec<_> = (0..200).map(|_| random.int_in(-2, 2)).collect();
        for n in -2..=2 {
            assert!(numbers.contains(&n));
        }
        assert!(numbers.iter().all(|n| (-2..=2).contains(n)));
        random.int_in(i32::MIN, i32::MAX);
        assert_eq!(3, random.int_in(3, 3));
        assert!((0..100).all(|_| (0.0..1.0).contains(&random.double())));
        assert_ne!(SystemRandom.next_u64(), SystemRandom.next_u64());
    }
}
