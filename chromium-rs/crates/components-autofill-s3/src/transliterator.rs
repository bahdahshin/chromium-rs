// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/data_model/transliterator.h` and
//! `.cc`.
//!
//! The transliterators are ICU rule sets. ICU is not in a crate here, so the
//! caller supplies them through [`TransliteratorFactory`], which is a
//! [`TextServices`] too, for the lower-case fallback. The logic around them
//! is ported as it is.
//!
//! The C++ caches the transliterators in a global map behind a lock. Here the
//! cache is a [`TransliteratorCache`] that the caller owns. Its
//! [`TransliteratorCache::clear`] is `ClearCachedTransliterators()`.

use std::collections::BTreeMap;

use chromium_base::feature::FeatureList;
use third_party_api::icu::TextServices;

use autofill_core_browser_1::country_type::AddressCountryCode;
use components_autofill_s1::autofill_features::AUTOFILL_ENABLE_GERMAN_TRANSLITERATION;

/// One ICU transliterator, `base::i18n::Transliterator`.
pub trait Transliterator {
    /// `Transliterate(std::u16string_view)`.
    fn transliterate(&self, value: &[u16]) -> Vec<u16>;
}

/// Creates the transliterators, and gives the lower-case fallback.
pub trait TransliteratorFactory: TextServices {
    /// `base::i18n::CreateTransliterator(rules)`. `None` if ICU cannot create
    /// the transliterator.
    fn create_transliterator(&self, rules: &str) -> Option<Box<dyn Transliterator>>;
}

/// The transliterations that the functions of this file use.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum TransliterationId {
    /// ICU Katakana-Hiragana transliteration.
    KatakanaToHiragana,
    /// ICU Hiragana-Katakana transliteration.
    HiraganaToKatakana,
    /// Simplified version of the ICU "::de-ASCII" transliteration.
    German,
    /// Converts to lowercase and removes diacritics.
    Default,
}

impl TransliterationId {
    /// The ICU rules of the transliteration. The address normalization rules
    /// live in `//tools/crates/icu4x_datagen/config.toml`,
    /// `//third_party/rust/icu4x_data/transliterators/de_normalize_for_address.txt`
    /// and `//base/i18n/transliterator.cc`:
    /// - `und-t-und-x0-afillde` first expands German umlauts per DIN 5007-2
    ///   ("ö" -> "oe", "ä" -> "ae", "ü" -> "ue").
    /// - `und-t-und-x0-afill` (and the remainder of `und-t-und-x0-afillde`) runs
    ///   "::NFD; ::[:Nonspacing Mark:] Remove; ::Lower; ::NFC; ::Latin-ASCII;"
    ///   to decompose, strip combining marks, lowercase, recompose, and fold
    ///   remaining Latin characters (e.g. "ł" -> "l", "ß" -> "ss") to ASCII.
    fn rules(self) -> &'static str {
        match self {
            Self::KatakanaToHiragana => "Katakana-Hiragana",
            Self::HiraganaToKatakana => "Hiragana-Katakana",
            Self::German => "und-t-und-x0-afillde",
            Self::Default => "und-t-und-x0-afill",
        }
    }
}

/// The countries whose German transliteration is used.
const COUNTRIES_WITH_GERMAN_TRANSLITERATION: [&str; 7] = ["AT", "BE", "CH", "DE", "IT", "LI", "LU"];

/// The cache of transliterators, `GetTransliteratorsMap()`. A transliterator
/// that could not be created is cached as `None`, as in C++.
pub struct TransliteratorCache<F: TransliteratorFactory> {
    factory: F,
    transliterators: BTreeMap<TransliterationId, Option<Box<dyn Transliterator>>>,
}

impl<F: TransliteratorFactory> TransliteratorCache<F> {
    /// An empty cache that creates its transliterators with `factory`.
    pub fn new(factory: F) -> Self {
        Self {
            factory,
            transliterators: BTreeMap::new(),
        }
    }

