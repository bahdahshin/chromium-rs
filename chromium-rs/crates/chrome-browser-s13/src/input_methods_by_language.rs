// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/input_method/input_methods_by_language.{h,cc}`.

/// `LanguageCategory`. `Portugese` is spelled as in the C++ code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LanguageCategory {
    Afrikaans,
    Danish,
    Dutch,
    Finnish,
    English,
    French,
    German,
    Italian,
    Japanese,
    Norwegian,
    Polish,
    Portugese,
    Spanish,
    Swedish,
    Other,
}

/// `AfrikaansInputMethods`.
pub fn afrikaans_input_methods() -> &'static [&'static str] {
    &[]
}

/// `DanishInputMethods`.
pub fn danish_input_methods() -> &'static [&'static str] {
    &["xkb:dk::dan"]
}

/// `DutchInputMethods`.
pub fn dutch_input_methods() -> &'static [&'static str] {
    &["xkb:be::nld", "xkb:us:intl_pc:nld", "xkb:us:intl:nld"]
}

/// `FinnishInputMethods`.
pub fn finnish_input_methods() -> &'static [&'static str] {
    &["xkb:fi::fin"]
}

/// `EnglishInputMethods`.
pub fn english_input_methods() -> &'static [&'static str] {
    &[
        "xkb:ca:eng:eng",
        "xkb:gb::eng",
        "xkb:gb:extd:eng",
        "xkb:gb:dvorak:eng",
        "xkb:in::eng",
        "xkb:pk::eng",
        "xkb:us:altgr-intl:eng",
        "xkb:us:colemak:eng",
        "xkb:us:dvorak:eng",
        "xkb:us:dvp:eng",
        "xkb:us:intl_pc:eng",
        "xkb:us:intl:eng",
        "xkb:us:workman-intl:eng",
        "xkb:us:workman:eng",
        "xkb:us::eng",
        "xkb:za:gb:eng",
    ]
}

/// `FrenchInputMethods`.
pub fn french_input_methods() -> &'static [&'static str] {
    &[
        "xkb:be::fra",
        "xkb:ca::fra",
        "xkb:ca:multix:fra",
        "xkb:fr::fra",
        "xkb:fr:bepo:fra",
        "xkb:ch:fr:fra",
    ]
}

/// `GermanInputMethods`.
pub fn german_input_methods() -> &'static [&'static str] {
    &[
        "xkb:be::ger",
        "xkb:de::ger",
        "xkb:de:neo:ger",
        "xkb:ch::ger",
    ]
}

/// `ItalianInputMethods`.
pub fn italian_input_methods() -> &'static [&'static str] {
    &["xkb:it::ita"]
}

/// `JapaneseInputMethods`.
pub fn japanese_input_methods() -> &'static [&'static str] {
    &["xkb:jp::jpn", "nacl_mozc_us", "nacl_mozc_jp"]
}

/// `NorwegianInputMethods`.
pub fn norwegian_input_methods() -> &'static [&'static str] {
    &["xkb:no::nob"]
}

/// `PolishInputMethods`.
pub fn polish_input_methods() -> &'static [&'static str] {
    &["xkb:pl::pol"]
}

/// `PortugeseInputMethods`.
pub fn portugese_input_methods() -> &'static [&'static str] {
    &[
        "xkb:br::por",
        "xkb:pt::por",
        "xkb:us:intl_pc:por",
        "xkb:us:intl:por",
    ]
}

/// `SpanishInputMethods`.
pub fn spanish_input_methods() -> &'static [&'static str] {
    &["xkb:latam::spa", "xkb:es::spa"]
}

/// `SwedishInputMethods`.
pub fn swedish_input_methods() -> &'static [&'static str] {
    &["xkb:se::swe"]
}

/// `InputMethodToLanguageCategory`: the first list that contains the input
/// method decides the category, in the order of the C++ code.
pub fn input_method_to_language_category(input_method: &str) -> LanguageCategory {
    if afrikaans_input_methods().contains(&input_method) {
        return LanguageCategory::Afrikaans;
    }
    if danish_input_methods().contains(&input_method) {
        return LanguageCategory::Danish;
    }
    if dutch_input_methods().contains(&input_method) {
        return LanguageCategory::Dutch;
    }
    if english_input_methods().contains(&input_method) {
        return LanguageCategory::English;
    }
    if finnish_input_methods().contains(&input_method) {
        return LanguageCategory::Finnish;
    }
    if french_input_methods().contains(&input_method) {
        return LanguageCategory::French;
    }
    if german_input_methods().contains(&input_method) {
        return LanguageCategory::German;
    }
    if italian_input_methods().contains(&input_method) {
        return LanguageCategory::Italian;
    }
    if japanese_input_methods().contains(&input_method) {
        return LanguageCategory::Japanese;
    }
    if norwegian_input_methods().contains(&input_method) {
        return LanguageCategory::Norwegian;
    }
    if polish_input_methods().contains(&input_method) {
        return LanguageCategory::Polish;
    }
    if portugese_input_methods().contains(&input_method) {
        return LanguageCategory::Portugese;
    }
    if spanish_input_methods().contains(&input_method) {
        return LanguageCategory::Spanish;
    }
    if swedish_input_methods().contains(&input_method) {
        return LanguageCategory::Swedish;
    }
    LanguageCategory::Other
}

