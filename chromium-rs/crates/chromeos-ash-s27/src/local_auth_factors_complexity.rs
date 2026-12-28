// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/policy/local_auth_factors/local_auth_factors_complexity.cc`.
//!
//! The ICU character classes of the C++ (`u_isdigit`, `u_islower`, `u_isupper`,
//! `u_isalpha`, `u_isgraph`, `u_isalnum`) are taken from the Rust `char`
//! properties. See the notes in `lib.rs`.

use chromeos_ash_s10::common_types::LocalAuthFactorsComplexity;

/// Result of `check_password_complexity`. Maps to the mojo `PasswordComplexity`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasswordComplexityResult {
    Ok,
    TooShort,
    MissesCharacters,
    ContainsTrivialSequence,
}

/// Result of `check_pin_complexity`. The order maps to mojo and must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinComplexityResult {
    Ok,
    TooShort,
    ContainsOrderedSequence,
    ContainsRepeatingDigits,
    ContainsNonDigits,
}

/// The rules used to validate a password.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PasswordValidationRules {
    min_length: usize,
    min_classes: usize,
    check_non_pin: bool,
    check_trivial_sequence: bool,
}

const DEFAULT_PASSWORD_VALIDATION_RULES: PasswordValidationRules = PasswordValidationRules {
    min_length: 1,
    min_classes: 0,
    check_non_pin: false,
    check_trivial_sequence: false,
};

fn get_password_complexity_validation_rules(
    complexity: LocalAuthFactorsComplexity,
) -> PasswordValidationRules {
    match complexity {
        LocalAuthFactorsComplexity::None => DEFAULT_PASSWORD_VALIDATION_RULES,
        LocalAuthFactorsComplexity::Low => PasswordValidationRules {
            min_length: 6,
            min_classes: 0,
            check_non_pin: true,
            check_trivial_sequence: false,
        },
        LocalAuthFactorsComplexity::Medium => PasswordValidationRules {
            min_length: 8,
            min_classes: 2,
            check_non_pin: false,
            check_trivial_sequence: true,
        },
        LocalAuthFactorsComplexity::High => PasswordValidationRules {
            min_length: 12,
            min_classes: 4,
            check_non_pin: false,
            check_trivial_sequence: true,
        },
    }
}

/// The rules used to validate a PIN.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PinValidationRules {
    min_length: usize,
    check_trivial_sequence: bool,
}

const DEFAULT_PIN_VALIDATION_RULES: PinValidationRules = PinValidationRules {
    min_length: 1,
    check_trivial_sequence: false,
};

