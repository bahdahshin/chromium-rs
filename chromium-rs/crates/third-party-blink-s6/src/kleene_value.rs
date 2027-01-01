// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/core/css/kleene_value.h`.
//!
//! Three-valued logic. The functions are the inline functions of the header.

/// A Kleene truth value: true, false or unknown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KleeneValue {
    True,
    False,
    Unknown,
}

/// `KleeneNot`.
pub fn kleene_not(a: KleeneValue) -> KleeneValue {
    match a {
        KleeneValue::True => KleeneValue::False,
        KleeneValue::False => KleeneValue::True,
        KleeneValue::Unknown => KleeneValue::Unknown,
    }
}

/// `KleeneOr`.
pub fn kleene_or(a: KleeneValue, b: KleeneValue) -> KleeneValue {
    match a {
        KleeneValue::True => KleeneValue::True,
        KleeneValue::False => b,
        KleeneValue::Unknown => {
            if b == KleeneValue::True {
                KleeneValue::True
            } else {
                KleeneValue::Unknown
            }
        }
    }
}

/// `KleeneAnd`.
pub fn kleene_and(a: KleeneValue, b: KleeneValue) -> KleeneValue {
    match a {
        KleeneValue::True => b,
        KleeneValue::False => KleeneValue::False,
        KleeneValue::Unknown => {
            if b == KleeneValue::False {
                KleeneValue::False
            } else {
                KleeneValue::Unknown
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::KleeneValue::{self, False, True, Unknown};
    use super::*;

    const ALL: [KleeneValue; 3] = [True, False, Unknown];

    #[test]
    fn not_table() {
        assert_eq!(kleene_not(True), False);
        assert_eq!(kleene_not(False), True);
        assert_eq!(kleene_not(Unknown), Unknown);
    }

    #[test]
    fn or_table() {
        for b in ALL {
            assert_eq!(kleene_or(True, b), True);
            assert_eq!(kleene_or(False, b), b);
        }
        assert_eq!(kleene_or(Unknown, True), True);
        assert_eq!(kleene_or(Unknown, False), Unknown);
        assert_eq!(kleene_or(Unknown, Unknown), Unknown);
    }

    #[test]
    fn and_table() {
        for b in ALL {
            assert_eq!(kleene_and(True, b), b);
            assert_eq!(kleene_and(False, b), False);
        }
        assert_eq!(kleene_and(Unknown, False), False);
        assert_eq!(kleene_and(Unknown, True), Unknown);
        assert_eq!(kleene_and(Unknown, Unknown), Unknown);
    }
}
