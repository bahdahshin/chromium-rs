// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/autofill_l10n_util.h` and `.cc`.
//!
//! The C++ creates ICU collators. ICU is not ported, so the calls it makes are
//! the [`Icu`] trait, which the caller supplies. The logic around them is
//! ported here. The C++ logs when a collator cannot be created; this port does
//! not log.

/// The ICU calls that the collators need.
pub trait Icu {
    /// `icu::Locale`.
    type Locale;
    /// `icu::Collator`.
    type Collator;

    /// `icu::Locale::getEnglish()`.
    fn english(&self) -> Self::Locale;

    /// The locale from `base::i18n::GetDefaultIcuLocale()`, converted with
    /// `IcuLocaleConverter::FromLanguageTag`.
    fn default_locale(&self) -> Self::Locale;

    /// `icu::Collator::createInstance(locale, error_code)`. `None` when the
    /// result is null or the error code is not a success.
    fn create_instance(&self, locale: &Self::Locale) -> Option<Self::Collator>;

    /// `collator->setStrength(icu::Collator::PRIMARY)`.
    fn set_primary_strength(&self, collator: &mut Self::Collator);

    /// `base::i18n::CompareString16WithCollator(collator, lhs, rhs) == UCOL_EQUAL`.
    fn compare_string16_equal(&self, collator: &Self::Collator, lhs: &[u16], rhs: &[u16]) -> bool;
}

/// `GetCollatorForLocale`: the collator for `locale`. When that fails, the
/// collator for English. `None` when both fail.
pub fn get_collator_for_locale<I: Icu>(icu: &I, locale: &I::Locale) -> Option<I::Collator> {
    if let Some(collator) = icu.create_instance(locale) {
        return Some(collator);
    }
    // Attempt to load the English locale. On some systems the default locale is
    // invalid to ICU, see crbug.com/558625.
    icu.create_instance(&icu.english())
}

/// `autofill::l10n::CaseInsensitiveCompare`: compares strings ignoring case, with
/// the collator of a locale at primary strength.
pub struct CaseInsensitiveCompare<I: Icu> {
    icu: I,
    collator: Option<I::Collator>,
}

impl<I: Icu> CaseInsensitiveCompare<I> {
    /// Uses the default locale.
    pub fn new(icu: I) -> Self {
        let locale = icu.default_locale();
        Self::with_locale(icu, &locale)
    }

    /// Uses `locale`. Used for testing.
    pub fn with_locale(icu: I, locale: &I::Locale) -> Self {
        let mut collator = get_collator_for_locale(&icu, locale);
        if let Some(collator) = collator.as_mut() {
            icu.set_primary_strength(collator);
        }
        Self { icu, collator }
    }

    /// Whether the strings are equal ignoring case. Without a collator, the
    /// strings must be identical.
    pub fn strings_equal(&self, lhs: &[u16], rhs: &[u16]) -> bool {
        match &self.collator {
            Some(collator) => self.icu.compare_string16_equal(collator, lhs, rhs),
            None => lhs == rhs,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fake ICU. Locales are strings. A collator is created for every locale
    /// except those in `unsupported`, and compares ASCII case-insensitively.
    struct FakeIcu {
        unsupported: Vec<&'static str>,
        default: &'static str,
    }

    impl Icu for FakeIcu {
        type Locale = String;
        type Collator = u32;

        fn english(&self) -> String {
            "en".to_owned()
        }

        fn default_locale(&self) -> String {
            self.default.to_owned()
        }

        fn create_instance(&self, locale: &String) -> Option<u32> {
            if self.unsupported.contains(&locale.as_str()) {
                None
            } else {
                Some(0)
            }
        }

        fn set_primary_strength(&self, collator: &mut u32) {
            *collator += 1;
        }

        fn compare_string16_equal(&self, _: &u32, lhs: &[u16], rhs: &[u16]) -> bool {
            String::from_utf16_lossy(lhs).eq_ignore_ascii_case(&String::from_utf16_lossy(rhs))
        }
    }

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn falls_back_to_english() {
        let icu = FakeIcu {
            unsupported: vec!["xx"],
            default: "xx",
        };
        assert_eq!(get_collator_for_locale(&icu, &"xx".to_owned()), Some(0));
        let icu = FakeIcu {
            unsupported: vec!["xx", "en"],
            default: "xx",
        };
        assert_eq!(get_collator_for_locale(&icu, &"xx".to_owned()), None);
    }

    #[test]
    fn strings_equal_ignores_case_with_collator() {
        let icu = FakeIcu {
            unsupported: vec![],
            default: "en",
        };
        let compare = CaseInsensitiveCompare::new(icu);
        assert!(compare.strings_equal(&utf16("Hello"), &utf16("hELLO")));
        assert!(!compare.strings_equal(&utf16("Hello"), &utf16("Hell")));
    }

    #[test]
    fn strings_equal_without_collator_is_exact() {
        let icu = FakeIcu {
            unsupported: vec!["xx", "en"],
            default: "xx",
        };
        let compare = CaseInsensitiveCompare::new(icu);
        assert!(!compare.strings_equal(&utf16("Hello"), &utf16("hello")));
        assert!(compare.strings_equal(&utf16("Hello"), &utf16("Hello")));
    }

    #[test]
    fn with_locale_sets_primary_strength_once() {
        let icu = FakeIcu {
            unsupported: vec![],
            default: "en",
        };
        let compare = CaseInsensitiveCompare::with_locale(icu, &"fr".to_owned());
        assert_eq!(compare.collator, Some(1));
    }
}
