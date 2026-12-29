// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/geo/country_names_for_locale.{h,cc}`.
//!
//! ICU (collators, sort keys, locale conversion) and the localized country
//! names of `l10n_util::GetDisplayNameForCountry()` are not in the tree. They
//! are the [`CountryNamesIcu`] trait, which the caller supplies. The logic
//! around them is ported here.

use std::collections::BTreeMap;

use components_autofill_s3::autofill_constants::K_MAX_STRING_LENGTH;
use components_autofill_s7::country_data::CountryDataMap;
use ui_base_s2::l10n_util::LanguageTag;

/// The ICU and l10n calls that the country names need.
pub trait CountryNamesIcu {
    /// `base::i18n::LanguageTag`.
    type Tag: LanguageTag;
    /// `icu::Locale`.
    type Locale;
    /// `icu::Collator`.
    type Collator;

    /// `icu::Locale::getEnglish()`.
    fn english(&self) -> Self::Locale;
    /// `icu::Locale(const char*)`: a locale from its ICU name. The empty string
    /// is the root locale.
    fn locale_from_str(&self, name: &str) -> Self::Locale;
    /// `base::i18n::IcuLocaleConverter::FromLanguageTag`. `None` when the
    /// result is bogus.
    fn locale_from_tag(&self, tag: &Self::Tag) -> Option<Self::Locale>;
    /// `icu::Collator::createInstance(locale)`. `None` when it fails.
    fn create_collator(&self, locale: &Self::Locale) -> Option<Self::Collator>;
    /// `setAttribute(UCOL_STRENGTH, UCOL_SECONDARY)` and
    /// `setAttribute(UCOL_ALTERNATE_HANDLING, UCOL_SHIFTED)`: case-insensitive
    /// and ignoring punctuation.
    fn set_case_and_punctuation_insensitive(&self, collator: &mut Self::Collator);
    /// `collator.getSortKey(str)`: the full sort key.
    fn sort_key(&self, collator: &Self::Collator, text: &[u16]) -> Vec<u8>;
    /// `base::i18n::CompareString16WithCollator(collator, lhs, rhs) == UCOL_EQUAL`.
    fn compare_equal(&self, collator: &Self::Collator, lhs: &[u16], rhs: &[u16]) -> bool;
    /// `l10n_util::GetDisplayNameForCountry(country_code, locale)`: the name of
    /// the country in `locale`. It may be empty, or the raw code when the name
    /// is missing.
    fn display_name_for_country(&self, country_code: &str, locale: &Self::Tag) -> Vec<u16>;
}

/// `GetLocaleString`: the locale name for ICU lookups. The undetermined
/// language "und" gives the empty string, which has no localized names.
fn get_locale_string<T: LanguageTag>(locale: &T) -> String {
    if locale.tag_string() == "und" {
        return String::new();
    }
    locale.tag_string().to_string()
}

/// `CreateCollator`: the collator for `locale`, which compares case-insensitively
/// and ignores punctuation. Falls back to English, as
/// `l10n::GetCollatorForLocale` does.
fn create_collator<I: CountryNamesIcu>(icu: &I, locale: &I::Locale) -> Option<I::Collator> {
    let mut collator = match icu.create_collator(locale) {
        Some(collator) => collator,
        // Attempt to load the English locale, as `GetCollatorForLocale` does.
        None => icu.create_collator(&icu.english())?,
    };
    icu.set_case_and_punctuation_insensitive(&mut collator);
    Some(collator)
}

/// `GetLocalizedNames`: the country codes keyed by the sort key of their
/// localized names. A key that is already present keeps its first code, as
/// `std::map::emplace` does.
fn get_localized_names<I: CountryNamesIcu>(
    icu: &I,
    locale: &I::Tag,
    collator: Option<&I::Collator>,
) -> BTreeMap<Vec<u8>, &'static str> {
    let mut localized_names = BTreeMap::new();
    let Some(collator) = collator else {
        return localized_names;
    };
    for &country_code in CountryDataMap::get_instance().country_codes() {
        let country_name = icu.display_name_for_country(country_code, locale);
        localized_names
            .entry(icu.sort_key(collator, &country_name))
            .or_insert(country_code);
    }
    localized_names
}