    /// `GetCachedTransliterator`: creates the transliterator on first use.
    fn ensure_cached(&mut self, id: TransliterationId) {
        if !self.transliterators.contains_key(&id) {
            let transliterator = self.factory.create_transliterator(id.rules());
            self.transliterators.insert(id, transliterator);
        }
    }

    /// `Transliterate(std::u16string_view, TransliterationId)`.
    fn transliterate(&mut self, value: &[u16], id: TransliterationId) -> Vec<u16> {
        if value.is_empty() {
            return Vec::new();
        }
        self.ensure_cached(id);
        match self.transliterators.get(&id).and_then(|t| t.as_deref()) {
            Some(transliterator) => transliterator.transliterate(value),
            // Transliterator initialization failed.
            None => self.factory.to_lower(value),
        }
    }

    /// `ClearCachedTransliterators()`: forgets all transliterators. They are
    /// created again on next use.
    pub fn clear(&mut self) {
        self.transliterators.clear();
    }
}

/// `RemoveDiacriticsAndConvertToLowerCase(value, country_code)`: the value in
/// lower case, without diacritics. The German transliteration is used for the
/// German-speaking and Italian countries, and only when
/// `AutofillEnableGermanTransliteration` is enabled in `features`.
///
/// The C++ default for `country_code` is the empty code. Callers that want
/// that default pass `&AddressCountryCode::default()`.
pub fn remove_diacritics_and_convert_to_lower_case<F: TransliteratorFactory>(
    cache: &mut TransliteratorCache<F>,
    features: &FeatureList,
    value: &[u16],
    country_code: &AddressCountryCode,
) -> Vec<u16> {
    let german_country = COUNTRIES_WITH_GERMAN_TRANSLITERATION.contains(&country_code.0.as_str());
    let transliteration_id =
        if german_country && features.is_enabled(&AUTOFILL_ENABLE_GERMAN_TRANSLITERATION) {
            TransliterationId::German
        } else {
            TransliterationId::Default
        };
    cache.transliterate(value, transliteration_id)
}

