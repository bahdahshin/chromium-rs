// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/generation/password_generator.{h,cc}`.
//!
//! The C++ functions are in `namespace autofill`. The random numbers come from
//! a `chromium_base::token::Random` source: `generate_password` uses the system
//! source, and `generate_password_with_random` takes one so that tests can fix
//! the numbers. The shuffle is a Fisher-Yates shuffle over the same source, so
//! the exact passwords differ from the C++ for the same seed.

use chromium_base::feature::FeatureList;
use chromium_base::token::{Random, SystemRandom};
use chromium_proto::components::autofill::core::browser::proto::password_requirements::{
    PasswordRequirementsSpec, PasswordRequirementsSpec_CharacterClass,
};
use components_password_manager_s1::browser::password_string::PasswordString;
use components_password_manager_s1::common::password_manager_constants::{
    MINIMUM_PASSWORD_LENGTH, SPECIAL_SYMBOLS,
};

/// `kDefaultPasswordLength`.
pub const DEFAULT_PASSWORD_LENGTH: u32 = 15;

const LOWER_CASE_CHARS: &str = "abcdefghijkmnpqrstuvwxyz";
const UPPER_CASE_CHARS: &str = "ABCDEFGHJKLMNPQRSTUVWXYZ";
const ALPHABETIC_CHARS: &str = "abcdefghijkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ";
const DIGITS: &str = "23456789";
const SYMBOLS: &str = "-_.:!";

/// The `PasswordRequirementsSpec` of the C++ `MergeFrom` for these messages:
/// a set scalar field of `src` replaces the one in `dst`, message fields merge
/// recursively, and unknown fields are appended.
fn merge_character_class(
    dst: &mut PasswordRequirementsSpec_CharacterClass,
    src: &PasswordRequirementsSpec_CharacterClass,
) {
    if src.character_set.is_some() {
        dst.character_set.clone_from(&src.character_set);
    }
    if src.min.is_some() {
        dst.min = src.min;
    }
    if src.max.is_some() {
        dst.max = src.max;
    }
    dst.unknown_fields.extend_from_slice(&src.unknown_fields);
}

fn merge_spec(dst: &mut PasswordRequirementsSpec, src: &PasswordRequirementsSpec) {
    if src.priority.is_some() {
        dst.priority = src.priority;
    }
    if src.spec_version.is_some() {
        dst.spec_version = src.spec_version;
    }
    if src.min_length.is_some() {
        dst.min_length = src.min_length;
    }
    if src.max_length.is_some() {
        dst.max_length = src.max_length;
    }
    let classes = [
        (&mut dst.lower_case, &src.lower_case),
        (&mut dst.upper_case, &src.upper_case),
        (&mut dst.alphabetic, &src.alphabetic),
        (&mut dst.numeric, &src.numeric),
        (&mut dst.symbols, &src.symbols),
    ];
    for (dst_class, src_class) in classes {
        if let Some(src_class) = src_class {
            merge_character_class(dst_class.get_or_insert_with(Default::default), src_class);
        }
    }
    dst.unknown_fields.extend_from_slice(&src.unknown_fields);
}

/// `BuildDefaultSpec()`: the spec that every generated password starts from.
fn build_default_spec() -> PasswordRequirementsSpec {
    // The fields are set in the order of their proto field numbers.
    let class = |character_set: &str, min: u32, max: u32| PasswordRequirementsSpec_CharacterClass {
        character_set: Some(character_set.to_string()),
        min: Some(min),
        max: Some(max),
        unknown_fields: Vec::new(),
    };
    // `std::numeric_limits<int32_t>::max()`.
    let int32_max = i32::MAX as u32;
    PasswordRequirementsSpec {
        priority: Some(0),
        spec_version: Some(1),
        // min_length and max_length remain unset, so that
        // DEFAULT_PASSWORD_LENGTH is used.
        min_length: None,
        max_length: None,
        lower_case: Some(class(LOWER_CASE_CHARS, 1, int32_max)),
        upper_case: Some(class(UPPER_CASE_CHARS, 1, int32_max)),
        alphabetic: Some(class(ALPHABETIC_CHARS, 0, 0)),
        numeric: Some(class(DIGITS, 1, int32_max)),
        symbols: Some(class(SYMBOLS, 0, 0)),
        unknown_fields: Vec::new(),
    }
}