#[cfg(test)]
mod tests {
    use super::*;

    const CASES: &[(&str, LanguageCategory)] = &[
        ("xkb:dk::dan", LanguageCategory::Danish),
        ("xkb:be::nld", LanguageCategory::Dutch),
        ("xkb:us:intl_pc:nld", LanguageCategory::Dutch),
        ("xkb:us:intl:nld", LanguageCategory::Dutch),
        ("xkb:fi::fin", LanguageCategory::Finnish),
        ("xkb:ca:eng:eng", LanguageCategory::English),
        ("xkb:gb::eng", LanguageCategory::English),
        ("xkb:gb:extd:eng", LanguageCategory::English),
        ("xkb:gb:dvorak:eng", LanguageCategory::English),
        ("xkb:in::eng", LanguageCategory::English),
        ("xkb:pk::eng", LanguageCategory::English),
        ("xkb:us:altgr-intl:eng", LanguageCategory::English),
        ("xkb:us:colemak:eng", LanguageCategory::English),
        ("xkb:us:dvorak:eng", LanguageCategory::English),
        ("xkb:us:dvp:eng", LanguageCategory::English),
        ("xkb:us:intl_pc:eng", LanguageCategory::English),
        ("xkb:us:intl:eng", LanguageCategory::English),
        ("xkb:us:workman-intl:eng", LanguageCategory::English),
        ("xkb:us:workman:eng", LanguageCategory::English),
        ("xkb:us::eng", LanguageCategory::English),
        ("xkb:za:gb:eng", LanguageCategory::English),
        ("xkb:be::fra", LanguageCategory::French),
        ("xkb:ca::fra", LanguageCategory::French),
        ("xkb:ca:multix:fra", LanguageCategory::French),
        ("xkb:fr::fra", LanguageCategory::French),
        ("xkb:fr:bepo:fra", LanguageCategory::French),
        ("xkb:ch:fr:fra", LanguageCategory::French),
        ("xkb:be::ger", LanguageCategory::German),
        ("xkb:de::ger", LanguageCategory::German),
        ("xkb:de:neo:ger", LanguageCategory::German),
        ("xkb:ch::ger", LanguageCategory::German),
        ("xkb:it::ita", LanguageCategory::Italian),
        ("xkb:jp::jpn", LanguageCategory::Japanese),
        ("nacl_mozc_us", LanguageCategory::Japanese),
        ("nacl_mozc_jp", LanguageCategory::Japanese),
        ("xkb:no::nob", LanguageCategory::Norwegian),
        ("xkb:br::por", LanguageCategory::Portugese),
        ("xkb:pt::por", LanguageCategory::Portugese),
        ("xkb:us:intl_pc:por", LanguageCategory::Portugese),
        ("xkb:us:intl:por", LanguageCategory::Portugese),
        ("xkb:latam::spa", LanguageCategory::Spanish),
        ("xkb:es::spa", LanguageCategory::Spanish),
        ("xkb:se::swe", LanguageCategory::Swedish),
    ];

    #[test]
    fn maps_each_input_method_to_its_category() {
        for (input_method, category) in CASES {
            assert_eq!(*category, input_method_to_language_category(input_method));
        }
    }

    #[test]
    fn unknown_input_method_is_other() {
        assert_eq!(
            LanguageCategory::Other,
            input_method_to_language_category("xkb:xx::xxx")
        );
        assert_eq!(
            LanguageCategory::Other,
            input_method_to_language_category("")
        );
    }

    #[test]
    fn lists_have_expected_sizes() {
        assert!(afrikaans_input_methods().is_empty());
        assert_eq!(1, danish_input_methods().len());
        assert_eq!(3, dutch_input_methods().len());
        assert_eq!(16, english_input_methods().len());
        assert_eq!(3, japanese_input_methods().len());
    }
}