/// `TransliterateAlternativeName(value, inverse_transliteration)`: converts
/// Katakana to Hiragana, or the reverse if `inverse_transliteration` is set.
pub fn transliterate_alternative_name<F: TransliteratorFactory>(
    cache: &mut TransliteratorCache<F>,
    value: &[u16],
    inverse_transliteration: bool,
) -> Vec<u16> {
    let id = if inverse_transliteration {
        TransliterationId::HiraganaToKatakana
    } else {
        TransliterationId::KatakanaToHiragana
    };
    cache.transliterate(value, id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::Feature;
    use third_party_api::icu::WordSegment;

    /// The characters of `transliterator_unittest.cc`, with the text that
    /// ICU's default rules (`und-t-und-x0-afill`: decompose, drop the marks,
    /// lower-case, recompose, Latin-ASCII) give them. Other characters are
    /// lower-cased.
    const DEFAULT_RULES_STAND_IN: &[(char, &str)] = &[
        ('A', "a"),
        ('B', "b"),
        ('C', "c"),
        ('K', "k"),
        ('Ó', "o"),
        ('Ä', "a"),
        ('Ö', "o"),
        ('Ü', "u"),
        ('ä', "a"),
        ('ö', "o"),
        ('ü', "u"),
        ('ā', "a"),
        ('ē', "e"),
        ('ī', "i"),
        ('ū', "u"),
        ('č', "c"),
        ('ģ', "g"),
        ('ķ', "k"),
        ('ļ', "l"),
        ('ņ', "n"),
        ('š', "s"),
        ('ž', "z"),
        ('ǟ', "a"),
        ('ḑ', "d"),
        ('ō', "o"),
        ('ȯ', "o"),
        ('ȱ', "o"),
        ('õ', "o"),
        ('ȭ', "o"),
        ('ŗ', "r"),
        ('ț', "t"),
        ('ß', "ss"),
        ('ł', "l"),
    ];

    /// The characters that `und-t-und-x0-afillde` writes differently: the
    /// German umlauts, as in DIN 5007-2. The other characters use
    /// `DEFAULT_RULES_STAND_IN`.
    const GERMAN_RULES_STAND_IN: &[(char, &str)] = &[
        ('Ä', "ae"),
        ('Ö', "oe"),
        ('Ü', "ue"),
        ('ä', "ae"),
        ('ö', "oe"),
        ('ü', "ue"),
    ];

    fn lookup(table: &[(char, &'static str)], c: char) -> Option<&'static str> {
        table.iter().find(|(from, _)| *from == c).map(|(_, to)| *to)
    }

    /// The stand-in for ICU's rules. It maps the characters of the C++ test
    /// as ICU does, and lower-cases the others. It does not know the other
    /// ICU rules, such as `Katakana-Hiragana`, so those only lower-case.
    fn stand_in(rules: &str, text: &str) -> String {
        let german_first: &[(char, &'static str)] = if rules == "und-t-und-x0-afillde" {
            GERMAN_RULES_STAND_IN
        } else {
            &[]
        };
        text.chars()
            .map(|c| {
                lookup(german_first, c)
                    .or_else(|| lookup(DEFAULT_RULES_STAND_IN, c))
                    .map_or_else(|| c.to_lowercase().collect(), str::to_owned)
            })
            .collect()
    }

    /// A stand-in for ICU that uses `stand_in` for its transliterators.
    struct FakeIcu {
        created: std::cell::RefCell<Vec<String>>,
        fail: bool,
    }

    struct FakeTransliterator {
        rules: String,
    }

    impl Transliterator for FakeTransliterator {
        fn transliterate(&self, value: &[u16]) -> Vec<u16> {
            stand_in(&self.rules, &String::from_utf16_lossy(value))
                .encode_utf16()
                .collect()
        }
    }

    impl TextServices for FakeIcu {
        fn word_segments(&self, _text: &[u16]) -> Option<Vec<WordSegment>> {
            None
        }

        fn to_lower(&self, text: &[u16]) -> Vec<u16> {
            String::from_utf16_lossy(text)
                .to_lowercase()
                .encode_utf16()
                .collect()
        }

        fn string_search_ignoring_case_and_accents(
            &self,
            _find_this: &[u16],
            _in_this: &[u16],
        ) -> Option<(usize, usize)> {
            None
        }
    }

    impl TransliteratorFactory for FakeIcu {
        fn create_transliterator(&self, rules: &str) -> Option<Box<dyn Transliterator>> {
            self.created.borrow_mut().push(rules.to_string());
            if self.fail {
                return None;
            }
            Some(Box::new(FakeTransliterator {
                rules: rules.to_string(),
            }))
        }
    }

    fn fake(fail: bool) -> TransliteratorCache<FakeIcu> {
        TransliteratorCache::new(FakeIcu {
            created: std::cell::RefCell::new(Vec::new()),
            fail,
        })
    }

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn feature_on() -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&AUTOFILL_ENABLE_GERMAN_TRANSLITERATION, true);
        features
    }

    /// Runs `RemoveDiacriticsAndConvertToLowerCase` on `text` with a new cache.
    fn remove_diacritics(country: &str, features: &FeatureList, text: &str) -> String {
        let mut cache = fake(false);
        let out = remove_diacritics_and_convert_to_lower_case(
            &mut cache,
            features,
            &utf16(text),
            &AddressCountryCode(country.to_string()),
        );
        String::from_utf16_lossy(&out)
    }

    /// `TransliteratorTest.RemoveDiacriticsAndConvertToLowerCase`.
    #[test]
    fn remove_diacritics_and_convert_to_lower_case_test() {
        let features = FeatureList::default();
        assert_eq!(
            remove_diacritics("", &features, "āēaa11.īūčģķļņšžKāäǟḑēīļņōȯȱõȭŗšțūžßł"),
            "aeaa11.iucgklnszkaaadeilnooooorstuzssl"
        );
        assert_eq!(remove_diacritics("", &features, "ABC.Ó"), "abc.o");
    }

    /// `TransliteratorTest.GermanTransliteration`.
    #[test]
    fn german_transliteration() {
        let features = feature_on();
        assert_eq!(remove_diacritics("", &features, "ä_ö_ü_ß"), "a_o_u_ss");
        assert_eq!(remove_diacritics("DE", &features, "ä_ö_ü_ß"), "ae_oe_ue_ss");
        assert_eq!(remove_diacritics("DE", &features, "Ä_Ö_Ü_ß"), "ae_oe_ue_ss");
    }

    /// The German transliteration is chosen only with the feature and a
    /// German-speaking or Italian country. Checked by the rules that are
    /// chosen.
    #[test]
    fn german_rules_need_the_feature_and_a_german_country() {
        let rules_used = |country: &str, features: &FeatureList| {
            let mut cache = fake(false);
            remove_diacritics_and_convert_to_lower_case(
                &mut cache,
                features,
                &utf16("ä"),
                &AddressCountryCode(country.to_string()),
            );
            cache.factory.created.take()
        };
        assert_eq!(rules_used("", &feature_on()), ["und-t-und-x0-afill"]);
        assert_eq!(rules_used("DE", &feature_on()), ["und-t-und-x0-afillde"]);
        assert_eq!(
            rules_used("DE", &FeatureList::default()),
            ["und-t-und-x0-afill"]
        );
    }

    #[test]
    fn transliterators_are_created_once_until_cleared() {
        let mut cache = fake(false);
        let features = FeatureList::default();
        let country = AddressCountryCode::default();
        remove_diacritics_and_convert_to_lower_case(&mut cache, &features, &utf16("a"), &country);
        remove_diacritics_and_convert_to_lower_case(&mut cache, &features, &utf16("b"), &country);
        assert_eq!(cache.factory.created.borrow().len(), 1);
        cache.clear();
        remove_diacritics_and_convert_to_lower_case(&mut cache, &features, &utf16("c"), &country);
        assert_eq!(cache.factory.created.borrow().len(), 2);
    }

    #[test]
    fn empty_value_is_not_transliterated() {
        let mut cache = fake(false);
        let out = remove_diacritics_and_convert_to_lower_case(
            &mut cache,
            &FeatureList::default(),
            &[],
            &AddressCountryCode::default(),
        );
        assert!(out.is_empty());
        assert!(cache.factory.created.borrow().is_empty());
    }

    #[test]
    fn failed_creation_falls_back_to_lower_case_and_is_cached() {
        let mut cache = fake(true);
        let features = FeatureList::default();
        let country = AddressCountryCode::default();
        let first = remove_diacritics_and_convert_to_lower_case(
            &mut cache,
            &features,
            &utf16("ÄBC"),
            &country,
        );
        assert_eq!(String::from_utf16_lossy(&first), "äbc");
        remove_diacritics_and_convert_to_lower_case(&mut cache, &features, &utf16("x"), &country);
        assert_eq!(cache.factory.created.borrow().len(), 1);
    }

    #[test]
    fn alternative_names_pick_the_direction() {
        // The Katakana rules are not in the stand-in, so only the rules that
        // are chosen are checked here.
        let mut cache = fake(false);
        transliterate_alternative_name(&mut cache, &utf16("ア"), false);
        transliterate_alternative_name(&mut cache, &utf16("ア"), true);
        assert_eq!(
            cache.factory.created.borrow().as_slice(),
            ["Katakana-Hiragana", "Hiragana-Katakana"]
        );
    }

    #[test]
    fn feature_definition_is_the_german_one() {
        let feature: &Feature = &AUTOFILL_ENABLE_GERMAN_TRANSLITERATION;
        assert_eq!(feature.name, "AutofillEnableGermanTransliteration");
    }
}