/// `IsDifficultToRead()`: true if two equal `-` or `_` are next to each other.
fn is_difficult_to_read(password: &[u16]) -> bool {
    password.windows(2).any(|pair| {
        pair[0] == pair[1] && (pair[0] == u16::from(b'-') || pair[0] == u16::from(b'_'))
    })
}

/// A character class while a password is generated.
struct ClassState {
    characters: Vec<u16>,
    min: u32,
    max: u32,
}

/// Returns a random index in `0..len`. `len` is never 0 at the call sites: the
/// classes are only used when they have characters. 0 is returned otherwise.
fn random_index(rng: &dyn Random, len: usize) -> usize {
    let Ok(range) = u64::try_from(len) else {
        return 0;
    };
    if range == 0 {
        return 0;
    }
    // Numbers past the last full range would make the first ones likelier.
    let limit = u64::MAX - u64::MAX % range;
    let mut number = rng.next_u64();
    while number >= limit {
        number = rng.next_u64();
    }
    usize::try_from(number % range).unwrap_or(0)
}

/// `GenerateMaxEntropyPassword()`.
fn generate_max_entropy_password(spec: &PasswordRequirementsSpec, rng: &dyn Random) -> Vec<u16> {
    // Determine the target length.
    let mut target_length = DEFAULT_PASSWORD_LENGTH;
    if spec.has_min_length() {
        target_length = target_length.max(spec.min_length());
    }
    if spec.has_max_length() {
        target_length = target_length.min(spec.max_length());
    }
    // Avoid excessively long passwords.
    let target_length = usize::try_from(target_length.min(200)).unwrap_or(200);

    let mut password: Vec<u16> = Vec::with_capacity(target_length);

    // The classes that have not been fully used, and their characters. The
    // character sets are checked in the C++ order.
    let mut classes: Vec<ClassState> = Vec::new();
    let character_classes = [
        spec.lower_case(),
        spec.upper_case(),
        spec.alphabetic(),
        spec.numeric(),
        spec.symbols(),
    ];
    for character_class in character_classes {
        let mut min = character_class.min();
        let mut max = character_class.max();
        // If the character set is empty, no characters can be taken from it.
        if character_class.character_set().is_empty() {
            max = 0;
        }
        // If the maximum is smaller than the minimum, limit the minimum.
        if max < min {
            min = max;
        }
        if max > 0 {
            classes.push(ClassState {
                characters: character_class.character_set().encode_utf16().collect(),
                min,
                max,
            });
        }
    }

    // Generate the minimum number of characters of each class, as long as the
    // target length is not reached. A spec that asks for more is cut short.
    for class in &mut classes {
        while class.min > 0 && password.len() < target_length {
            let index = random_index(rng, class.characters.len());
            if let Some(&c) = class.characters.get(index) {
                password.push(c);
            }
            class.min = class.min.saturating_sub(1);
            class.max = class.max.saturating_sub(1);
        }
    }

    // Fill the rest of the password with random characters.
    while password.len() < target_length {
        // The number of characters in all classes that may still be used.
        let number_of_possible_chars: usize = classes
            .iter()
            .filter(|class| class.max > 0)
            .map(|class| class.characters.len())
            .sum();
        if number_of_possible_chars == 0 {
            break;
        }
        let mut choice = random_index(rng, number_of_possible_chars);
        // Find the class of the chosen character and take it.
        for class in &mut classes {
            if class.max == 0 {
                continue;
            }
            let size_of_class = class.characters.len();
            if choice < size_of_class {
                if let Some(&c) = class.characters.get(choice) {
                    password.push(c);
                }
                class.max -= 1;
                break;
            }
            choice -= size_of_class;
        }
    }

    // The password so far has the required characters at the beginning, so
    // shuffle it. Up to 5 more shuffles are made while `--` or `__` remains.
    // The C++ unit tests do not check that '--' and '__' are eliminated, as
    // crbug.com/41391422 asks for once the generated string can be controlled.
    let mut remaining_attempts = 5;
    loop {
        shuffle(&mut password, rng);
        if !is_difficult_to_read(&password) {
            break;
        }
        if remaining_attempts == 0 {
            break;
        }
        remaining_attempts -= 1;
    }
    password
}

