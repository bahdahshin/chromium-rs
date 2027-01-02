// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/on_device_translation/public/supported_languages.{h,cc}`.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SupportedLanguage {
    En = 0,
    Es = 1,
    Ja = 2,
    Ar = 3,
    Bn = 4,
    De = 5,
    Fr = 6,
    Hi = 7,
    It = 8,
    Ko = 9,
    Nl = 10,
    Pl = 11,
    Pt = 12,
    Ru = 13,
    Th = 14,
    Tr = 15,
    Vi = 16,
    Zh = 17,
    ZhHant = 18,
    Bg = 19,
    Cs = 20,
    Da = 21,
    El = 22,
    Fi = 23,
    Hr = 24,
    Hu = 25,
    Id = 26,
    Iw = 27,
    Lt = 28,
    No = 29,
    Ro = 30,
    Sk = 31,
    Sl = 32,
    Sv = 33,
    Uk = 34,
    Kn = 35,
    Ta = 36,
    Te = 37,
    Mr = 38,
}

impl SupportedLanguage {
    /// The largest value, C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Mr;
}
/// The canonical language tags of the languages, in the order of the enum.
///
/// The C++ table holds `base::i18n::LanguageTag` values from `GetKnownLanguageTag`;
/// only the tag text is kept here.
pub const SUPPORTED_LANGUAGE_TAGS: [&str; 39] = [
    "en", "es", "ja", "ar", "bn", "de", "fr", "hi", "it", "ko", "nl", "pl", "pt", "ru", "th", "tr",
    "vi", "zh", "zh-Hant", "bg", "cs", "da", "el", "fi", "hr", "hu", "id", "he", "lt", "no", "ro",
    "sk", "sl", "sv", "uk", "kn", "ta", "te", "mr",
];

const _: () = assert!(SUPPORTED_LANGUAGE_TAGS.len() == SupportedLanguage::MAX_VALUE as usize + 1);

/// Every supported language, in the order of the enum.
pub const ALL_SUPPORTED_LANGUAGES: [SupportedLanguage; 39] = [
    SupportedLanguage::En,
    SupportedLanguage::Es,
    SupportedLanguage::Ja,
    SupportedLanguage::Ar,
    SupportedLanguage::Bn,
    SupportedLanguage::De,
    SupportedLanguage::Fr,
    SupportedLanguage::Hi,
    SupportedLanguage::It,
    SupportedLanguage::Ko,
    SupportedLanguage::Nl,
    SupportedLanguage::Pl,
    SupportedLanguage::Pt,
    SupportedLanguage::Ru,
    SupportedLanguage::Th,
    SupportedLanguage::Tr,
    SupportedLanguage::Vi,
    SupportedLanguage::Zh,
    SupportedLanguage::ZhHant,
    SupportedLanguage::Bg,
    SupportedLanguage::Cs,
    SupportedLanguage::Da,
    SupportedLanguage::El,
    SupportedLanguage::Fi,
    SupportedLanguage::Hr,
    SupportedLanguage::Hu,
    SupportedLanguage::Id,
    SupportedLanguage::Iw,
    SupportedLanguage::Lt,
    SupportedLanguage::No,
    SupportedLanguage::Ro,
    SupportedLanguage::Sk,
    SupportedLanguage::Sl,
    SupportedLanguage::Sv,
    SupportedLanguage::Uk,
    SupportedLanguage::Kn,
    SupportedLanguage::Ta,
    SupportedLanguage::Te,
    SupportedLanguage::Mr,
];

/// `ToLanguageCode`.
pub const fn to_language_code(supported_language: SupportedLanguage) -> &'static str {
    match supported_language {
        SupportedLanguage::En => "en",
        SupportedLanguage::Es => "es",
        SupportedLanguage::Ja => "ja",
        SupportedLanguage::Ar => "ar",
        SupportedLanguage::Bn => "bn",
        SupportedLanguage::De => "de",
        SupportedLanguage::Fr => "fr",
        SupportedLanguage::Hi => "hi",
        SupportedLanguage::It => "it",
        SupportedLanguage::Ko => "ko",
        SupportedLanguage::Nl => "nl",
        SupportedLanguage::Pl => "pl",
        SupportedLanguage::Pt => "pt",
        SupportedLanguage::Ru => "ru",
        SupportedLanguage::Th => "th",
        SupportedLanguage::Tr => "tr",
        SupportedLanguage::Vi => "vi",
        SupportedLanguage::Zh => "zh",
        SupportedLanguage::ZhHant => "zh-Hant",
        SupportedLanguage::Bg => "bg",
        SupportedLanguage::Cs => "cs",
        SupportedLanguage::Da => "da",
        SupportedLanguage::El => "el",
        SupportedLanguage::Fi => "fi",
        SupportedLanguage::Hr => "hr",
        SupportedLanguage::Hu => "hu",
        SupportedLanguage::Id => "id",
        SupportedLanguage::Iw => "iw",
        SupportedLanguage::Lt => "lt",
        SupportedLanguage::No => "no",
        SupportedLanguage::Ro => "ro",
        SupportedLanguage::Sk => "sk",
        SupportedLanguage::Sl => "sl",
        SupportedLanguage::Sv => "sv",
        SupportedLanguage::Uk => "uk",
        SupportedLanguage::Kn => "kn",
        SupportedLanguage::Ta => "ta",
        SupportedLanguage::Te => "te",
        SupportedLanguage::Mr => "mr",
    }
}

