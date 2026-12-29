// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/url_formatter/spoof_checks/skeleton_generator.{h,cc}`.
//!
//! The skeleton generator uses ICU, which is not in a crate. The calls are
//! supplied by the caller: transliterators, the `UnicodeSet` of the Latin,
//! Greek and Cyrillic letters, and the spoof checker's skeleton. The logic
//! around the calls is ported here.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use components_autofill_s3::transliterator::Transliterator;

/// `Skeletons`: the skeleton strings of a hostname, as UTF-8.
pub type Skeletons = BTreeSet<String>;

/// `SkeletonMap`: the one-to-many mapping of a character to its skeletons. The
/// keys are UTF-16 code units, as `char16_t`.
pub type SkeletonMap = BTreeMap<u16, Skeletons>;

/// Maximum length of a hostname whose supplemental hostnames are computed. For
/// hostnames longer than this, the supplemental hostnames are empty.
const MAX_HOSTNAME_LENGTH_TO_COMPUTE_SUPPLEMENTAL_HOSTNAMES: usize = 32;

/// Maximum number of supplemental hostnames for a given input. If this number is
/// too high, the browser process may be DOSed. If it is too low, some lookalike
/// URLs may not be covered.
const MAX_SUPPLEMENTAL_HOSTNAMES: usize = 128;

/// Maximum number of characters with multiple skeletons in a hostname. Each one
/// can multiply the number of supplemental hostnames, so a hostname with too
/// many of them is not computed. Such a hostname is unlikely to be a convincing
/// spoof.
const MAX_CHARACTERS_WITH_MULTIPLE_SKELETONS: usize = 5;

/// Maximum number of supplemental skeletons for a given character.
const MAX_SUPPLEMENTAL_SKELETONS_PER_CHARACTER: usize = 3;

/// `icu::UnicodeSet`, as the skeleton generator uses it: whether every
/// character of a text is in the set.
pub trait UnicodeSet {
    /// `UnicodeSet::containsAll`.
    fn contains_all(&self, text: &[u16]) -> bool;
}

/// `uspoof_getSkeletonUnicodeString`: the skeleton of a text, in UTF-8.
pub trait SpoofChecker {
    /// Returns the skeleton, or `None` when ICU reports an error.
    fn get_skeleton(&self, text: &[u16]) -> Option<String>;
}

/// The ICU calls that the skeleton generator makes at construction.
pub trait SkeletonIcu {
    /// `base::i18n::CreateTransliterator(id)`. `None` when it fails.
    fn create_transliterator(&self, id: &str) -> Option<Box<dyn Transliterator>>;

    /// Creates the `icu::UnicodeSet` of `pattern`. `None` when it fails.
    fn create_unicode_set(&self, pattern: &str) -> Option<Box<dyn UnicodeSet>>;
}

/// The pattern of `lgc_letters_n_ascii_`: Latin, Greek and Cyrillic letters, the
/// digits, `.`, `-`, `_` and the combining marks U+0300 to U+0339.
const LGC_LETTERS_N_ASCII_PATTERN: &str =
    "[[:Latin:][:Greek:][:Cyrillic:][0-9\\u002e_\\u002d][\\u0300-\\u0339]]";

/// The mapping of `character_map_`. The characters that look like several
/// characters are mapped to their skeletons.
fn default_character_map() -> SkeletonMap {
    let mut character_map = SkeletonMap::new();
    let skeletons = |a: &str, b: &str| BTreeSet::from([a.to_string(), b.to_string()]);
    // Characters that look like multiple characters.
    character_map.insert(0x00FE, skeletons("b", "p")); // þ
    character_map.insert(0x0153, skeletons("ce", "oe")); // œ
                                                         // https://crbug.com/1250993:
    character_map.insert(0x0142, skeletons("l", "t")); // ł
                                                       // https://crbug.com/40072736:
    character_map.insert(0x0131, skeletons("l", "i")); // ı
                                                       // https://crbug.com/563001657:
    character_map.insert(0x0269, skeletons("l", "i")); // ɩ
    character_map
}

/// `SkeletonGenerator`: generates skeleton strings from hostnames. Two hostnames
/// are confusable if their skeletons are identical. See
/// <http://unicode.org/reports/tr39/>.
///
/// Transforming a hostname into skeletons has these steps: the diacritics are
/// removed when that is safe; supplemental hostnames are generated from the
/// manually curated one-to-many mapping; each one has the extra confusable
/// characters mapped; ICU computes the skeleton; and U+04CF is also mapped to a
/// lowercase L, for a second skeleton.
pub struct SkeletonGenerator<'a> {
    /// `lgc_letters_n_ascii_`.
    lgc_letters_n_ascii: Box<dyn UnicodeSet>,
    /// `diacritic_remover_`. Its rules remove diacritics.
    diacritic_remover: Box<dyn Transliterator>,
    /// `extra_confusable_mapper_`.
    extra_confusable_mapper: Box<dyn Transliterator>,
    /// The manually curated map of characters to their skeletons.
    character_map: SkeletonMap,
    /// The characters of `character_map` that have diacritics. They decide
    /// whether supplemental hostnames are computed with the diacritics.
    characters_with_multiple_skeletons_with_diacritics: BTreeSet<u16>,
    /// `checker_`.
    checker: &'a dyn SpoofChecker,
}

