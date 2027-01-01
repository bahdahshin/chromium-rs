// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chromeos/components/quick_answers/utils/translation_v2_utils.h` and `.cc`:
//! whether the translation service supports a language.
//!
//! `base::i18n::GetLanguageSubtagUsingLanguageTag` uses the ICU4X language tag
//! parser, which is not in any crate. [`language_subtag_using_language_tag`]
//! takes the primary subtag instead: the letters before the first `-` or `_`,
//! if they are 2 to 8 ASCII letters. It gives an empty string for an invalid
//! tag, as the C++ helper does.
//!
//! The C++ helper also applies ICU's canonical replacements of deprecated
//! codes. Only the two that the tests of `base/i18n/language_tag_unittest.cc`
//! pin down are applied here: `iw` to `he` and `tl` to `fil`. The other
//! replacements of the ICU alias data are not in the source tree.

/// `kSupportedLocales`: the locales of the translation service. Some have a
/// script or region, and only the language subtag of each is compared.
const SUPPORTED_LOCALES: [&str; 137] = [
    "af", "ak", "am", "ar", "as", "ay", "az", "be", "bg", "bho", "bm", "bn", "bs", "ca", "ceb",
    "ckb", "co", "cs", "cy", "da", "de", "doi", "dv", "ee", "el", "en", "eo", "es", "et", "eu",
    "fa", "fi", "fil", "fr", "fy", "ga", "gd", "gl", "gn", "gom", "gu", "ha", "haw", "he", "hi",
    "hmn", "hr", "ht", "hu", "hy", "id", "ig", "ilo", "is", "it", "iw", "ja", "jv", "jw", "ka",
    "kk", "km", "kn", "ko", "kri", "ku", "ky", "la", "lb", "lg", "ln", "lo", "lt", "lus", "lv",
    "mai", "mg", "mi", "mk", "ml", "mn", "mni-Mtei", "mr", "ms", "mt", "my", "ne", "nl", "no",
    "nso", "ny", "om", "or", "pa", "pl", "ps", "pt", "qu", "ro", "ru", "rw", "sa", "sd", "si",
    "sk", "sl", "sm", "sn", "so", "sq", "sr", "st", "su", "sv", "sw", "ta", "te", "tg", "th", "ti",
    "tk", "tl", "tr", "ts", "tt", "ug", "uk", "ur", "uz", "vi", "xh", "yi", "yo", "zh-CN", "zh-TW",
    "zh", "zu",
];

/// `quick_answers::TranslationV2Utils`.
pub struct TranslationV2Utils;

impl TranslationV2Utils {
    /// `IsSupported(language)`: whether `language` is the language subtag of a
    /// supported locale. The comparison is exact and case-sensitive, as in the
    /// C++ code.
    pub fn is_supported(language: &str) -> bool {
        SUPPORTED_LOCALES
            .iter()
            .any(|locale| language == language_subtag_using_language_tag(locale))
    }
}

/// The deprecated language codes that the canonicalization of `base::i18n`
/// replaces, with their replacements. The C++ tests pin down `iw` to `he` and
/// `tl` to `fil`.
const CANONICAL_LANGUAGE_REPLACEMENTS: [(&str, &str); 2] = [("iw", "he"), ("tl", "fil")];

/// `base::i18n::GetLanguageSubtagUsingLanguageTag(locale)`: the primary
/// language subtag of `locale`, after the replacements of
/// [`CANONICAL_LANGUAGE_REPLACEMENTS`], or an empty string if it is not a valid
/// tag.
pub fn language_subtag_using_language_tag(locale: &str) -> &str {
    let primary = locale.split(['-', '_']).next().unwrap_or("");
    let valid =
        (2..=8).contains(&primary.len()) && primary.bytes().all(|b| b.is_ascii_alphabetic());
    if !valid {
        return "";
    }
    CANONICAL_LANGUAGE_REPLACEMENTS
        .iter()
        .find(|(deprecated, _)| *deprecated == primary)
        .map_or(primary, |(_, canonical)| canonical)
}

#[cfg(test)]
mod tests;