/// Matches `country_name` (in the form of `CountryNamesForLocale`) against the
/// localized names of a locale.
pub struct CountryNamesForLocale<I: CountryNamesIcu> {
    icu: I,
    locale: I::Tag,
    /// The collator for the locale, if one could be created.
    collator: Option<I::Collator>,
    /// Maps the sort keys of the localized country names to their codes.
    localized_names: BTreeMap<Vec<u8>, &'static str>,
}

impl<I: CountryNamesIcu> CountryNamesForLocale<I> {
    /// Creates the names for `locale`.
    pub fn new(icu: I, locale: I::Tag) -> Self {
        let collator_locale = icu.locale_from_str(&get_locale_string(&locale));
        let collator = create_collator(&icu, &collator_locale);
        let localized_names = get_localized_names(&icu, &locale, collator.as_ref());
        Self {
            icu,
            locale,
            collator,
            localized_names,
        }
    }

    /// The locale that the instance was created for.
    pub fn locale(&self) -> &I::Tag {
        &self.locale
    }

    /// Returns the country code whose name in the locale is `country_name`, or
    /// the empty string if no country matches. Inputs longer than
    /// `K_MAX_STRING_LENGTH` are rejected.
    pub fn get_country_code(&self, country_name: &[u16]) -> &'static str {
        // Reject oversized inputs before calling ICU for a sort key.
        let Some(collator) = self.collator.as_ref() else {
            return "";
        };
        if country_name.len() > K_MAX_STRING_LENGTH as usize {
            return "";
        }
        let sort_key = self.icu.sort_key(collator, country_name);
        self.localized_names.get(&sort_key).copied().unwrap_or("")
    }
}

/// Returns true if `text` equals `ascii` ignoring the case of ASCII letters.
/// `text` must consist of ASCII characters for this to be true, as in
/// `base::EqualsCaseInsensitiveASCII`.
fn equals_case_insensitive_ascii(text: &[u16], ascii: &str) -> bool {
    text.len() == ascii.len()
        && text
            .iter()
            .zip(ascii.bytes())
            .all(|(&c, b)| c < 0x80 && (c as u8).eq_ignore_ascii_case(&b))
}