impl<'a> SkeletonGenerator<'a> {
    /// `SkeletonGenerator::SkeletonGenerator`. Returns `None` when one of the
    /// transliterators or the `UnicodeSet` cannot be created. C++ checks only
    /// the extra confusable mapper, with a DCHECK, and fails later for the
    /// others.
    pub fn new(checker: &'a dyn SpoofChecker, icu: &dyn SkeletonIcu) -> Option<Self> {
        // Used for diacritics removal before the skeleton calculation. This adds
        // "ł > l; ø > o; đ > d" to what the NFD, nonspacing-mark removal and NFC
        // rules do.
        // Open in C++ (jshin): Revisit "ł > l; ø > o" mapping.
        let diacritic_remover = icu.create_transliterator("und-t-und-x0-dropacc")?;
        // This set decides whether the slow transliteration that removes
        // diacritics is applied before the skeleton calculation.
        let lgc_letters_n_ascii = icu.create_unicode_set(LGC_LETTERS_N_ASCII_PATTERN)?;
        // Supplements the Unicode confusable list with additional URL spoof-check
        // mappings.
        // IMPORTANT: Adding a digit-lookalike? Add it to `digit_lookalikes_` in
        // `idn_spoof_checker.cc`, too.
        let extra_confusable_mapper = icu.create_transliterator("und-t-und-x0-xconf")?;

        let mut generator = SkeletonGenerator {
            lgc_letters_n_ascii,
            diacritic_remover,
            extra_confusable_mapper,
            character_map: default_character_map(),
            characters_with_multiple_skeletons_with_diacritics: BTreeSet::new(),
            checker,
        };
        // Finds the characters with diacritics that have multiple skeletons.
        let keys: Vec<u16> = generator.character_map.keys().copied().collect();
        for character in keys {
            let char_str = [character];
            if char_str.as_slice() != generator.maybe_remove_diacritics(&char_str).as_slice() {
                generator
                    .characters_with_multiple_skeletons_with_diacritics
                    .insert(character);
            }
        }
        Some(generator)
    }

    /// `SkeletonGenerator::GetSkeletons`. Returns the skeletons of
    /// `input_hostname`. For an IDN, the hostname must already be decoded to
    /// Unicode.
    pub fn get_skeletons(&self, input_hostname: &[u16]) -> Skeletons {
        // Supplemental hostnames are generated for the input with and without
        // diacritics. This covers characters whose diacritic versions look like
        // completely other characters, such as ł, which looks like t. So ł gets
        // two skeletons, l and t.
        //
        // Computing a variant for each combination of characters with and
        // without diacritics would be 2^n variants, which is too expensive.
        // Only one character with a diacritic has multiple skeletons (ł), so
        // this is enough.
        let mut hostname_no_diacritics = self.maybe_remove_diacritics(input_hostname);
        let mut all_variants = generate_supplemental_hostnames(
            &hostname_no_diacritics,
            MAX_SUPPLEMENTAL_HOSTNAMES,
            &self.character_map,
        );

        if self.should_compute_supplemental_hostnames_with_diacritics(input_hostname) {
            let diacritic_variants = generate_supplemental_hostnames(
                input_hostname,
                MAX_SUPPLEMENTAL_HOSTNAMES,
                &self.character_map,
            );
            all_variants.extend(diacritic_variants);
        }

        if !hostname_no_diacritics.is_empty() {
            // Supplemental hostname generation is skipped if the input is too long
            // or has too many characters with multiple skeletons. The normalized
            // hostname is always included.
            all_variants.insert(std::mem::take(&mut hostname_no_diacritics));
        }

        // Extracts the skeletons of all the hostname variants.
        let mut skeletons = Skeletons::new();
        for hostname in &all_variants {
            let hostname_length =
                hostname.len() - usize::from(hostname.last() == Some(&u16::from(b'.')));
            if hostname_length == 0 {
                continue;
            }
            let Some(hostname_slice) = hostname.get(..hostname_length) else {
                continue;
            };
            let transliterated = self.extra_confusable_mapper.transliterate(hostname_slice);
            // Maps U+04CF (ӏ) to lowercase L, in addition to what the ICU skeleton
            // does (mapping it to lowercase I).
            self.add_skeleton_mapping(&transliterated, 0x04CF, 0x006C, &mut skeletons);
            if let Some(skeleton) = self.checker.get_skeleton(&transliterated) {
                skeletons.insert(skeleton);
            }
        }
        skeletons
    }