/// `base::RandomShuffle()`: a Fisher-Yates shuffle.
fn shuffle(values: &mut [u16], rng: &dyn Random) {
    for i in (1..values.len()).rev() {
        let j = random_index(rng, i + 1);
        values.swap(i, j);
    }
}

/// `SanitizeRequirementsSpec()`: returns `spec`, or an empty spec if `spec` asks
/// for something that cannot be generated.
pub fn sanitize_requirements_spec(spec: &PasswordRequirementsSpec) -> PasswordRequirementsSpec {
    if spec.has_lower_case() && spec.lower_case().has_character_set() {
        return PasswordRequirementsSpec::default();
    }
    if spec.has_upper_case() && spec.upper_case().has_character_set() {
        return PasswordRequirementsSpec::default();
    }
    if spec.has_alphabetic() && spec.alphabetic().has_character_set() {
        return PasswordRequirementsSpec::default();
    }
    if spec.has_numeric() && spec.numeric().has_character_set() {
        return PasswordRequirementsSpec::default();
    }
    if spec.has_max_length() && i64::from(spec.max_length()) < i64::from(MINIMUM_PASSWORD_LENGTH) {
        return PasswordRequirementsSpec::default();
    }
    // A character set is checked byte by byte, as the C++ `char` values are.
    // Bytes outside ASCII are never in the set of special symbols.
    if spec.has_symbols()
        && spec.symbols().has_character_set()
        && !spec
            .symbols()
            .character_set()
            .bytes()
            .all(|b| SPECIAL_SYMBOLS.as_bytes().contains(&b))
    {
        return PasswordRequirementsSpec::default();
    }
    if spec.has_lower_case()
        && spec.lower_case().has_max()
        && spec.lower_case().max() == 0
        && spec.has_upper_case()
        && spec.upper_case().has_max()
        && spec.upper_case().max() == 0
        && spec.has_numeric()
        && spec.numeric().has_max()
        && spec.numeric().max() == 0
    {
        return PasswordRequirementsSpec::default();
    }
    spec.clone()
}

/// `ConditionallyAddNumericDigitsToAlphabet()`: a password without letters
/// may also use `0` and `1`.
pub fn conditionally_add_numeric_digits_to_alphabet(spec: &mut PasswordRequirementsSpec) {
    if spec.lower_case().max() == 0 && spec.upper_case().max() == 0 {
        let numeric = spec
            .numeric
            .get_or_insert_with(PasswordRequirementsSpec_CharacterClass::default);
        numeric
            .character_set
            .get_or_insert_with(String::new)
            .push_str("01");
    }
}

/// `GeneratePassword()` with the given random numbers.
///
/// # Panics
///
/// Panics if the generated password is shorter than 4 characters, which cannot
/// happen: the default spec always generates `DEFAULT_PASSWORD_LENGTH`.
pub fn generate_password_with_random(
    spec: &PasswordRequirementsSpec,
    rng: &dyn Random,
) -> PasswordString {
    generate_password_with_features(spec, rng, &FeatureList::default())
}