fn get_pin_complexity_validation_rules(
    complexity: LocalAuthFactorsComplexity,
) -> PinValidationRules {
    match complexity {
        LocalAuthFactorsComplexity::None => DEFAULT_PIN_VALIDATION_RULES,
        LocalAuthFactorsComplexity::Low => PinValidationRules {
            min_length: 4,
            check_trivial_sequence: false,
        },
        LocalAuthFactorsComplexity::Medium => PinValidationRules {
            min_length: 6,
            check_trivial_sequence: true,
        },
        LocalAuthFactorsComplexity::High => PinValidationRules {
            min_length: 8,
            check_trivial_sequence: true,
        },
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CharClass {
    Digit,
    Lower,
    Upper,
    Symbol,
    Other,
}

/// Reads one UTF-8 character at `*index`, like `base::ReadUnicodeCharacter`.
///
/// On success `*index` is moved to the last byte of the character, so that a
/// `+ 1` in the caller moves to the next one. On failure it is moved past the
/// bad byte, and the caller decides what to do. A bad byte is skipped one at a
/// time, which differs from ICU for some truncated sequences.
fn read_unicode_character(bytes: &[u8], index: &mut usize) -> Option<u32> {
    let start = *index;
    let lead = *bytes.get(start)?;
    if lead < 0x80 {
        return Some(u32::from(lead));
    }
    let width = match lead {
        0xC2..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF4 => 4,
        _ => {
            return None;
        }
    };
    let Some(slice) = bytes.get(start..start.saturating_add(width)) else {
        *index = start;
        return None;
    };
    match std::str::from_utf8(slice) {
        Ok(text) => {
            let c = text.chars().next()?;
            *index = start + width - 1;
            Some(u32::from(c))
        }
        Err(_) => None,
    }
}

/// `base::CountUnicodeCharacters`: the number of characters, or `None` if the
/// bytes are not valid UTF-8.
fn count_unicode_characters(bytes: &[u8]) -> Option<usize> {
    std::str::from_utf8(bytes)
        .ok()
        .map(|text| text.chars().count())
}

fn get_char_class(c: u32) -> CharClass {
    let Some(ch) = char::from_u32(c) else {
        return CharClass::Other;
    };
    // `u_isdigit` is the general category Nd. See `lib.rs`.
    if ch.is_numeric() {
        return CharClass::Digit;
    }
    if ch.is_lowercase() {
        return CharClass::Lower;
    }
    if ch.is_uppercase() {
        return CharClass::Upper;
    }
    // Uncased alphabetic characters (e.g. Arabic, CJK) count as letters.
    if ch.is_alphabetic() {
        return CharClass::Lower;
    }
    // `u_isgraph` and not `u_isalnum`.
    if !ch.is_whitespace() && !ch.is_control() {
        return CharClass::Symbol;
    }
    CharClass::Other
}

/// Returns true if the password contains four or more:
/// - repeating characters (e.g. "aaaa", "@@@@"),
/// - sequential letters or numbers (e.g. "abcd", "ABCD", "9876").
fn contains_trivial_sequence(password: &[u8]) -> bool {
    const MIN_SEQ: i64 = 4;
    let mut inc: i64 = 1;
    let mut dec: i64 = 1;
    let mut same: i64 = 1;

    // -1 stands for "no previous character".
    let mut prev: i64 = -1;
    let mut i: usize = 0;
    // The C++ loop stops at the first invalid character.
    while let Some(cur) = read_unicode_character(password, &mut i) {
        let cur = i64::from(cur);
        if prev != -1 {
            let same_class = get_char_class(cur as u32) == get_char_class(prev as u32);
            let is_alphanum = get_char_class(cur as u32) != CharClass::Symbol;

            // Increment valid same-class streaks. Symbols can only repeat.
            inc = if same_class && is_alphanum && cur == prev + 1 {
                inc + 1
            } else {
                1
            };
            dec = if same_class && is_alphanum && cur == prev - 1 {
                dec + 1
            } else {
                1
            };
            same = if same_class && cur == prev {
                same + 1
            } else {
                1
            };

            if inc >= MIN_SEQ || dec >= MIN_SEQ || same >= MIN_SEQ {
                return true;
            }
        }
        prev = cur;
        i += 1;
    }

    false
}

/// Returns true for inputs like "6789" or "6543" (but not for "8901": a wrap
/// around is not a sequence).
fn is_ordered_sequence(pin: &[u8]) -> bool {
    let mut is_increasing = true;
    let mut is_decreasing = true;

    for pair in pin.windows(2) {
        let (prev, curr) = (pair[0], pair[1]);
        is_increasing = is_increasing && curr == prev.wrapping_add(1);
        is_decreasing = is_decreasing && curr == prev.wrapping_sub(1);
    }

    is_increasing || is_decreasing
}

/// Returns true for inputs like "0000". An empty input is false.
fn is_repeating_digits(pin: &[u8]) -> bool {
    match pin.first() {
        None => false,
        Some(first) => pin.iter().all(|c| c == first),
    }
}

/// Checks the complexity of `password` according to the
/// `LocalAuthFactorsComplexity` policy.
pub fn check_password_complexity(
    password: &[u8],
    complexity: LocalAuthFactorsComplexity,
) -> PasswordComplexityResult {
    let mut has_digit = false;
    let mut has_lower = false;
    let mut has_upper = false;
    let mut has_symbol = false;

    let mut i: usize = 0;
    while i < password.len() {
        let Some(c) = read_unicode_character(password, &mut i) else {
            i += 1;
            continue;
        };
        match get_char_class(c) {
            CharClass::Digit => has_digit = true,
            CharClass::Lower => has_lower = true,
            CharClass::Upper => has_upper = true,
            CharClass::Symbol => has_symbol = true,
            CharClass::Other => {}
        }
        i += 1;
    }

    let different_classes = usize::from(has_digit)
        + usize::from(has_lower)
        + usize::from(has_upper)
        + usize::from(has_symbol);
    let length = count_unicode_characters(password).unwrap_or(0);
    let rules = get_password_complexity_validation_rules(complexity);

    if length < rules.min_length {
        return PasswordComplexityResult::TooShort;
    }

    if (rules.check_non_pin && !(has_lower || has_upper || has_symbol))
        || different_classes < rules.min_classes
    {
        return PasswordComplexityResult::MissesCharacters;
    }

    if rules.check_trivial_sequence && contains_trivial_sequence(password) {
        return PasswordComplexityResult::ContainsTrivialSequence;
    }

    PasswordComplexityResult::Ok
}

/// Checks the complexity of `pin` according to the `LocalAuthFactorsComplexity`
/// policy.
pub fn check_pin_complexity(
    pin: &[u8],
    complexity: LocalAuthFactorsComplexity,
) -> PinComplexityResult {
    // Check that the pin contains only digits.
    if !pin.iter().all(u8::is_ascii_digit) {
        return PinComplexityResult::ContainsNonDigits;
    }

    let rules = get_pin_complexity_validation_rules(complexity);

    if pin.len() < rules.min_length {
        return PinComplexityResult::TooShort;
    }

    if rules.check_trivial_sequence {
        if is_ordered_sequence(pin) {
            return PinComplexityResult::ContainsOrderedSequence;
        }
        if is_repeating_digits(pin) {
            return PinComplexityResult::ContainsRepeatingDigits;
        }
    }

    PinComplexityResult::Ok
}

#[cfg(test)]
mod tests {
    use super::*;

    use LocalAuthFactorsComplexity as Complexity;
    use PasswordComplexityResult as PwResult;
    use PinComplexityResult as PinResult;

    #[test]
    fn password_complexity() {
        // clang-format off
        let cases: &[(&str, &str, Complexity, PwResult)] = &[
            // kNone tests (Length >= 1).
            ("NoneEmpty", "", Complexity::None, PwResult::TooShort),
            ("NoneShort", "z", Complexity::None, PwResult::Ok),
            ("NoneLong", "a9B!qPz~wO", Complexity::None, PwResult::Ok),
            ("NoneAnyChar", "@", Complexity::None, PwResult::Ok),
            // kLow tests (Length >= 6, must not be all digits).
            ("LowTooShort", "aB1!", Complexity::Low, PwResult::TooShort),
            (
                "LowJustEnoughAllDigit",
                "987654",
                Complexity::Low,
                PwResult::MissesCharacters,
            ),
            (
                "LowJustEnoughWithLower",
                "pqrstu",
                Complexity::Low,
                PwResult::Ok,
            ),
            (
                "LowJustEnoughWithUpper",
                "ZYXWVU",
                Complexity::Low,
                PwResult::Ok,
            ),
            (
                "LowJustEnoughWithSymbol",
                "$%^&*()",
                Complexity::Low,
                PwResult::Ok,
            ),
            (
                "LowJustEnoughMixedAlpha",
                "KzFwXm",
                Complexity::Low,
                PwResult::Ok,
            ),
            (
                "LowJustEnoughMixedAll",
                "jHkS;2",
                Complexity::Low,
                PwResult::Ok,
            ),
            ("LowLong", "QuErTyUiOp", Complexity::Low, PwResult::Ok),
            ("LowMixedChars", "P@sswOrd", Complexity::Low, PwResult::Ok),
            // kMedium tests (Length >= 8, >= 2 character classes).
            (
                "MediumTooShort",
                "aB1!dEf",
                Complexity::Medium,
                PwResult::TooShort,
            ),
            (
                "MediumJustEnough1ClassLower",
                "qwertyui",
                Complexity::Medium,
                PwResult::MissesCharacters,
            ),
            (
                "MediumJustEnough1ClassUpper",
                "ASDFGHJK",
                Complexity::Medium,
                PwResult::MissesCharacters,
            ),
            (
                "MediumJustEnough1ClassDigit",
                "19283746",
                Complexity::Medium,
                PwResult::MissesCharacters,
            ),
            (
                "MediumJustEnough1ClassSymbol",
                "~!@#$%^&",
                Complexity::Medium,
                PwResult::MissesCharacters,
            ),
            (
                "MediumJustEnough2ClassLU",
                "PqRstUvW",
                Complexity::Medium,
                PwResult::Ok,
            ),
            (
                "MediumJustEnough2ClassLD",
                "mnbvcxz1",
                Complexity::Medium,
                PwResult::Ok,
            ),
            (
                "MediumJustEnough2ClassLS",
                "lkjhgfd?",
                Complexity::Medium,
                PwResult::Ok,
            ),
            (
                "MediumJustEnough2ClassUD",
                "ZXCVBNM8",
                Complexity::Medium,
                PwResult::Ok,
            ),
            (
                "MediumJustEnough2ClassUS",
                "QAZWSXED:",
                Complexity::Medium,
                PwResult::Ok,
            ),
            (
                "MediumJustEnough2ClassDS",
                "74185296+",
                Complexity::Medium,
                PwResult::Ok,
            ),
            (
                "MediumJustEnough3ClassLUD",
                "xYxYzZa1",
                Complexity::Medium,
                PwResult::Ok,
            ),
            (
                "MediumJustEnough3ClassLUS",
                "aBcDeFg@",
                Complexity::Medium,
                PwResult::Ok,
            ),
            (
                "MediumJustEnough4ClassLUNDS",
                "JkLpMqR7$",
                Complexity::Medium,
                PwResult::Ok,
            ),
            (
                "MediumLong2Class",
                "zxcvbnm,./1",
                Complexity::Medium,
                PwResult::Ok,
            ),
            // kHigh tests (Length >= 12, all 4 character classes).
            (
                "HighTooShort",
                "aB1!dEfGhIj",
                Complexity::High,
                PwResult::TooShort,
            ),
            (
                "HighJustEnoughNoDigit",
                "PqRsTuVwXyZ!",
                Complexity::High,
                PwResult::MissesCharacters,
            ),
            (
                "HighJustEnoughNoLower",
                "ASDFGHJK123$",
                Complexity::High,
                PwResult::MissesCharacters,
            ),
            (
                "HighJustEnoughNoUpper",
                "zxcvbnm123?/",
                Complexity::High,
                PwResult::MissesCharacters,
            ),
            (
                "HighJustEnoughNoSymbol",
                "QwErTyUiOp12",
                Complexity::High,
                PwResult::MissesCharacters,
            ),
            (
                "HighJustEnoughAll4",
                "aB1!dEfGhIjK",
                Complexity::High,
                PwResult::Ok,
            ),
            (
                "HighLongAll4",
                "mYpA55wOrd!sVeRy5eCuRe",
                Complexity::High,
                PwResult::Ok,
            ),
            (
                "HighVar1",
                "G00gL3%P@$$wOrd",
                Complexity::High,
                PwResult::Ok,
            ),
            (
                "HighVar2",
                "1s~Th1s_L0ng_En0ugH",
                Complexity::High,
                PwResult::Ok,
            ),
            (
                "HighVar3",
                "cOmPlExItY-Rul3z!23",
                Complexity::High,
                PwResult::Ok,
            ),
            // Identical characters (max 3 allowed).
            (
                "Medium3IdenticalPass",
                "aaa12356",
                Complexity::Medium,
                PwResult::Ok,
            ),
            (
                "Medium4IdenticalFail",
                "aaaa1234",
                Complexity::Medium,
                PwResult::ContainsTrivialSequence,
            ),
            (
                "Medium5IdenticalFail",
                "aaaaa123",
                Complexity::Medium,
                PwResult::ContainsTrivialSequence,
            ),
            (
                "Medium5IdenticalEndFail",
                "123aaaaa",
                Complexity::Medium,
                PwResult::ContainsTrivialSequence,
            ),
            (
                "High3IdenticalPass",
                "aaaB1!dEfGhi",
                Complexity::High,
                PwResult::Ok,
            ),
            (
                "High4IdenticalFail",
                "aaaaB1!dEfGh",
                Complexity::High,
                PwResult::ContainsTrivialSequence,
            ),
            (
                "High5IdenticalFail",
                "aaaaaB1!dEfG",
                Complexity::High,
                PwResult::ContainsTrivialSequence,
            ),
            (
                "LowIgnoresIdentical",
                "aaaaa1",
                Complexity::Low,
                PwResult::Ok,
            ),
            // Alphabetical / numerical sequences (max 3 allowed).
            (
                "Medium3SeqPass",
                "abc13579",
                Complexity::Medium,
                PwResult::Ok,
            ),
            (
                "Medium4SeqFail",
                "abcd1234",
                Complexity::Medium,
                PwResult::ContainsTrivialSequence,
            ),
            (
                "Medium5SeqIncFail",
                "abcde123",
                Complexity::Medium,
                PwResult::ContainsTrivialSequence,
            ),
            (
                "Medium5SeqDecFail",
                "edcba123",
                Complexity::Medium,
                PwResult::ContainsTrivialSequence,
            ),
            (
                "High3SeqPass",
                "abcB1!fGhIjk",
                Complexity::High,
                PwResult::Ok,
            ),
            (
                "High4SeqFail",
                "abcdB1!EfGhI",
                Complexity::High,
                PwResult::ContainsTrivialSequence,
            ),
            (
                "High5SeqIncFail",
                "abcdeB1!fGhI",
                Complexity::High,
                PwResult::ContainsTrivialSequence,
            ),
            (
                "High5SeqDecFail",
                "654321abCD!@",
                Complexity::High,
                PwResult::ContainsTrivialSequence,
            ),
            (
                "LowIgnoresSequence",
                "abcde1",
                Complexity::Low,
                PwResult::Ok,
            ),
            // Cross-class ASCII sequences.
            (
                "MediumCrossClassIncPass",
                "XYZ[\\123",
                Complexity::Medium,
                PwResult::Ok,
            ),
            (
                "MediumCrossClassDecPass",
                "{zyx1357",
                Complexity::Medium,
                PwResult::Ok,
            ),
            (
                "MediumCrossClassPunctDigitPass",
                "-./012ab",
                Complexity::Medium,
                PwResult::Ok,
            ),
            // Mixed delta sequence (not a single continuous run).
            (
                "MediumMixedDeltaPass",
                "abce1357",
                Complexity::Medium,
                PwResult::Ok,
            ),
            // Symbol sequence passes, symbol repetition fails.
            (
                "HighSymbolSequencePass",
                "aA1#$%&'()*+,-./",
                Complexity::High,
                PwResult::Ok,
            ),
            (
                "HighSymbolRepetitionFail",
                "aA1!B2c3@@@@@@",
                Complexity::High,
                PwResult::ContainsTrivialSequence,
            ),
            // Off by one errors at symbol <-> alnum boundaries.
            // ASCII 0x5D to 0x65: ]^_`abcde
            (
                "MediumSymbolLowerBoundaryPass",
                "]^_ab123",
                Complexity::Medium,
                PwResult::Ok,
            ),
            (
                "MediumSymbolLowerBoundaryFail",
                "]^_`abcd",
                Complexity::Medium,
                PwResult::ContainsTrivialSequence,
            ),
            // Unicode characters (counting code points).
            (
                "UnicodeLowShort",
                "aa👋",
                Complexity::Low,
                PwResult::TooShort,
            ),
            (
                "UnicodeLowJustEnough",
                "aaaaa👋",
                Complexity::Low,
                PwResult::Ok,
            ),
            (
                "UnicodeMediumShort",
                "👋👋👋👋👋👋a",
                Complexity::Medium,
                PwResult::TooShort,
            ),
            (
                "UnicodeMediumPass",
                "👋👋👋aa111",
                Complexity::Medium,
                PwResult::Ok,
            ),
            (
                "UnicodeMediumSequence",
                "👋👋👋👋aa11",
                Complexity::Medium,
                PwResult::ContainsTrivialSequence,
            ),
            (
                "UnicodeNonLatin",
                "čćšđža1!abcd",
                Complexity::High,
                PwResult::MissesCharacters,
            ),
            (
                "UnicodeNonLatinPass",
                "čćšđžaaAA11!!",
                Complexity::High,
                PwResult::Ok,
            ),
            // Uncased scripts and multi-byte sequences.
            ("ArabicUncasedLow", "العربية", Complexity::Low, PwResult::Ok),
            (
                "JapaneseUncasedLow",
                "あいうえおか",
                Complexity::Low,
                PwResult::Ok,
            ),
        ];
        // clang-format on

        for (name, password, complexity, expected) in cases {
            assert_eq!(
                *expected,
                check_password_complexity(password.as_bytes(), *complexity),
                "Test case: {name}"
            );
        }
    }

    #[test]
    fn pin_complexity() {
        // clang-format off
        let cases: &[(&str, &str, Complexity, PinResult)] = &[
            // Non-digit tests.
            (
                "NonDigitNone",
                "a123",
                Complexity::None,
                PinResult::ContainsNonDigits,
            ),
            (
                "NonDigitLow",
                "12b3",
                Complexity::Low,
                PinResult::ContainsNonDigits,
            ),
            (
                "NonDigitMedium",
                "123c45",
                Complexity::Medium,
                PinResult::ContainsNonDigits,
            ),
            (
                "NonDigitHigh",
                "1234d567",
                Complexity::High,
                PinResult::ContainsNonDigits,
            ),
            (
                "NonDigitSpace",
                " 123",
                Complexity::None,
                PinResult::ContainsNonDigits,
            ),
            (
                "NonDigitSymbol",
                "44%4",
                Complexity::None,
                PinResult::ContainsNonDigits,
            ),
            ("NonDigitGood", "123", Complexity::None, PinResult::Ok),
            // kNone tests (Length >= 1).
            ("NoneEmpty", "", Complexity::None, PinResult::TooShort),
            ("NoneShort", "1", Complexity::None, PinResult::Ok),
            ("NoneLong", "1234567890", Complexity::None, PinResult::Ok),
            // kLow tests (Length >= 4).
            ("LowTooShort", "123", Complexity::Low, PinResult::TooShort),
            ("LowJustEnough", "1234", Complexity::Low, PinResult::Ok),
            (
                "LowRepeatingAllowed",
                "1111",
                Complexity::Low,
                PinResult::Ok,
            ),
            (
                "LowIncreasingAllowed",
                "1234",
                Complexity::Low,
                PinResult::Ok,
            ),
            (
                "LowDecreasingAllowed",
                "4321",
                Complexity::Low,
                PinResult::Ok,
            ),
            ("LowLong", "12345", Complexity::Low, PinResult::Ok),
            // kMedium tests (Length >= 6, no ordered or repeating).
            (
                "MediumTooShort",
                "12345",
                Complexity::Medium,
                PinResult::TooShort,
            ),
            (
                "MediumJustEnoughGood",
                "132456",
                Complexity::Medium,
                PinResult::Ok,
            ),
            (
                "MediumJustEnoughRepeating",
                "111111",
                Complexity::Medium,
                PinResult::ContainsRepeatingDigits,
            ),
            (
                "MediumJustEnoughIncreasing",
                "123456",
                Complexity::Medium,
                PinResult::ContainsOrderedSequence,
            ),
            (
                "MediumJustEnoughDecreasing",
                "654321",
                Complexity::Medium,
                PinResult::ContainsOrderedSequence,
            ),
            (
                "MediumLongGood",
                "1324567",
                Complexity::Medium,
                PinResult::Ok,
            ),
            (
                "MediumLongRepeating",
                "2222222",
                Complexity::Medium,
                PinResult::ContainsRepeatingDigits,
            ),
            (
                "MediumLongIncreasing",
                "0123456",
                Complexity::Medium,
                PinResult::ContainsOrderedSequence,
            ),
            (
                "MediumLongDecreasing",
                "9876543",
                Complexity::Medium,
                PinResult::ContainsOrderedSequence,
            ),
            (
                "MediumPartialSequence",
                "123567",
                Complexity::Medium,
                PinResult::Ok,
            ),
            // kHigh tests (Length >= 8, no ordered or repeating).
            (
                "HighTooShort",
                "1234567",
                Complexity::High,
                PinResult::TooShort,
            ),
            (
                "HighJustEnoughGood",
                "13245678",
                Complexity::High,
                PinResult::Ok,
            ),
            (
                "HighJustEnoughRepeating",
                "11111111",
                Complexity::High,
                PinResult::ContainsRepeatingDigits,
            ),
            (
                "HighJustEnoughIncreasing",
                "12345678",
                Complexity::High,
                PinResult::ContainsOrderedSequence,
            ),
            (
                "HighJustEnoughDecreasing",
                "87654321",
                Complexity::High,
                PinResult::ContainsOrderedSequence,
            ),
            ("HighLongGood", "132456789", Complexity::High, PinResult::Ok),
            (
                "HighLongRepeating",
                "333333333",
                Complexity::High,
                PinResult::ContainsRepeatingDigits,
            ),
            (
                "HighLongIncreasing",
                "012345678",
                Complexity::High,
                PinResult::ContainsOrderedSequence,
            ),
            (
                "HighLongDecreasing",
                "987654321",
                Complexity::High,
                PinResult::ContainsOrderedSequence,
            ),
            (
                "HighPartialSequence",
                "01234578",
                Complexity::High,
                PinResult::Ok,
            ),
        ];
        // clang-format on

        for (name, pin, complexity, expected) in cases {
            assert_eq!(
                *expected,
                check_pin_complexity(pin.as_bytes(), *complexity),
                "Test case: {name}"
            );
        }
    }

    #[test]
    fn invalid_utf8_password_is_skipped_and_not_counted() {
        // 0xFF is not UTF-8, so the length is 0 and the password is too short.
        assert_eq!(
            check_password_complexity(&[0xff, b'a', b'b', b'c', b'd', b'e'], Complexity::Low),
            PwResult::TooShort
        );
    }
}