/// Returns the 2-letter ISO 3166-1 alpha-2 country code whose name in `locale`
/// is `country_name`, or the empty string if there is none. The names are
/// searched on each call, without a lookup table. Raw 2-letter codes that
/// `GetDisplayNameForCountry` returns as fallbacks are skipped.
pub fn find_country_code_for_locale<I: CountryNamesIcu>(
    icu: &I,
    country_name: &[u16],
    locale: &I::Tag,
) -> &'static str {
    // Reject "und", and tags whose language is undetermined such as "und-BR".
    if country_name.is_empty()
        || country_name.len() > K_MAX_STRING_LENGTH as usize
        || locale.language_subtag() == "und"
    {
        return "";
    }
    let Some(icu_locale) = icu.locale_from_tag(locale) else {
        return "";
    };
    let Some(collator) = create_collator(icu, &icu_locale) else {
        return "";
    };
    for &country_code in CountryDataMap::get_instance().country_codes() {
        let localized_name = icu.display_name_for_country(country_code, locale);
        // Skip empty names, and the raw codes that are fallbacks. The collator
        // ignores punctuation and whitespace, so "N/A" would match "NA".
        if localized_name.is_empty() || equals_case_insensitive_ascii(&localized_name, country_code)
        {
            continue;
        }
        if icu.compare_equal(&collator, country_name, &localized_name) {
            return country_code;
        }
    }
    ""
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tag for the fake ICU. The C++ tests use real `LanguageTag` values.
    #[derive(Clone, Debug, PartialEq)]
    struct FakeTag(String);

    impl LanguageTag for FakeTag {
        fn tag_string(&self) -> &str {
            &self.0
        }
        fn language_subtag(&self) -> &str {
            self.0.split('-').next().unwrap_or_default()
        }
    }

    fn tag(name: &str) -> FakeTag {
        FakeTag(name.to_string())
    }

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    /// The sort key of the fake collator: case-insensitive, ignoring
    /// punctuation and whitespace, which is what `UCOL_SHIFTED` gives for
    /// simple ASCII text.
    fn sort_key_of(text: &[u16]) -> Vec<u8> {
        let mut key = Vec::new();
        for &c in text {
            if c >= 0x80 {
                key.extend_from_slice(&c.to_be_bytes());
            } else if let Ok(byte) = u8::try_from(c) {
                if byte.is_ascii_alphanumeric() {
                    key.push(byte.to_ascii_lowercase());
                }
            }
        }
        key
    }

    /// The localized names of a few countries. A country that has no name here
    /// has its code as the name, as `GetDisplayNameForCountry` falls back to
    /// the raw code. An undetermined display locale has no names.
    fn display_name(country_code: &str, locale: &str) -> Vec<u16> {
        if locale == "und" {
            return Vec::new();
        }
        let language = locale.split('-').next().unwrap_or_default();
        let name = match (language, country_code) {
            ("en", "US") => "United States",
            ("en", "DE") => "Germany",
            ("de", "DE") => "Deutschland",
            ("de", "US") => "Vereinigte Staaten",
            ("de", "PL") => "Polen",
            ("de", "LC") => "St. Lucia",
            ("pl", "DE") => "Niemcy",
            ("pl", "US") => "Stany Zjednoczone",
            ("pl", "PL") => "Polska",
            _ => country_code,
        };
        utf16(name)
    }

    /// The ICU stand-in. The collator is stateless: its sort key and its
    /// comparison are the ones of `sort_key_of`.
    struct FakeIcu;

    impl CountryNamesIcu for FakeIcu {
        type Tag = FakeTag;
        type Locale = String;
        type Collator = ();

        fn english(&self) -> String {
            "en".to_string()
        }
        fn locale_from_str(&self, name: &str) -> String {
            name.to_string()
        }
        fn locale_from_tag(&self, tag: &FakeTag) -> Option<String> {
            Some(tag.0.clone())
        }
        fn create_collator(&self, _locale: &String) -> Option<()> {
            Some(())
        }
        fn set_case_and_punctuation_insensitive(&self, _collator: &mut ()) {}
        fn sort_key(&self, _collator: &(), text: &[u16]) -> Vec<u8> {
            sort_key_of(text)
        }
        fn compare_equal(&self, _collator: &(), lhs: &[u16], rhs: &[u16]) -> bool {
            sort_key_of(lhs) == sort_key_of(rhs)
        }
        fn display_name_for_country(&self, country_code: &str, locale: &FakeTag) -> Vec<u16> {
            display_name(country_code, locale.tag_string())
        }
    }

    #[test]
    fn get_country_code() {
        let en_us_names = CountryNamesForLocale::new(FakeIcu, tag("en-US"));
        assert_eq!(en_us_names.get_country_code(&utf16("United States")), "US");

        let de_names = CountryNamesForLocale::new(FakeIcu, tag("de"));
        assert_eq!(de_names.get_country_code(&utf16("Deutschland")), "DE");
    }

    #[test]
    fn empty_country_code_for_empty_locale() {
        let empty_locale_names = CountryNamesForLocale::new(FakeIcu, tag("und"));
        assert_eq!(
            empty_locale_names.get_country_code(&utf16("United States")),
            ""
        );
    }

    #[test]
    fn empty_country_code_for_empty_country_name() {
        let de_names = CountryNamesForLocale::new(FakeIcu, tag("de"));
        assert_eq!(de_names.get_country_code(&[]), "");
    }

    #[test]
    fn empty_country_code_for_invalid_country_name() {
        let de_names = CountryNamesForLocale::new(FakeIcu, tag("de"));
        assert_eq!(de_names.get_country_code(&utf16("ThisISNotACountry")), "");
    }

    #[test]
    fn empty_country_code_for_oversized_country_name() {
        let en_us_names = CountryNamesForLocale::new(FakeIcu, tag("en-US"));
        let oversized = vec![0xFDFA_u16; K_MAX_STRING_LENGTH as usize + 1];
        assert_eq!(en_us_names.get_country_code(&oversized), "");
    }

    #[test]
    fn move_constructor() {
        // Moving the instance keeps the names, as the C++ move constructor does.
        let de_names = CountryNamesForLocale::new(FakeIcu, tag("de"));
        assert_eq!(de_names.get_country_code(&utf16("Deutschland")), "DE");
        let moved_names = de_names;
        assert_eq!(moved_names.get_country_code(&utf16("Deutschland")), "DE");
    }

    #[test]
    fn find_country_code_for_locale_resolves_names_on_demand() {
        let de = tag("de");
        let pl = tag("pl");
        assert_eq!(
            find_country_code_for_locale(&FakeIcu, &utf16("Vereinigte Staaten"), &de),
            "US"
        );
        assert_eq!(
            find_country_code_for_locale(&FakeIcu, &utf16("vereinigte staaten"), &de),
            "US"
        );
        assert_eq!(
            find_country_code_for_locale(&FakeIcu, &utf16("St Lucia"), &de),
            "LC"
        );
        assert_eq!(
            find_country_code_for_locale(&FakeIcu, &utf16("Polen"), &de),
            "PL"
        );
        assert_eq!(
            find_country_code_for_locale(&FakeIcu, &utf16("Niemcy"), &pl),
            "DE"
        );
        assert_eq!(
            find_country_code_for_locale(&FakeIcu, &utf16("Stany Zjednoczone"), &pl),
            "US"
        );
        assert_eq!(
            find_country_code_for_locale(&FakeIcu, &utf16("United States"), &tag("und")),
            ""
        );
        assert_eq!(
            find_country_code_for_locale(&FakeIcu, &utf16("United States"), &tag("und-BR")),
            ""
        );
        assert_eq!(find_country_code_for_locale(&FakeIcu, &[], &de), "");
        assert_eq!(find_country_code_for_locale(&FakeIcu, &utf16(" "), &de), "");
        assert_eq!(
            find_country_code_for_locale(&FakeIcu, &utf16("NotACountry"), &de),
            ""
        );
        let oversized = vec![0xFDFA_u16; K_MAX_STRING_LENGTH as usize + 1];
        assert_eq!(find_country_code_for_locale(&FakeIcu, &oversized, &de), "");
    }

    #[test]
    fn find_country_code_for_locale_skips_raw_code_fallback() {
        // In this locale no name is known, so every name is the raw code, and
        // the raw codes are skipped. "N/A" would match "NA" if they were not.
        let unbundled = tag("qaa");
        assert_eq!(
            find_country_code_for_locale(&FakeIcu, &utf16("N/A"), &unbundled),
            ""
        );
        assert_eq!(
            find_country_code_for_locale(&FakeIcu, &utf16("no."), &unbundled),
            ""
        );
        assert_eq!(
            find_country_code_for_locale(&FakeIcu, &utf16("i.e."), &unbundled),
            ""
        );
        assert_eq!(
            find_country_code_for_locale(&FakeIcu, &utf16("NA"), &unbundled),
            ""
        );
        assert_eq!(
            find_country_code_for_locale(&FakeIcu, &utf16("---"), &unbundled),
            ""
        );
    }
}