/// `SupportedLanguagePairFromNonEnglishSupportedLanguage`. The pair is ordered by
/// the alphabetical order of the language codes.
///
/// # Panics
///
/// Panics if `supported_language` is `En`: the C++ code checks that it is not.
pub fn supported_language_pair_from_non_english_supported_language(
    supported_language: SupportedLanguage,
) -> (SupportedLanguage, SupportedLanguage) {
    assert_ne!(
        supported_language,
        SupportedLanguage::En,
        "the language must not be English"
    );
    if to_language_code(supported_language) < "en" {
        (supported_language, SupportedLanguage::En)
    } else {
        (SupportedLanguage::En, supported_language)
    }
}

/// `ToSupportedLanguage`. Converts a language code to a `SupportedLanguage`.
/// The codes are compared exactly: the canonical tag `he` is not a code, and
/// `iw` is.
pub fn to_supported_language(language_code: &str) -> Option<SupportedLanguage> {
    ALL_SUPPORTED_LANGUAGES
        .into_iter()
        .find(|&language| to_language_code(language) == language_code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_have_every_language() {
        assert_eq!(39, ALL_SUPPORTED_LANGUAGES.len());
        assert_eq!(SupportedLanguage::MAX_VALUE, SupportedLanguage::Mr);
        assert_eq!(SupportedLanguage::En, ALL_SUPPORTED_LANGUAGES[0]);
        assert_eq!(SupportedLanguage::Mr, ALL_SUPPORTED_LANGUAGES[38]);
        assert_eq!(39, SUPPORTED_LANGUAGE_TAGS.len());
        assert_eq!("en", SUPPORTED_LANGUAGE_TAGS[0]);
        assert_eq!("zh-Hant", SUPPORTED_LANGUAGE_TAGS[18]);
        assert_eq!("he", SUPPORTED_LANGUAGE_TAGS[27]);
        assert_eq!("mr", SUPPORTED_LANGUAGE_TAGS[38]);
    }

    #[test]
    fn language_codes() {
        assert_eq!("en", to_language_code(SupportedLanguage::En));
        assert_eq!("zh-Hant", to_language_code(SupportedLanguage::ZhHant));
        assert_eq!("iw", to_language_code(SupportedLanguage::Iw));
        assert_eq!("no", to_language_code(SupportedLanguage::No));
        assert_eq!("mr", to_language_code(SupportedLanguage::Mr));
    }

    #[test]
    fn code_to_language() {
        assert_eq!(Some(SupportedLanguage::Iw), to_supported_language("iw"));
        assert_eq!(
            Some(SupportedLanguage::ZhHant),
            to_supported_language("zh-Hant")
        );
        assert_eq!(Some(SupportedLanguage::Kn), to_supported_language("kn"));
        assert_eq!(None, to_supported_language("he"));
        assert_eq!(None, to_supported_language("EN"));
        assert_eq!(None, to_supported_language(""));
        for language in ALL_SUPPORTED_LANGUAGES {
            assert_eq!(
                Some(language),
                to_supported_language(to_language_code(language))
            );
        }
    }

    #[test]
    fn pair_is_ordered_by_code() {
        // "bg" < "en", so the non-English language comes first.
        assert_eq!(
            (SupportedLanguage::Bg, SupportedLanguage::En),
            supported_language_pair_from_non_english_supported_language(SupportedLanguage::Bg)
        );
        // "fr" > "en", so English comes first.
        assert_eq!(
            (SupportedLanguage::En, SupportedLanguage::Fr),
            supported_language_pair_from_non_english_supported_language(SupportedLanguage::Fr)
        );
        // "ta" is not below "en" either.
        assert_eq!(
            (SupportedLanguage::En, SupportedLanguage::Ta),
            supported_language_pair_from_non_english_supported_language(SupportedLanguage::Ta)
        );
    }

    #[test]
    #[should_panic]
    fn pair_rejects_english() {
        let _ = supported_language_pair_from_non_english_supported_language(SupportedLanguage::En);
    }
}