    /// `SkeletonGenerator::ShouldRemoveDiacriticsFromLabel`. Returns whether the
    /// diacritics should be removed from `label`. The removal is slow, so it is
    /// avoided when possible.
    pub fn should_remove_diacritics_from_label(&self, label: &[u16]) -> bool {
        self.lgc_letters_n_ascii.contains_all(label)
    }

    /// `SkeletonGenerator::MaybeRemoveDiacritics`. Removes the diacritics from
    /// `hostname` and returns the new string, if the input only has
    /// Latin, Greek and Cyrillic characters. Otherwise the input is returned.
    pub fn maybe_remove_diacritics(&self, hostname: &[u16]) -> Vec<u16> {
        if hostname.is_empty() {
            return Vec::new();
        }
        let hostname_length =
            hostname.len() - usize::from(hostname.last() == Some(&u16::from(b'.')));
        let host = hostname.get(..hostname_length).unwrap_or_default();
        // If the input has any character outside Latin-Greek-Cyrillic and
        // [0-9._-], there is no point in removing the diacritics, because the
        // combining marks attached to other characters are blocked already.
        if self.should_remove_diacritics_from_label(host) {
            return self.diacritic_remover.transliterate(host);
        }
        host.to_vec()
    }

    /// `SkeletonGenerator::ShouldComputeSupplementalHostnamesWithDiacritics`.
    fn should_compute_supplemental_hostnames_with_diacritics(
        &self,
        input_hostname: &[u16],
    ) -> bool {
        self.characters_with_multiple_skeletons_with_diacritics
            .iter()
            .any(|&character| input_hostname.contains(&character))
    }

    /// `SkeletonGenerator::AddSkeletonMapping`. If `host` has `src_char`, the
    /// skeletons get a new skeleton in which every `src_char` is replaced by
    /// `mapped_char`. Only BMP characters are used, so UTF-16 units are compared.
    fn add_skeleton_mapping(
        &self,
        host: &[u16],
        src_char: u16,
        mapped_char: u16,
        skeletons: &mut Skeletons,
    ) {
        if !host.contains(&src_char) {
            return;
        }
        let host_alt: Vec<u16> = host
            .iter()
            .map(|&unit| if unit == src_char { mapped_char } else { unit })
            .collect();
        if let Some(skeleton) = self.checker.get_skeleton(&host_alt) {
            skeletons.insert(skeleton);
        }
    }
}

/// `SkeletonGenerator::GenerateSupplementalHostnames`. Returns the set of strings
/// that `input` gives when each character is replaced by one of its alternatives
/// in `mapping`. At most `max_alternatives` strings are generated.
pub fn generate_supplemental_hostnames(
    input: &[u16],
    max_alternatives: usize,
    mapping: &SkeletonMap,
) -> BTreeSet<Vec<u16>> {
    let mut output = BTreeSet::new();
    if input.is_empty()
        || input.len() > MAX_HOSTNAME_LENGTH_TO_COMPUTE_SUPPLEMENTAL_HOSTNAMES
        || max_alternatives == 0
    {
        return output;
    }
    // The input goes through UTF-8, as in C++. Unpaired surrogates become U+FFFD,
    // and the length is kept.
    let input: Vec<u16> = String::from_utf16_lossy(input).encode_utf16().collect();
    let input_length = input.len();

    // Counts the characters that have multiple skeletons. If there are too many,
    // the generation is skipped, to avoid running it for too long.
    let characters_with_multiple_skeletons = input
        .iter()
        .filter(|character| mapping.contains_key(character))
        .count();
    if characters_with_multiple_skeletons > MAX_CHARACTERS_WITH_MULTIPLE_SKELETONS {
        return output;
    }

    // Each queue item holds the strings of the characters processed so far, so the
    // number of strings in an item is the index of the input processed so far.
    let mut queue: VecDeque<Vec<Vec<u16>>> = VecDeque::new();
    queue.push_back(Vec::new());
    while let Some(current) = queue.pop_front() {
        if current.len() == input_length {
            // A complete alternative string was generated.
            output.insert(current.concat());
            if output.len() == max_alternatives {
                break;
            }
            continue;
        }

        let Some(&character) = input.get(current.len()) else {
            continue;
        };
        // First, the original character of the input.
        let mut new_item1 = current.clone();
        new_item1.push(vec![character]);
        queue.push_back(new_item1);

        // Then, every alternative of the character, appended to the string so far.
        if let Some(alternatives) = mapping.get(&character) {
            debug_assert!(alternatives.len() <= MAX_SUPPLEMENTAL_SKELETONS_PER_CHARACTER);
            for alternative in alternatives {
                let mut new_item2 = current.clone();
                new_item2.push(alternative.encode_utf16().collect());
                queue.push_back(new_item2);
            }
        }
    }
    output
}