/// `GeneratePassword()` with the given random numbers and the feature state
/// `features`, which chooses the backing of the returned [`PasswordString`].
///
/// # Panics
///
/// See [`generate_password_with_random`].
pub fn generate_password_with_features(
    spec: &PasswordRequirementsSpec,
    rng: &dyn Random,
    features: &FeatureList,
) -> PasswordString {
    let mut actual_spec = build_default_spec();
    // Override all fields that are set in `spec`. Character classes are merged
    // recursively.
    merge_spec(&mut actual_spec, spec);
    // For passwords without letters, `0` and `1` are added to the digits.
    conditionally_add_numeric_digits_to_alphabet(&mut actual_spec);

    let mut password = generate_max_entropy_password(&actual_spec, rng);
    // Catch specs that cannot be satisfied.
    // Passwords from specs this short are never generated (b/40065733).
    if password.len() < 4 {
        password = generate_max_entropy_password(&build_default_spec(), rng);
    }
    assert!(4 <= password.len(), "generated password is too short");
    PasswordString::with_features(password, features)
}

/// `GeneratePassword()`, with the system random numbers.
///
/// # Panics
///
/// See [`generate_password_with_random`].
pub fn generate_password(spec: &PasswordRequirementsSpec) -> PasswordString {
    generate_password_with_random(spec, &SystemRandom)
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_password_manager_s1::browser::features::password_features::USE_PROCESS_BOUND_PASSWORD_STRING;

    const LOWER_CASE: &str = "lower_case";
    const UPPER_CASE: &str = "upper_case";
    const ALPHABETIC: &str = "alphabetic";
    const NUMERIC: &str = "numeric";
    const SYMBOL: &str = "symbol";
    const ALL_CLASSES_BUT_SYMBOLS: [&str; 4] = [LOWER_CASE, UPPER_CASE, ALPHABETIC, NUMERIC];
    const ALL_CLASSES_BUT_SYMBOLS_AND_ALPHABETIC: [&str; 3] = [LOWER_CASE, UPPER_CASE, NUMERIC];

    fn is_char_in_class(c: u16, class_name: &str) -> bool {
        match class_name {
            LOWER_CASE => (u16::from(b'a')..=u16::from(b'z')).contains(&c),
            UPPER_CASE => (u16::from(b'A')..=u16::from(b'Z')).contains(&c),
            ALPHABETIC => is_char_in_class(c, LOWER_CASE) || is_char_in_class(c, UPPER_CASE),
            NUMERIC => (u16::from(b'0')..=u16::from(b'9')).contains(&c),
            // The C++ test does not check symbols: they have no fixed definition.
            _ => panic!("Don't call is_char_in_class for symbols"),
        }
    }

    fn count_chars_in_class(password: &[u16], class_name: &str) -> usize {
        password
            .iter()
            .filter(|&&c| is_char_in_class(c, class_name))
            .count()
    }

    fn get_mutable_char_class<'a>(
        spec: &'a mut PasswordRequirementsSpec,
        class_name: &str,
    ) -> &'a mut PasswordRequirementsSpec_CharacterClass {
        let slot = match class_name {
            LOWER_CASE => &mut spec.lower_case,
            UPPER_CASE => &mut spec.upper_case,
            ALPHABETIC => &mut spec.alphabetic,
            NUMERIC => &mut spec.numeric,
            SYMBOL => &mut spec.symbols,
            _ => panic!("unknown character class"),
        };
        slot.get_or_insert_with(Default::default)
    }

    fn new_spec() -> PasswordRequirementsSpec {
        PasswordRequirementsSpec {
            spec_version: Some(1),
            ..Default::default()
        }
    }

    fn generate(spec: &PasswordRequirementsSpec) -> Vec<u16> {
        generate_password(spec).value()
    }

    fn length_of(spec: &PasswordRequirementsSpec) -> usize {
        generate(spec).len()
    }

    fn default_length() -> usize {
        usize::try_from(DEFAULT_PASSWORD_LENGTH).unwrap_or(0)
    }

    #[test]
    fn password_length_default() {
        assert_eq!(default_length(), length_of(&new_spec()));
    }

    #[test]
    fn returned_password_preserves_generated_value() {
        let mut spec = new_spec();
        {
            let lower = spec.lower_case.get_or_insert_with(Default::default);
            lower.character_set = Some("a".to_string());
            lower.min = Some(DEFAULT_PASSWORD_LENGTH);
        }
        get_mutable_char_class(&mut spec, UPPER_CASE).max = Some(0);
        get_mutable_char_class(&mut spec, NUMERIC).max = Some(0);
        // The C++ test runs both states of kUseProcessBoundPasswordString.
        let expected: Vec<u16> = "aaaaaaaaaaaaaaa".encode_utf16().collect();
        for use_process_bound_backing in [false, true] {
            let mut features = FeatureList::default();
            features.set_enabled(
                &USE_PROCESS_BOUND_PASSWORD_STRING,
                use_process_bound_backing,
            );
            let password = generate_password_with_features(&spec, &SystemRandom, &features);
            assert_eq!(password.size(), default_length());
            assert_eq!(password.value(), expected);
        }
    }

    #[test]
    fn conditionally_add_numeric_digits_to_alphabet_adds_digits() {
        let mut spec = new_spec();
        get_mutable_char_class(&mut spec, LOWER_CASE).max = Some(0);
        get_mutable_char_class(&mut spec, UPPER_CASE).max = Some(0);
        conditionally_add_numeric_digits_to_alphabet(&mut spec);
        let digits = spec.numeric().character_set().to_string();
        assert!(digits.contains('0'));
        assert!(digits.contains('1'));
    }

    #[test]
    fn conditionally_do_not_add_numeric_digits_to_alphabet() {
        // Only lower case letters.
        let mut spec = new_spec();
        get_mutable_char_class(&mut spec, LOWER_CASE).max = Some(1);
        get_mutable_char_class(&mut spec, UPPER_CASE).max = Some(0);
        conditionally_add_numeric_digits_to_alphabet(&mut spec);
        assert!(!spec.numeric().character_set().contains('0'));
        assert!(!spec.numeric().character_set().contains('1'));

        // Only upper case letters.
        get_mutable_char_class(&mut spec, LOWER_CASE).max = Some(0);
        get_mutable_char_class(&mut spec, UPPER_CASE).max = Some(1);
        conditionally_add_numeric_digits_to_alphabet(&mut spec);
        assert!(!spec.numeric().character_set().contains('0'));
        assert!(!spec.numeric().character_set().contains('1'));

        // Mixed case.
        get_mutable_char_class(&mut spec, LOWER_CASE).max = Some(1);
        get_mutable_char_class(&mut spec, UPPER_CASE).max = Some(1);
        conditionally_add_numeric_digits_to_alphabet(&mut spec);
        assert!(!spec.numeric().character_set().contains('0'));
        assert!(!spec.numeric().character_set().contains('1'));
    }

    #[test]
    fn password_length_max_length() {
        let mut spec = new_spec();
        spec.max_length = Some(DEFAULT_PASSWORD_LENGTH - 5);
        assert_eq!(default_length() - 5, length_of(&spec));
        // If max is higher than default, it does not matter.
        spec.max_length = Some(DEFAULT_PASSWORD_LENGTH + 5);
        assert_eq!(default_length(), length_of(&spec));
    }

    #[test]
    fn password_length_min_length() {
        let mut spec = new_spec();
        // If min is smaller than default, it does not matter.
        spec.min_length = Some(DEFAULT_PASSWORD_LENGTH - 5);
        assert_eq!(default_length(), length_of(&spec));
        // If a higher minimum length is explicitly set, use it.
        spec.min_length = Some(DEFAULT_PASSWORD_LENGTH + 5);
        assert_eq!(default_length() + 5, length_of(&spec));
    }

    #[test]
    fn password_length_min_and_max() {
        // A contradicting min and max length: the max length wins.
        let mut spec = new_spec();
        spec.min_length = Some(DEFAULT_PASSWORD_LENGTH + 5);
        spec.max_length = Some(DEFAULT_PASSWORD_LENGTH - 5);
        assert_eq!(default_length() - 5, length_of(&spec));
    }

    #[test]
    fn min_char_frequencies_respected() {
        for char_class in ALL_CLASSES_BUT_SYMBOLS {
            let mut spec = new_spec();
            let config = get_mutable_char_class(&mut spec, char_class);
            config.min = Some(10);
            config.max = Some(1000);
            let password = generate(&spec);
            assert!(
                count_chars_in_class(&password, char_class) >= 10,
                "{char_class}"
            );
        }
    }

    #[test]
    fn min_char_frequencies_insane() {
        // Nothing breaks if the min frequencies are way beyond what is possible.
        for char_class in ALL_CLASSES_BUT_SYMBOLS {
            let mut spec = new_spec();
            let config = get_mutable_char_class(&mut spec, char_class);
            config.min = Some(1000);
            config.max = Some(1000);
            let password = generate(&spec);
            assert!(
                count_chars_in_class(&password, char_class) >= 1,
                "{char_class}"
            );
            assert_eq!(default_length(), length_of(&spec));
        }
    }

    #[test]
    fn min_char_frequencies_bigger_than_max() {
        let mut spec = new_spec();
        spec.min_length = Some(15);
        spec.max_length = Some(15);
        for char_class in ALL_CLASSES_BUT_SYMBOLS_AND_ALPHABETIC {
            // The min is reduced to the max: each class has 5 representatives.
            let config = get_mutable_char_class(&mut spec, char_class);
            config.min = Some(10);
            config.max = Some(5);
        }
        let password = generate(&spec);
        for char_class in ALL_CLASSES_BUT_SYMBOLS_AND_ALPHABETIC {
            assert_eq!(
                5,
                count_chars_in_class(&password, char_class),
                "{char_class}"
            );
        }
        assert_eq!(15, password.len());
    }

    #[test]
    fn max_frequencies_respected() {
        for char_class in ALL_CLASSES_BUT_SYMBOLS_AND_ALPHABETIC {
            let mut spec = new_spec();
            get_mutable_char_class(&mut spec, char_class).max = Some(2);
            let password = generate(&spec);
            assert!(
                count_chars_in_class(&password, char_class) <= 2,
                "{char_class}"
            );
            // The other classes fill the password up to the desired length.
            assert_eq!(default_length(), length_of(&spec));
        }
    }

    #[test]
    fn max_frequencies_insufficient() {
        let mut spec = new_spec();
        spec.min_length = Some(15);
        spec.max_length = Some(15);
        // Limiting every class to 2 gives less than 15 characters.
        for char_class in ALL_CLASSES_BUT_SYMBOLS_AND_ALPHABETIC {
            get_mutable_char_class(&mut spec, char_class).max = Some(2);
        }
        // The resulting password can contain only 6 characters.
        assert_eq!(6, length_of(&spec));
    }

    #[test]
    fn character_set_can_be_overridden() {
        // Lower case chars are limited to 'a' and 'b', exactly 5 of them.
        let mut spec = new_spec();
        {
            let lower = spec.lower_case.get_or_insert_with(Default::default);
            lower.character_set = Some("ab".to_string());
            lower.min = Some(5);
            lower.max = Some(5);
        }
        let password = generate(&spec);
        let num_as_and_bs = password
            .iter()
            .filter(|&&c| c == u16::from(b'a') || c == u16::from(b'b'))
            .count();
        assert_eq!(5, num_as_and_bs);
    }

    #[test]
    fn all_characters_are_generated() {
        let mut spec = new_spec();
        {
            let lower = spec.lower_case.get_or_insert_with(Default::default);
            lower.character_set = Some("ab".to_string());
            lower.min = Some(5);
            lower.max = Some(5);
        }
        // The chance of not seeing both an 'a' and a 'b' in one run is 2/32.
        // If none of 100 passwords contains both, the generator does not use
        // the whole character set.
        let mut success = false;
        for _ in 0..100 {
            let password = generate(&spec);
            let num_as = password.iter().filter(|&&c| c == u16::from(b'a')).count();
            let num_bs = password.iter().filter(|&&c| c == u16::from(b'b')).count();
            if num_as > 0 && num_bs > 0 {
                success = true;
                break;
            }
        }
        assert!(success);
    }

    #[test]
    fn password_can_be_generated_with_empty_char_set() {
        // If the character set is empty, min and max are ignored.
        let mut spec = new_spec();
        {
            let lower = spec.lower_case.get_or_insert_with(Default::default);
            lower.character_set = Some(String::new());
            lower.min = Some(5);
            lower.max = Some(5);
        }
        let password = generate(&spec);
        assert_eq!(0, count_chars_in_class(&password, LOWER_CASE));
        assert_eq!(default_length(), length_of(&spec));
    }

    #[test]
    fn all_characters_forbidden() {
        let mut spec = new_spec();
        spec.min_length = Some(DEFAULT_PASSWORD_LENGTH + 2);
        spec.max_length = Some(DEFAULT_PASSWORD_LENGTH + 2);
        for char_class in ALL_CLASSES_BUT_SYMBOLS_AND_ALPHABETIC {
            get_mutable_char_class(&mut spec, char_class).max = Some(0);
        }
        // Without any usable character, the default spec is applied.
        assert_eq!(default_length(), length_of(&spec));
    }

    #[test]
    fn zero_length() {
        let mut spec = new_spec();
        spec.min_length = Some(0);
        spec.max_length = Some(0);
        // An empty password is replaced by one from the default spec.
        assert_eq!(default_length(), length_of(&spec));
    }

    #[test]
    fn sanitize_requirements_spec_accepts_valid_spec() {
        let mut spec = new_spec();
        spec.max_length = Some(12);
        spec.priority = Some(10);
        spec.lower_case = Some(PasswordRequirementsSpec_CharacterClass {
            min: Some(2),
            ..Default::default()
        });
        spec.symbols = Some(PasswordRequirementsSpec_CharacterClass {
            character_set: Some("!@#".to_string()),
            ..Default::default()
        });
        let sanitized = sanitize_requirements_spec(&spec);
        assert_eq!(12, sanitized.max_length());
        assert_eq!(10, sanitized.priority());
        assert_eq!(2, sanitized.lower_case().min());
        assert_eq!("!@#", sanitized.symbols().character_set());
    }

    #[test]
    fn sanitize_requirements_spec_rejects_invalid_spec() {
        let with_set = |set: &str| PasswordRequirementsSpec_CharacterClass {
            character_set: Some(set.to_string()),
            ..Default::default()
        };
        let spec_lower_case = PasswordRequirementsSpec {
            lower_case: Some(with_set("a")),
            ..Default::default()
        };
        let spec_upper_case = PasswordRequirementsSpec {
            upper_case: Some(with_set("A")),
            ..Default::default()
        };
        let spec_alphabetic = PasswordRequirementsSpec {
            alphabetic: Some(with_set("aA")),
            ..Default::default()
        };
        let spec_numeric = PasswordRequirementsSpec {
            numeric: Some(with_set("1")),
            ..Default::default()
        };
        let spec_short = PasswordRequirementsSpec {
            max_length: Some(4),
            ..Default::default()
        };
        let spec_symbols_with_letters = PasswordRequirementsSpec {
            symbols: Some(with_set("!@a")),
            ..Default::default()
        };
        let no_max = |max: u32| PasswordRequirementsSpec_CharacterClass {
            max: Some(max),
            ..Default::default()
        };
        let spec_no_alphanumeric = PasswordRequirementsSpec {
            lower_case: Some(no_max(0)),
            upper_case: Some(no_max(0)),
            numeric: Some(no_max(0)),
            ..Default::default()
        };
        for mut spec in [
            spec_lower_case,
            spec_upper_case,
            spec_alphabetic,
            spec_numeric,
            spec_short,
            spec_symbols_with_letters,
            spec_no_alphanumeric,
        ] {
            spec.priority = Some(100);
            let sanitized = sanitize_requirements_spec(&spec);
            assert!(!sanitized.has_priority());
            assert!(!sanitized.has_max_length());
            assert!(!sanitized.has_lower_case());
            assert!(!sanitized.has_upper_case());
            assert!(!sanitized.has_alphabetic());
            assert!(!sanitized.has_numeric());
            assert!(!sanitized.has_symbols());
        }
    }
}
