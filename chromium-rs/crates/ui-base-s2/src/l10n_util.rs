// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/base/l10n/l10n_util.{h,cc}`.
//!
//! The C++ code uses ICU, the BCP 47 language tag library, the locale matchers
//! and the resource bundle. None of these are ported as crates, so they are
//! the methods of [`L10nServices`], which the caller implements. The logic
//! around them is ported here as the C++ has it.

use chromium_base::strings::trim_ascii_whitespace;
use std::env;
use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;

/// A UTF-16 string (`std::u16string`). It may hold unpaired surrogates, so it
/// is not a Rust `String`.
pub type String16 = Vec<u16>;

/// A BCP 47 language tag (`base::i18n::LanguageTag`).
pub trait LanguageTag: Clone + PartialEq {
    /// The canonical string of the tag (`tag_string()`).
    fn tag_string(&self) -> &str;
    /// The language subtag, such as `zh` for `zh-Hant` (`language_subtag()`).
    fn language_subtag(&self) -> &str;
}

/// What the l10n functions need from ICU, the locale matchers, the default ICU
/// locale and the resource bundle. Each method names the C++ call it stands
/// for.
pub trait L10nServices {
    type Tag: LanguageTag;

    /// `base::i18n::GetLanguageTagFromString`: parses and canonicalises a tag.
    fn language_tag_from_string(&self, tag: &str) -> Option<Self::Tag>;

    /// `base::i18n::GetKnownLanguageTag`: a tag the caller knows is valid.
    fn known_language_tag(&self, tag: &str) -> Self::Tag;

    /// `ResourceBundle::LocaleDataPakExists` with the default gender: whether
    /// the locale's `.pak` file is on disk.
    fn locale_data_pak_exists(&self, locale: &Self::Tag) -> bool;

    /// `ui_l10n::GetPlatformLanguageMatcher().Match`: the best platform locale
    /// for `locale`, without I/O.
    fn platform_match(&self, locale: &Self::Tag) -> Option<Self::Tag>;

    /// `ui_l10n::GetPlatformLanguageMatcher().HasExactMatch`.
    fn platform_has_exact_match(&self, locale: &Self::Tag) -> bool;

    /// `ui_l10n::GetAcceptLanguageMatcher().Match`.
    fn accept_language_match(&self, locale: &Self::Tag) -> Option<Self::Tag>;

    /// `ui_l10n::GetAcceptLanguageTags()`: the accept-language list.
    fn accept_language_tags(&self) -> Vec<Self::Tag>;

    /// `ui_l10n::GetPlatformLanguageTags()`.
    fn platform_language_tags(&self) -> &[Self::Tag];

    /// `IcuLocaleConverter::...getDisplayName`: the name of `locale` in
    /// `display_locale`, as ICU has it. ICU may return the tag itself when it
    /// has no translation.
    fn icu_display_name(&self, locale: &Self::Tag, display_locale: &Self::Tag) -> String16;

    /// `IcuLocaleConverter::...getDisplayCountry`.
    fn icu_display_country(&self, country: &Self::Tag, display_locale: &Self::Tag) -> String16;

    /// `base::i18n::SetDefaultIcuLocale`.
    fn set_default_icu_locale(&self, locale: &Self::Tag);

    /// `base::i18n::IsRTL`.
    fn is_rtl(&self) -> bool;

    /// `base::i18n::AdjustStringForLocaleDirection`.
    fn adjust_string_for_locale_direction(&self, string: &mut String16);

    /// `SortVectorWithStringKey(locale, strings, false)`: sorts with the
    /// collation rules of `locale`.
    fn sort_strings_16(&self, locale: &str, strings: &mut [String16]);

    /// Whether the build is ChromeOS. On ChromeOS, the candidate locales are
    /// not read from the environment, and the preferred locale is parsed.
    fn is_chromeos(&self) -> bool {
        false
    }

    /// `ENABLE_PSEUDOLOCALES`: whether the `en-XA` and `ar-XB` names apply.
    fn pseudolocales_enabled(&self) -> bool {
        false
    }

    /// The environment variable `name` (`std::getenv`), if it is set. The
    /// candidates are read through this, so that a test can give its own
    /// values instead of changing the process environment.
    fn environment_variable(&self, name: &str) -> Option<OsString> {
        env::var_os(name)
    }
}

/// Whether `locale` has resource bundle data (`IsResourceBundleLocale`).
fn is_resource_bundle_locale<S: L10nServices>(services: &S, locale: &S::Tag) -> bool {
    services.locale_data_pak_exists(locale)
}

/// The display name of `locale` in `display_locale`, without the fallback to
/// English (`GetDisplayNameForLocaleInternal`). The Android and iOS branches
/// are not ported. The Linux and ChromeOS branch asks ICU.
fn get_display_name_for_locale_internal<S: L10nServices>(
    services: &S,
    locale: &S::Tag,
    display_locale: &S::Tag,
) -> String16 {
    if *locale == services.known_language_tag("zh-TW") {
        return get_display_name_for_locale_internal(
            services,
            &services.known_language_tag("zh-Hant"),
            display_locale,
        );
    }
    if *locale == services.known_language_tag("zh-CN") {
        return get_display_name_for_locale_internal(
            services,
            &services.known_language_tag("zh-Hans"),
            display_locale,
        );
    }

    if services.pseudolocales_enabled() {
        if *locale == services.known_language_tag("en-XA") {
            return utf16("Long strings pseudolocale (en-XA)");
        } else if *locale == services.known_language_tag("ar-XB") {
            return utf16("RTL pseudolocale (ar-XB)");
        }
    }

    services.icu_display_name(locale, display_locale)
}

/// Whether a display name for `locale` exists in `display_locale`
/// (`IsLocaleNameTranslated`).
fn is_locale_name_translated<S: L10nServices>(
    services: &S,
    locale: &S::Tag,
    display_locale: &S::Tag,
) -> bool {
    let display_name = get_display_name_for_locale_tags(
        services,
        locale,
        display_locale,
        /*is_for_ui=*/ false,
        /*disallow_default=*/ false,
    );
    // ICU sets the error code whether or not it has a translation, so the
    // name is compared with the tag. When ICU has no name, the tag is what it
    // returns.
    !display_name.iter().all(|&unit| unit < 0x80) || display_name != utf16(locale.tag_string())
}

/// The candidate locales from the environment (`GetCandidates`). On Linux, the
/// variables LANGUAGE, LC_ALL, LC_MESSAGES and LANG are read in that order.
/// Each may hold a list separated by `:`. ChromeOS reads none.
fn get_candidates<S: L10nServices>(services: &S) -> Vec<S::Tag> {
    let mut candidates = Vec::new();
    if services.is_chromeos() {
        return candidates;
    }
    for var_name in ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"] {
        let Some(value) = services.environment_variable(var_name) else {
            continue;
        };
        if value.is_empty() {
            continue;
        }
        for piece in value.as_bytes().split(|&byte| byte == b':') {
            // Trim ASCII whitespace, as base::TRIM_WHITESPACE does for these
            // values. A piece that is not UTF-8 cannot be a language tag.
            let Ok(candidate) = std::str::from_utf8(piece) else {
                continue;
            };
            let candidate = trim_ascii_whitespace(candidate);
            if candidate.is_empty() {
                continue;
            }
            if let Some(tag) = services.language_tag_from_string(candidate) {
                candidates.push(tag);
            }
        }
    }
    candidates
}

/// The preferred tag, parsed from `preferred_locale` (`GetPreferredTag`). The
/// Linux desktop build ignores it, and ChromeOS parses it. The Apple branch,
/// which reads the locale override, is not ported.
fn get_preferred_tag<S: L10nServices>(services: &S, preferred_locale: &str) -> Option<S::Tag> {
    if services.is_chromeos() {
        services.language_tag_from_string(preferred_locale)
    } else {
        None
    }
}

/// Resolves a language tag to a locale with resource data (the
/// `LanguageTag` overload of `CheckAndResolveLocale`).
fn check_and_resolve_locale_tag<S: L10nServices>(services: &S, locale: &S::Tag) -> Option<S::Tag> {
    if is_resource_bundle_locale(services, locale) {
        return Some(locale.clone());
    }

    let matched = services.platform_match(locale)?;
    if !is_resource_bundle_locale(services, &matched) {
        return None;
    }
    Some(matched)
}

/// Resolves a locale string to a locale with resource data
/// (`CheckAndResolveLocale`). Returns `None` when no locale can be resolved.
pub fn check_and_resolve_locale<S: L10nServices>(services: &S, locale: &str) -> Option<String> {
    let tag = services.language_tag_from_string(locale)?;
    check_and_resolve_locale_tag(services, &tag).map(|resolved| resolved.tag_string().to_string())
}

/// The application locale, without setting the default ICU locale
/// (`GetApplicationLocaleInternal`). Returns an empty string when none resolves.
pub fn get_application_locale_internal<S: L10nServices>(services: &S, pref_locale: &str) -> String {
    // The preferred tag is tried first, and it accepts a non-exact match.
    if let Some(preferred_tag) = get_preferred_tag(services, pref_locale) {
        if let Some(resolved) = check_and_resolve_locale_tag(services, &preferred_tag) {
            return resolved.tag_string().to_string();
        }
    }

    for candidate in get_candidates(services) {
        // An exact platform match with resource data is returned at once.
        if services.platform_has_exact_match(&candidate)
            && is_resource_bundle_locale(services, &candidate)
        {
            return candidate.tag_string().to_string();
        }

        // Otherwise a resolved match is returned, unless an exact one comes
        // later in the candidates.
        if let Some(resolved) = check_and_resolve_locale_tag(services, &candidate) {
            return resolved.tag_string().to_string();
        }
    }

    // Fall back to en-US, if it has resource data.
    let en_us = services.known_language_tag("en-US");
    if is_resource_bundle_locale(services, &en_us) {
        "en-US".to_string()
    } else {
        String::new()
    }
}

/// The application locale (`GetApplicationLocale`). The command line, then
/// `pref_locale`, then the system locale. When `set_icu_locale` is true and
/// the locale is not empty, it becomes the default ICU locale.
pub fn get_application_locale<S: L10nServices>(
    services: &S,
    pref_locale: &str,
    set_icu_locale: bool,
) -> String {
    let locale = get_application_locale_internal(services, pref_locale);
    if set_icu_locale && !locale.is_empty() {
        if let Some(language_tag) = services.language_tag_from_string(&locale) {
            services.set_default_icu_locale(&language_tag);
        }
    }
    locale
}

/// The display name of `locale` in `display_locale`, as UTF-16
/// (`GetDisplayNameForLocale`, `LanguageTag` overload).
///
/// When the name is empty and `disallow_default` is false, the name is taken
/// in English. When `is_for_ui` is true and the locale direction is RTL, the
/// string is adjusted for it.
pub fn get_display_name_for_locale_tags<S: L10nServices>(
    services: &S,
    locale: &S::Tag,
    display_locale: &S::Tag,
    is_for_ui: bool,
    disallow_default: bool,
) -> String16 {
    let mut display_name = get_display_name_for_locale_internal(services, locale, display_locale);
    if display_name.is_empty() && !disallow_default {
        let en_us = services.known_language_tag("en-US");
        display_name = get_display_name_for_locale_internal(services, locale, &en_us);
    }
    if is_for_ui && services.is_rtl() {
        services.adjust_string_for_locale_direction(&mut display_name);
    }
    display_name
}

/// The display name of `locale` in `display_locale`, from strings
/// (`GetDisplayNameForLocale`, string overload). The name is empty if either
/// string is not a valid tag.
pub fn get_display_name_for_locale<S: L10nServices>(
    services: &S,
    locale: &str,
    display_locale: &str,
    is_for_ui: bool,
    disallow_default: bool,
) -> String16 {
    let Some(locale_tag) = services.language_tag_from_string(locale) else {
        return String16::new();
    };
    let Some(display_locale_tag) = services.language_tag_from_string(display_locale) else {
        return String16::new();
    };
    get_display_name_for_locale_tags(
        services,
        &locale_tag,
        &display_locale_tag,
        is_for_ui,
        disallow_default,
    )
}

/// The display name of the country `country_code` in `display_locale`
/// (`GetDisplayNameForCountry`). The name is empty if `country_code` is not
/// valid, or if `display_locale` is `und`. This is not built for iOS.
pub fn get_display_name_for_country<S: L10nServices>(
    services: &S,
    country_code: &str,
    display_locale: &S::Tag,
) -> String16 {
    if *display_locale == services.known_language_tag("und") {
        return String16::new();
    }
    let Some(und_with_country) = services.language_tag_from_string(&format!("und-{country_code}"))
    else {
        return String16::new();
    };
    services.icu_display_country(&und_with_country, display_locale)
}

/// Sorts `strings` with the collation rules of `locale` (`SortStrings16`).
pub fn sort_strings_16<S: L10nServices>(services: &S, locale: &str, strings: &mut [String16]) {
    services.sort_strings_16(locale, strings);
}

/// Whether `locale` should be shown to the user as a UI locale
/// (`IsUserFacingUILocale`). Chinese and Norwegian (`no`) locales without
/// resource data are not shown.
pub fn is_user_facing_ui_locale<S: L10nServices>(services: &S, locale: &S::Tag) -> bool {
    // No I/O here, as callers may be on threads where I/O is not allowed.
    let Some(matched) = services.platform_match(locale) else {
        return false;
    };

    // Locales with strings on disk are always shown.
    if matched == *locale {
        return true;
    }

    let language = locale.language_subtag();

    // Chinese locales other than the ones with strings on disk are not shown.
    if language.eq_ignore_ascii_case("zh") {
        return false;
    }

    // Norwegian (no) is not shown, because it has no written form. Nynorsk and
    // Bokmål are.
    if language.eq_ignore_ascii_case("no") {
        return false;
    }

    true
}

/// The UI locales that are shown to the user, from the accept-language list
/// (`GetUserFacingUILocaleList`). The C++ caches the list in a static. This
/// port computes it on each call, since the services are supplied by the
/// caller.
pub fn get_user_facing_ui_locale_list<S: L10nServices>(services: &S) -> Vec<String> {
    services
        .accept_language_tags()
        .into_iter()
        .filter(|tag| is_user_facing_ui_locale(services, tag))
        .map(|tag| tag.tag_string().to_string())
        .collect()
}

/// The accept-language codes whose display name exists in `display_locale`
/// (`GetAcceptLanguagesForLocale`). When `display_locale` is not a valid tag,
/// nothing is filtered out.
pub fn get_accept_languages_for_locale<S: L10nServices>(
    services: &S,
    display_locale: &str,
) -> Vec<String> {
    let display_locale_tag = services.language_tag_from_string(display_locale);
    let mut result = Vec::new();
    for tag in services.accept_language_tags() {
        if let Some(display) = &display_locale_tag {
            if !is_locale_name_translated(services, &tag, display) {
                // The C++ comment says these would be listed last, in brackets. Here they
                // are skipped.
                continue;
            }
        }
        result.push(tag.tag_string().to_string());
    }
    result
}

/// The accept-language tags whose display name exists in `display_locale`
/// (`GetAcceptLanguageTagsForLocale`).
pub fn get_accept_language_tags_for_locale<S: L10nServices>(
    services: &S,
    display_locale: &S::Tag,
) -> Vec<S::Tag> {
    services
        .accept_language_tags()
        .into_iter()
        .filter(|tag| is_locale_name_translated(services, tag, display_locale))
        .collect()
}

/// Appends the untranslated accept-language codes to `locale_codes`
/// (`GetAcceptLanguages`).
pub fn get_accept_languages<S: L10nServices>(services: &S, locale_codes: &mut Vec<String>) {
    for tag in services.accept_language_tags() {
        locale_codes.push(tag.tag_string().to_string());
    }
}

/// Whether `locale` is an accept language with a display name in
/// `display_locale` (`IsAcceptLanguageDisplayable`).
pub fn is_accept_language_displayable<S: L10nServices>(
    services: &S,
    display_locale: &S::Tag,
    locale: &S::Tag,
) -> bool {
    services.accept_language_match(locale).is_some()
        && is_locale_name_translated(services, locale, display_locale)
}

/// The languages that are in the accept-language list (`KeepAcceptedLanguages`).
pub fn keep_accepted_languages<S: L10nServices>(services: &S, languages: &[S::Tag]) -> Vec<S::Tag> {
    languages
        .iter()
        .filter(|language| services.accept_language_match(language).is_some())
        .cloned()
        .collect()
}

/// The accept-language tags as strings (`GetAcceptLanguageListForTesting`).
pub fn get_accept_language_list_for_testing<S: L10nServices>(services: &S) -> Vec<String> {
    services
        .accept_language_tags()
        .iter()
        .map(|tag| tag.tag_string().to_string())
        .collect()
}

/// The platform locales (`GetPlatformLocalesForTesting`).
pub fn get_platform_locales_for_testing<S: L10nServices>(services: &S) -> &[S::Tag] {
    services.platform_language_tags()
}

/// Converts a string literal to UTF-16.
fn utf16(text: &str) -> String16 {
    text.encode_utf16().collect()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::{BTreeMap, BTreeSet};
    use std::ffi::OsString;

    use super::*;

    /// A language tag of the fake: its canonical string.
    #[derive(Clone, Debug, PartialEq, Eq)]
    struct FakeTag(String);

    impl FakeTag {
        /// `LanguageTag::WithLanguageSubtagOnly()`.
        fn with_language_subtag_only(&self) -> FakeTag {
            FakeTag(self.language_subtag().to_string())
        }

        /// `LanguageTag::ToLegacyICUFormat()`: `_` instead of `-`.
        fn legacy_icu_format(&self) -> String {
            self.0.replace('-', "_")
        }
    }

    impl LanguageTag for FakeTag {
        fn tag_string(&self) -> &str {
            &self.0
        }

        fn language_subtag(&self) -> &str {
            self.0.split('-').next().unwrap_or_default()
        }
    }

    /// `base::i18n::GetLanguageTagFromString` for the forms that the tests use:
    /// `-` or `_` separators, a `.codeset` or `@modifier` suffix, canonical case,
    /// and the alias `iw` for `he`. Other aliases are left to the matchers.
    fn parse_tag(text: &str) -> Option<FakeTag> {
        let end = text.find(['.', '@']).unwrap_or(text.len());
        let normalized = text[..end].replace('_', "-");
        let mut parts = normalized.split('-');
        let language = parts.next()?;
        if !(2..=3).contains(&language.len()) || !language.bytes().all(|b| b.is_ascii_alphabetic())
        {
            return None;
        }
        let mut canonical = language.to_ascii_lowercase();
        let mut has_region = false;
        for part in parts {
            let is_alpha = part.bytes().all(|b| b.is_ascii_alphabetic());
            if part.len() == 4 && is_alpha && !has_region {
                canonical.push('-');
                for (index, c) in part.chars().enumerate() {
                    canonical.push(if index == 0 {
                        c.to_ascii_uppercase()
                    } else {
                        c.to_ascii_lowercase()
                    });
                }
            } else if !has_region
                && ((part.len() == 2 && is_alpha)
                    || (part.len() == 3 && part.bytes().all(|b| b.is_ascii_digit())))
            {
                canonical.push('-');
                canonical.push_str(&part.to_ascii_uppercase());
                has_region = true;
            } else {
                return None;
            }
        }
        if canonical == "iw" {
            canonical = "he".to_string();
        }
        Some(FakeTag(canonical))
    }

    /// The `.pak` files of the default test set (`kDefaultLocalesOnDisk`).
    const DEFAULT_LOCALES_ON_DISK: &[&str] = &[
        "am", "ca", "en-GB", "en-US", "es", "es-419", "fil", "fr", "he", "nb", "pt-BR", "pt-PT",
        "zh-CN", "zh-TW",
    ];

    /// The platform locales, sorted (`ui_l10n::GetPlatformLanguageTags`).
    const PLATFORM_LOCALES: &[&str] = &[
        "am", "ca", "de", "en-GB", "en-US", "es", "es-419", "fil", "fr", "he", "nb", "pt-BR",
        "pt-PT", "zh-CN", "zh-TW",
    ];

    /// Data of the platform matcher: the tags it maps to a platform locale.
    /// The rules for other tags are in `platform_match_tag`.
    const PLATFORM_ALIASES: &[(&str, &str)] = &[
        ("tl", "fil"),
        ("no", "nb"),
        ("zh", "zh-CN"),
        ("zh-HK", "zh-TW"),
        ("zh-MO", "zh-TW"),
        ("zh-SG", "zh-CN"),
        ("pt", "pt-BR"),
        ("pt-AO", "pt-PT"),
        ("es-ES", "es"),
        ("en-CA", "en-GB"),
        ("en-AU", "en-GB"),
        ("en-NZ", "en-GB"),
        ("en-ZA", "en-GB"),
    ];

    /// The platform matcher for `tag`, without I/O. Exact platform locales
    /// match themselves, aliases match their target, English matches `en-US`
    /// unless it is listed above, other Spanish regions match `es-419`, and
    /// any other tag matches the first platform locale of its language.
    fn platform_match_tag(tag: &str) -> Option<&'static str> {
        if let Some(exact) = PLATFORM_LOCALES.iter().find(|candidate| **candidate == tag) {
            return Some(*exact);
        }
        if let Some((_, target)) = PLATFORM_ALIASES.iter().find(|(from, _)| *from == tag) {
            return Some(*target);
        }
        let (language, region) = match tag.split_once('-') {
            Some((language, region)) => (language, Some(region)),
            None => (tag, None),
        };
        match language {
            "en" => Some("en-US"),
            "es" if region.is_some_and(|region| region != "ES") => Some("es-419"),
            _ => PLATFORM_LOCALES
                .iter()
                .find(|candidate| candidate.split('-').next() == Some(language))
                .copied(),
        }
    }

    /// The accept-language list (`ui_l10n::GetAcceptLanguageTags`). It has no
    /// `en-DE`, which is in ICU's list but not in this one.
    const ACCEPT_LOCALES: &[&str] = &[
        "de", "en", "en-CA", "en-GB", "en-US", "eo", "es", "es-419", "es-AR", "es-ES", "fil", "fr",
        "fr-CA", "fr-FR", "he", "no", "zh", "zh-CN", "zh-HK", "zh-TW", "zu",
    ];

    /// English display names, as ICU has them. ICU gives the tag when it has no
    /// name for it.
    const DISPLAY_NAMES: &[(&str, &str)] = &[
        ("am", "Amharic"),
        ("ca", "Catalan"),
        ("de", "German"),
        ("en", "English"),
        ("en-GB", "English (United Kingdom)"),
        ("en-US", "English (United States)"),
        ("es", "Spanish"),
        ("es-419", "Spanish (Latin America)"),
        ("fil", "Filipino"),
        ("tl", "Filipino"),
        ("fr", "French"),
        ("he", "Hebrew"),
        ("mo-MD", "Romanian (Moldova)"),
        ("ro-MD", "Romanian (Moldova)"),
        ("nb", "Norwegian Bokmål"),
        ("pt-BR", "Portuguese (Brazil)"),
        ("pt-PT", "Portuguese (Portugal)"),
        ("zh", "Chinese"),
        ("zh-Hans", "Chinese (Simplified)"),
        ("zh-Hant", "Chinese (Traditional)"),
        ("zu", "Zulu"),
    ];

    /// Display names in Hebrew, which is the display locale `he`.
    const HEBREW_DISPLAY_NAMES: &[(&str, &str)] = &[("en-US", "אנגלית (ארצות הברית)")];

    /// Country names in English, for `und-<country>` tags.
    const COUNTRY_NAMES: &[(&str, &str)] = &[("und-BR", "Brazil"), ("und-419", "Latin America")];

    const LRM: u16 = 0x200E;
    const RLM: u16 = 0x200F;
    const LRE: u16 = 0x202A;
    const RLE: u16 = 0x202B;
    const PDF: u16 = 0x202C;

    /// Services with fixed locale data. The `.pak` files, the environment and
    /// the default ICU locale are set per test, so tests do not share state.
    struct FakeServices {
        chromeos: bool,
        uses_language_env: bool,
        platform: Vec<FakeTag>,
        paks: RefCell<BTreeSet<String>>,
        env: RefCell<BTreeMap<String, String>>,
        icu_locale: RefCell<FakeTag>,
    }

    impl FakeServices {
        /// The Linux build with GLib. The candidates come from `LANGUAGE`,
        /// `LC_ALL`, `LC_MESSAGES` and `LANG`, and the default locale is set
        /// through `LANGUAGE`.
        fn glib() -> Self {
            Self::new(false, true)
        }

        /// ChromeOS. No candidates are read, and the preferred locale is parsed.
        fn chromeos() -> Self {
            Self::new(true, false)
        }

        fn new(chromeos: bool, uses_language_env: bool) -> Self {
            FakeServices {
                chromeos,
                uses_language_env,
                platform: PLATFORM_LOCALES
                    .iter()
                    .map(|tag| FakeTag(tag.to_string()))
                    .collect(),
                paks: RefCell::new(BTreeSet::new()),
                env: RefCell::new(BTreeMap::new()),
                icu_locale: RefCell::new(FakeTag("en-US".to_string())),
            }
        }

        /// `SetUpLocales`: makes `.pak` files exist for `locales`.
        fn set_up_locales(&self, locales: &[&str]) {
            self.paks
                .borrow_mut()
                .extend(locales.iter().map(|locale| locale.to_string()));
        }

        fn set_env(&self, name: &str, value: &str) {
            self.env
                .borrow_mut()
                .insert(name.to_string(), value.to_string());
        }

        fn unset_env(&self, name: &str) {
            self.env.borrow_mut().remove(name);
        }

        /// `GetKnownLanguageTag` and `GetLanguageTagFromString` for test input.
        fn tag(&self, text: &str) -> FakeTag {
            parse_tag(text).unwrap_or_else(|| FakeTag(text.to_string()))
        }

        /// `SetIcuLocaleForTest`.
        fn set_icu_locale_for_test(&self, tag: &FakeTag) {
            *self.icu_locale.borrow_mut() = tag.clone();
        }

        /// `GetDefaultIcuLocale()`.
        fn icu_locale(&self) -> FakeTag {
            self.icu_locale.borrow().clone()
        }

        /// `SetDefaultLocaleForTest`: the locale comes from `LANGUAGE` on
        /// GLib, and from the ICU locale otherwise.
        fn set_default_locale_for_test(&self, tag: &FakeTag) {
            if self.uses_language_env {
                self.set_env("LANGUAGE", &tag.legacy_icu_format());
            } else {
                self.set_icu_locale_for_test(tag);
            }
        }

        /// `GetApplicationLocale(pref)`, which also sets the ICU locale.
        fn app_locale(&self, pref: &str) -> String {
            get_application_locale(self, pref, true)
        }

        /// `GetApplicationLocale(pref, false)`.
        fn app_locale_without_icu(&self, pref: &str) -> String {
            get_application_locale(self, pref, false)
        }

        /// `GetKnownLanguageTag`.
        fn known(&self, text: &str) -> FakeTag {
            self.tag(text)
        }
    }

    impl L10nServices for FakeServices {
        type Tag = FakeTag;

        fn language_tag_from_string(&self, tag: &str) -> Option<FakeTag> {
            parse_tag(tag)
        }

        fn known_language_tag(&self, tag: &str) -> FakeTag {
            self.tag(tag)
        }

        fn locale_data_pak_exists(&self, locale: &FakeTag) -> bool {
            self.paks.borrow().contains(locale.tag_string())
        }

        fn platform_match(&self, locale: &FakeTag) -> Option<FakeTag> {
            platform_match_tag(locale.tag_string()).map(|tag| FakeTag(tag.to_string()))
        }

        fn platform_has_exact_match(&self, locale: &FakeTag) -> bool {
            PLATFORM_LOCALES.contains(&locale.tag_string())
        }

        fn accept_language_match(&self, locale: &FakeTag) -> Option<FakeTag> {
            let tag = match locale.tag_string() {
                "tl" => "fil",
                other => other,
            };
            ACCEPT_LOCALES
                .contains(&tag)
                .then(|| FakeTag(tag.to_string()))
        }

        fn accept_language_tags(&self) -> Vec<FakeTag> {
            ACCEPT_LOCALES
                .iter()
                .map(|tag| FakeTag(tag.to_string()))
                .collect()
        }

        fn platform_language_tags(&self) -> &[FakeTag] {
            &self.platform
        }

        fn icu_display_name(&self, locale: &FakeTag, display_locale: &FakeTag) -> String16 {
            let tag = locale.tag_string();
            let name = if display_locale.tag_string() == "he" {
                HEBREW_DISPLAY_NAMES
                    .iter()
                    .find(|(from, _)| *from == tag)
                    .map(|(_, name)| name.to_string())
            } else {
                None
            };
            let name = name.or_else(|| {
                DISPLAY_NAMES
                    .iter()
                    .find(|(from, _)| *from == tag)
                    .map(|(_, name)| name.to_string())
            });
            let name = name.unwrap_or_else(|| match tag.split_once('-') {
                // ICU writes an unknown language and region as "xx (XX)".
                Some((language, region)) if region.len() == 2 => {
                    format!("{language} ({region})")
                }
                _ => tag.to_string(),
            });
            utf16(&name)
        }

        fn icu_display_country(&self, country: &FakeTag, _display_locale: &FakeTag) -> String16 {
            let tag = country.tag_string();
            let name = COUNTRY_NAMES
                .iter()
                .find(|(from, _)| *from == tag)
                .map(|(_, name)| name.to_string())
                // ICU gives the code itself for a country it has no name for.
                .unwrap_or_else(|| tag.rsplit('-').next().unwrap_or_default().to_string());
            utf16(&name)
        }

        fn set_default_icu_locale(&self, locale: &FakeTag) {
            *self.icu_locale.borrow_mut() = locale.clone();
        }

        fn is_rtl(&self) -> bool {
            let icu = self.icu_locale.borrow();
            matches!(icu.language_subtag(), "he" | "iw" | "ar" | "fa" | "ur")
        }

        /// `AdjustStringForLocaleDirection` as the Linux code does it.
        fn adjust_string_for_locale_direction(&self, string: &mut String16) {
            if string.is_empty() {
                return;
            }
            let ui_is_rtl = self.is_rtl();
            let has_rtl_chars = string.iter().any(|&unit| (0x0590..=0x08FF).contains(&unit));
            if !ui_is_rtl && !has_rtl_chars {
                return;
            }
            let embedding = if has_rtl_chars { RLE } else { LRE };
            let mark = if ui_is_rtl { RLM } else { LRM };
            let mut wrapped = vec![mark, embedding];
            wrapped.extend_from_slice(string);
            wrapped.push(PDF);
            wrapped.push(mark);
            *string = wrapped;
        }

        /// A collation that ignores case first, so that "a" < "b" < "C" < "d".
        fn sort_strings_16(&self, _locale: &str, strings: &mut [String16]) {
            strings.sort_by_key(|string| {
                (
                    String::from_utf16_lossy(string).to_lowercase(),
                    string.clone(),
                )
            });
        }

        fn is_chromeos(&self) -> bool {
            self.chromeos
        }

        fn environment_variable(&self, name: &str) -> Option<OsString> {
            self.env.borrow().get(name).map(OsString::from)
        }
    }

    fn utf16_to_utf8(text: &[u16]) -> String {
        String::from_utf16_lossy(text)
    }

    /// The tags of `GetLanguageTagListFromString`: comma-separated, and the
    /// tags that do not parse are left out.
    fn tag_list(services: &FakeServices, text: &str) -> Vec<FakeTag> {
        text.split(',')
            .map(str::trim)
            .filter(|piece| !piece.is_empty())
            .filter_map(|piece| services.language_tag_from_string(piece))
            .collect()
    }

    /// `SetDefaultLocaleForTest` and then the application locale, which is
    /// checked with its ICU language.
    fn check_default(services: &FakeServices, text: &str, locale: &str, icu_language: &str) {
        let tag = services.tag(text);
        services.set_default_locale_for_test(&tag);
        assert_eq!(services.app_locale(""), locale, "default locale {text}");
        assert_eq!(services.icu_locale().language_subtag(), icu_language);
    }

    /// `CheckUiDisplayNameForLocale`: the parentheses of the display name have
    /// the direction of the UI, `is_rtl`.
    fn check_ui_display_name_for_locale(
        services: &FakeServices,
        locale: &str,
        display_locale: &str,
        is_rtl: bool,
    ) {
        assert!(services.is_rtl());
        let result = get_display_name_for_locale(services, locale, display_locale, true, false);
        let mut rtl_direction = true;
        for &unit in &result[..result.len().saturating_sub(1)] {
            match unit {
                LRM | LRE => rtl_direction = false,
                RLM | RLE => rtl_direction = true,
                0x0028 | 0x0029 => {
                    assert_eq!(is_rtl, rtl_direction, "{locale} in {display_locale}")
                }
                _ => {}
            }
        }
    }

    /// `ui::test::ScopedApplicationLocale` for the ICU locale: sets it and
    /// restores the previous one on drop.
    struct ScopedApplicationLocale<'a> {
        services: &'a FakeServices,
        previous: FakeTag,
    }

    impl<'a> ScopedApplicationLocale<'a> {
        fn new(services: &'a FakeServices, locale: &FakeTag) -> Self {
            let previous = services.icu_locale();
            services.set_default_icu_locale(locale);
            ScopedApplicationLocale { services, previous }
        }
    }

    impl Drop for ScopedApplicationLocale<'_> {
        fn drop(&mut self) {
            self.services.set_default_icu_locale(&self.previous);
        }
    }

    fn utf16(text: &str) -> String16 {
        text.encode_utf16().collect()
    }

    #[test]
    fn check_and_resolve_locale_uses_exact_then_language_match() {
        let services = FakeServices::chromeos();
        services.set_up_locales(&["de", "en-US", "fr", "zh-Hant"]);
        assert_eq!(
            check_and_resolve_locale(&services, "de"),
            Some("de".to_string())
        );
        assert_eq!(
            check_and_resolve_locale(&services, "de-AT"),
            Some("de".to_string())
        );
        assert_eq!(check_and_resolve_locale(&services, "it"), None);
        assert_eq!(check_and_resolve_locale(&services, "not a tag"), None);
    }

    #[test]
    fn application_locale_uses_preference_then_en_us() {
        let services = FakeServices::chromeos();
        services.set_up_locales(DEFAULT_LOCALES_ON_DISK);
        // No candidates are read in ChromeOS mode, so the fallback is en-US.
        assert_eq!(services.app_locale_without_icu(""), "en-US");
        assert_eq!(services.app_locale_without_icu("fr-CA"), "fr");
        // An unsupported preference falls back as well.
        assert_eq!(services.app_locale_without_icu("it"), "en-US");
    }

    #[test]
    fn application_locale_sets_default_icu_locale() {
        let services = FakeServices::chromeos();
        services.set_up_locales(&["de"]);
        assert_eq!(get_application_locale(&services, "de", true), "de");
        assert_eq!(services.icu_locale(), FakeTag("de".to_string()));
    }

    #[test]
    fn display_name_for_locale_maps_chinese_and_falls_back_to_english() {
        let services = FakeServices::glib();
        assert_eq!(
            get_display_name_for_locale(&services, "zh-TW", "en", false, false),
            utf16("Chinese (Traditional)")
        );
        assert_eq!(
            get_display_name_for_locale(&services, "zh-CN", "en", false, false),
            utf16("Chinese (Simplified)")
        );
        // With no translation, ICU gives the tag, and the tag is the result.
        assert_eq!(
            get_display_name_for_locale(&services, "xx", "en", false, false),
            utf16("xx")
        );
    }

    #[test]
    fn display_name_for_locale_with_invalid_tag_is_empty() {
        let services = FakeServices::glib();
        assert!(get_display_name_for_locale(&services, "not a tag", "en", false, false).is_empty());
        assert!(get_display_name_for_locale(&services, "en", "not a tag", false, false).is_empty());
    }

    #[test]
    fn display_name_for_country_rules() {
        let services = FakeServices::glib();
        let en = services.known_language_tag("en");
        let und = services.known_language_tag("und");
        assert_eq!(
            get_display_name_for_country(&services, "BR", &en),
            utf16("Brazil")
        );
        assert!(get_display_name_for_country(&services, "BR", &und).is_empty());
        assert!(get_display_name_for_country(&services, "", &en).is_empty());
    }

    /// `GetDisplayNameForCountryEmptyCode`.
    #[test]
    fn get_display_name_for_country_empty_code() {
        let services = FakeServices::glib();
        let en = services.known_language_tag("en");
        assert_eq!(get_display_name_for_country(&services, "", &en), utf16(""));
    }

    #[test]
    fn user_facing_ui_locales_skip_chinese_and_norwegian_without_data() {
        let services = FakeServices::glib();
        let tag = |text: &str| services.known_language_tag(text);
        assert!(is_user_facing_ui_locale(&services, &tag("en-GB")));
        assert!(is_user_facing_ui_locale(&services, &tag("nb")));
        assert!(!is_user_facing_ui_locale(&services, &tag("zh-HK")));
        assert!(!is_user_facing_ui_locale(&services, &tag("no-XX")));
        assert!(!is_user_facing_ui_locale(&services, &tag("eo")));
        let list = get_user_facing_ui_locale_list(&services);
        assert!(list.contains(&"en-GB".to_string()));
        assert!(!list.contains(&"zh-HK".to_string()));
        assert!(!list.contains(&"eo".to_string()));
    }

    #[test]
    fn accept_languages_for_locale_skip_untranslated_names() {
        let services = FakeServices::glib();
        let english = get_accept_languages_for_locale(&services, "en");
        assert!(english.contains(&"en-US".to_string()));
        assert!(english.contains(&"de".to_string()));
        // "eo" has no display name in the fake data, so it is skipped.
        assert!(!english.contains(&"eo".to_string()));
        // An invalid display locale filters nothing out.
        assert_eq!(
            get_accept_languages_for_locale(&services, "not a tag"),
            get_accept_language_list_for_testing(&services)
        );
    }

    #[test]
    fn keep_accepted_languages_keeps_only_accept_list_tags() {
        let services = FakeServices::glib();
        let tags = vec![
            services.known_language_tag("de"),
            services.known_language_tag("it"),
        ];
        let kept = keep_accepted_languages(&services, &tags);
        assert_eq!(kept, vec![services.known_language_tag("de")]);
        assert!(keep_accepted_languages(&services, &[]).is_empty());
    }

    #[test]
    fn is_accept_language_displayable_needs_both_checks() {
        let services = FakeServices::glib();
        let en = services.known_language_tag("en");
        assert!(is_accept_language_displayable(
            &services,
            &en,
            &services.known_language_tag("en-US")
        ));
        // "eo" is not in the display-name table, so it is not displayable.
        assert!(!is_accept_language_displayable(
            &services,
            &en,
            &services.known_language_tag("eo")
        ));
        // "it" has no accept-language entry.
        assert!(!is_accept_language_displayable(
            &services,
            &en,
            &services.known_language_tag("it")
        ));
    }

    #[test]
    fn sort_strings_16_sorts_the_strings() {
        let services = FakeServices::glib();
        let mut strings = vec![utf16("b"), utf16("a")];
        sort_strings_16(&services, "en", &mut strings);
        assert_eq!(strings, vec![utf16("a"), utf16("b")]);
    }

    /// `SortStringsUsingFunction`. The key is the string itself here.
    #[test]
    fn sort_strings_using_function() {
        let services = FakeServices::glib();
        let mut strings = vec![utf16("C"), utf16("d"), utf16("b"), utf16("a")];
        sort_strings_16(&services, "en-US", &mut strings);
        assert_eq!(
            strings,
            vec![utf16("a"), utf16("b"), utf16("C"), utf16("d")]
        );
    }

    /// `GetAppLocale_HasDefaultLocale_UseLocaleFromEnvironment`, on the GLib build.
    #[test]
    fn get_app_locale_has_default_locale_use_locale_from_environment() {
        let services = FakeServices::glib();
        services.set_up_locales(DEFAULT_LOCALES_ON_DISK);

        // The LANGUAGE variable is read, as in gettext.
        services.set_icu_locale_for_test(&services.known("en-US"));
        services.set_env("LANGUAGE", "xx:fr_CA");
        assert_eq!(services.app_locale(""), "fr");
        assert_eq!(services.icu_locale().language_subtag(), "fr");

        services.set_env("LANGUAGE", "xx:yy:en_gb.utf-8@quot");
        assert_eq!(services.app_locale(""), "en-GB");
        assert_eq!(services.icu_locale().language_subtag(), "en");

        services.set_env("LANGUAGE", "xx:zh-hk");
        assert_eq!(services.app_locale(""), "zh-TW");
        assert_eq!(services.icu_locale().language_subtag(), "zh");

        // When no language in LANGUAGE is valid, the fallback is en-US, and
        // LANG, LC_MESSAGES and LC_ALL are ignored.
        services.set_icu_locale_for_test(&services.known("fr-FR"));
        services.set_env("LANGUAGE", "xx:yy");
        assert_eq!(services.app_locale(""), "en-US");
        assert_eq!(services.icu_locale().language_subtag(), "en");

        services.set_env("LANGUAGE", "/fr:zh_CN");
        assert_eq!(services.app_locale(""), "zh-CN");
        assert_eq!(services.icu_locale().language_subtag(), "zh");

        // The order of the variables: LANGUAGE, LC_ALL, LC_MESSAGES, LANG.
        services.set_env("LANGUAGE", "fr");
        services.set_env("LC_ALL", "es");
        services.set_env("LC_MESSAGES", "he");
        services.set_env("LANG", "nb");
        assert_eq!(services.app_locale(""), "fr");
        assert_eq!(services.icu_locale().language_subtag(), "fr");
        services.unset_env("LANGUAGE");
        assert_eq!(services.app_locale(""), "es");
        assert_eq!(services.icu_locale().language_subtag(), "es");
        services.unset_env("LC_ALL");
        assert_eq!(services.app_locale(""), "he");
        assert_eq!(services.icu_locale().language_subtag(), "he");
        services.unset_env("LC_MESSAGES");
        assert_eq!(services.app_locale(""), "nb");
        assert_eq!(services.icu_locale().language_subtag(), "nb");
        services.unset_env("LANG");

        check_default(&services, "ca", "ca", "ca");
        check_default(&services, "ca-ES", "ca", "ca");
        check_default(&services, "ca_ES@valencia", "ca", "ca");
        check_default(&services, "ca_ES.UTF8@valencia", "ca", "ca");
    }

    /// `GetAppLocale_UseLocaleFromEnvironment_FirstEntryWinsOverExactFallback`.
    #[test]
    fn get_app_locale_use_locale_from_environment_first_entry_wins_over_exact_fallback() {
        let services = FakeServices::glib();
        services.set_up_locales(DEFAULT_LOCALES_ON_DISK);
        services.set_up_locales(&["de"]);
        services.set_icu_locale_for_test(&services.known("en-US"));
        services.set_env("LANG", "de_DE.UTF-8");

        // Control cases, which work correctly.
        services.unset_env("LANGUAGE");
        assert_eq!(services.app_locale(""), "de");
        services.set_env("LANGUAGE", "de_DE");
        assert_eq!(services.app_locale(""), "de");
        services.set_env("LANGUAGE", "de_DE:de");
        assert_eq!(services.app_locale(""), "de");
        services.set_env("LANGUAGE", "de_DE:en");
        assert_eq!(services.app_locale(""), "de");

        // The regional en_US fallback must not override the preferred de_DE.
        services.set_env("LANGUAGE", "de_DE:en_US");
        assert_eq!(services.app_locale(""), "de");
        services.set_env("LANGUAGE", "de_DE:en_US:en");
        assert_eq!(services.app_locale(""), "de");

        // The same with a different language pair.
        services.set_env("LANGUAGE", "fr_FR:en_US");
        assert_eq!(services.app_locale(""), "fr");
        services.set_env("LANGUAGE", "fr_CA:en_GB");
        assert_eq!(services.app_locale(""), "fr");

        // Spanish.
        services.set_env("LANGUAGE", "es_MX:en_US");
        assert_eq!(services.app_locale(""), "es-419");
        services.set_env("LANGUAGE", "es_ES:en_GB");
        assert_eq!(services.app_locale(""), "es");
    }

    /// `GetAppLocaleBasicTest`.
    #[test]
    fn get_app_locale_basic_test() {
        let services = FakeServices::glib();
        services.set_up_locales(DEFAULT_LOCALES_ON_DISK);

        check_default(&services, "en-US", "en-US", "en");
        check_default(&services, "xx", "en-US", "en");
    }

    /// `GetAppLocale_PlatformHasDefaultLocale`. The GLib build has a platform
    /// default locale, so this is the test that runs there.
    #[test]
    fn get_app_locale_platform_has_default_locale() {
        let services = FakeServices::glib();
        services.set_up_locales(DEFAULT_LOCALES_ON_DISK);

        check_default(&services, "en-GB", "en-GB", "en");
        check_default(&services, "fr-CA", "fr", "fr");
        check_default(&services, "es-MX", "es-419", "es");
        check_default(&services, "es-AR", "es-419", "es");
        check_default(&services, "es-ES", "es", "es");
        check_default(&services, "es", "es", "es");
        check_default(&services, "pt-PT", "pt-PT", "pt");
        check_default(&services, "pt-BR", "pt-BR", "pt");
        check_default(&services, "pt-AO", "pt-PT", "pt");
        check_default(&services, "pt", "pt-BR", "pt");
        check_default(&services, "zh-HK", "zh-TW", "zh");
        check_default(&services, "zh-MO", "zh-TW", "zh");
        check_default(&services, "zh-SG", "zh-CN", "zh");
        check_default(&services, "zh", "zh-CN", "zh");
        check_default(&services, "en-CA", "en-GB", "en");
        check_default(&services, "en-AU", "en-GB", "en");
        check_default(&services, "en-NZ", "en-GB", "en");
        check_default(&services, "en-ZA", "en-GB", "en");
        check_default(&services, "en-LR", "en-US", "en");
        check_default(&services, "en-PH", "en-US", "en");
        check_default(&services, "iw", "he", "he");
        check_default(&services, "tl", "fil", "fil");
    }

    /// `GetAppLocale_PlatformHasDefaultLocalePtBr`.
    #[test]
    fn get_app_locale_platform_has_default_locale_pt_br() {
        let services = FakeServices::glib();
        services.set_up_locales(DEFAULT_LOCALES_ON_DISK);
        check_default(&services, "pt", "pt-BR", "pt");
    }

    /// `GetAppLocale_NoPlatformHasDefaultLocale` has no body on the GLib build,
    /// where the platform has a default locale. It is not ported as a test.
    /// `GetAppLocale_SupportsLocalePreference` runs in ChromeOS mode, where the
    /// preference is parsed, which is the path that its expectations check.
    #[test]
    fn get_app_locale_supports_locale_preference() {
        let services = FakeServices::chromeos();
        services.set_up_locales(DEFAULT_LOCALES_ON_DISK);
        services.set_default_locale_for_test(&services.known("en-US"));
        services.set_icu_locale_for_test(&services.known("en-US"));

        assert_eq!(services.app_locale("fr"), "fr");
        assert_eq!(services.icu_locale().language_subtag(), "fr");
        assert_eq!(services.app_locale("fr-CA"), "fr");
        assert_eq!(services.icu_locale().language_subtag(), "fr");

        services.set_icu_locale_for_test(&services.known("en-US"));
        // Aliases iw, no and tl are mapped to he, nb and fil.
        assert_eq!(services.app_locale("iw"), "he");
        assert_eq!(services.icu_locale().language_subtag(), "he");
        assert_eq!(services.app_locale("no"), "nb");
        assert_eq!(services.icu_locale().language_subtag(), "nb");
        assert_eq!(services.app_locale("tl"), "fil");
        assert_eq!(services.icu_locale().language_subtag(), "fil");
        // es-419 and es-XX (where XX is not Spain) are es-419.
        assert_eq!(services.app_locale("es-419"), "es-419");
        assert_eq!(services.icu_locale().language_subtag(), "es");
        assert_eq!(services.app_locale("es-ES"), "es");
        assert_eq!(services.icu_locale().language_subtag(), "es");
        assert_eq!(services.app_locale("es-AR"), "es-419");
        assert_eq!(services.icu_locale().language_subtag(), "es");

        services.set_icu_locale_for_test(&services.known("es-AR"));
        assert_eq!(services.app_locale("es"), "es");
        assert_eq!(services.icu_locale().language_subtag(), "es");

        services.set_icu_locale_for_test(&services.known("zh-HK"));
        assert_eq!(services.app_locale("zh-CN"), "zh-CN");
        assert_eq!(services.icu_locale().language_subtag(), "zh");

        services.set_icu_locale_for_test(&services.known("he"));
        assert_eq!(services.app_locale("en"), "en-US");
        assert_eq!(services.icu_locale().language_subtag(), "en");

        // Without the ICU locale being set, it stays as it was.
        services.set_icu_locale_for_test(&services.known("he"));
        assert_eq!(services.app_locale_without_icu("en"), "en-US");
        assert_eq!(services.icu_locale().language_subtag(), "he");

        services.set_icu_locale_for_test(&services.known("de"));
        assert_eq!(services.app_locale_without_icu("xx"), "en-US");
        assert_eq!(services.icu_locale().language_subtag(), "de");

        services.set_icu_locale_for_test(&services.known("de"));
        assert_eq!(services.app_locale_without_icu("fr"), "fr");
        assert_eq!(services.icu_locale().language_subtag(), "de");

        services.set_icu_locale_for_test(&services.known("de"));
        assert_eq!(services.app_locale_without_icu("en"), "en-US");
        assert_eq!(services.icu_locale().language_subtag(), "de");

        services.set_icu_locale_for_test(&services.known("de"));
        assert_eq!(services.app_locale("en-US"), "en-US");
        assert_eq!(services.icu_locale().language_subtag(), "en");
    }

    /// `GetAppLocale_NoSupportsLocalePreference`, on the GLib build.
    #[test]
    fn get_app_locale_no_supports_locale_preference() {
        let services = FakeServices::glib();
        services.set_default_locale_for_test(&services.known("en-US"));
        services.set_up_locales(DEFAULT_LOCALES_ON_DISK);
        services.set_icu_locale_for_test(&services.known("de"));
        assert_eq!(services.app_locale_without_icu(""), "en-US");
        assert_eq!(services.icu_locale().language_subtag(), "de");

        services.set_icu_locale_for_test(&services.known("de"));
        assert_eq!(services.app_locale(""), "en-US");
        assert_eq!(services.icu_locale().language_subtag(), "en");
    }

    /// `GetAppLocale_NoSupportsLocalePreference_Nb`.
    #[test]
    fn get_app_locale_no_supports_locale_preference_nb() {
        let services = FakeServices::glib();
        services.set_up_locales(DEFAULT_LOCALES_ON_DISK);
        services.set_default_locale_for_test(&services.known("no"));
        assert_eq!(services.app_locale(""), "nb");
    }

    /// `GetDisplayNameForLocaleWithLanguageSubtagOnly`.
    #[test]
    fn get_display_name_for_locale_with_language_subtag_only() {
        let services = FakeServices::glib();
        let test_display_name = |locale: &str, display_locale: &str| -> String16 {
            let (Some(locale_tag), Some(display_tag)) = (
                services.language_tag_from_string(locale),
                services.language_tag_from_string(display_locale),
            ) else {
                return String16::new();
            };
            get_display_name_for_locale_tags(
                &services,
                &locale_tag.with_language_subtag_only(),
                &display_tag,
                false,
                false,
            )
        };

        assert_eq!(test_display_name("en-US", "en"), utf16("English"));
        assert_eq!(test_display_name("en-GB", "en"), utf16("English"));
        assert_eq!(test_display_name("en-AU", "en"), utf16("English"));
        assert_eq!(test_display_name("en", "en"), utf16("English"));
        assert_eq!(test_display_name("es-419", "en"), utf16("Spanish"));
        assert_eq!(test_display_name("zh-CH", "en"), utf16("Chinese"));
        assert_eq!(test_display_name("zh-TW", "en"), utf16("Chinese"));
    }

    /// `GetDisplayNameForLocale`. The part that uses `base::i18n::ToUpper` and
    /// `ToLower` is in `to_upper_and_to_lower_work_with_embedded_nul`.
    #[test]
    fn get_display_name_for_locale_test() {
        let services = FakeServices::glib();
        // zh-CN and zh-TW are Chinese (Simplified) and (Traditional).
        let result = utf16_to_utf8(&get_display_name_for_locale(
            &services, "zh-CN", "en", false, false,
        ));
        assert!(result.starts_with("Chinese") && result["Chinese".len()..].contains("Simplified"));

        let result = utf16_to_utf8(&get_display_name_for_locale(
            &services, "zh-TW", "en", false, false,
        ));
        assert!(result.starts_with("Chinese") && result["Chinese".len()..].contains("Traditional"));

        // tl and fil are not the same tag, but they have the same name.
        let result = get_display_name_for_locale(&services, "tl", "en", false, false);
        assert_eq!(
            get_display_name_for_locale(&services, "fil", "en", false, false),
            result
        );

        assert_eq!(
            get_display_name_for_locale(&services, "pt-BR", "en", false, false),
            utf16("Portuguese (Brazil)")
        );
        assert_eq!(
            get_display_name_for_locale(&services, "es-419", "en", false, false),
            utf16("Spanish (Latin America)")
        );
        assert_eq!(
            get_display_name_for_locale(&services, "mo-MD", "en", false, false),
            get_display_name_for_locale(&services, "ro-MD", "en", false, false)
        );
        assert_eq!(
            get_display_name_for_country(&services, "BR", &services.known("en")),
            utf16("Brazil")
        );
        assert_eq!(
            get_display_name_for_locale(&services, "xx-XX", "en", false, false),
            utf16("xx (XX)")
        );

        // The names in en-GB are the same.
        assert_eq!(
            get_display_name_for_locale(&services, "en", "en-GB", false, false),
            utf16("English")
        );
        assert_eq!(
            get_display_name_for_locale(&services, "es-419", "en-GB", false, false),
            utf16("Spanish (Latin America)")
        );

        // Directional marks around the parentheses, in a right-to-left UI.
        services.set_icu_locale_for_test(&services.known("he"));
        check_ui_display_name_for_locale(&services, "en-US", "en", false);
        check_ui_display_name_for_locale(&services, "en-US", "he", true);
    }

    /// `MAYBE_GetDisplayNameForCountry`.
    #[test]
    fn get_display_name_for_country_test() {
        let services = FakeServices::glib();
        let en = services.known("en");
        assert_eq!(
            get_display_name_for_country(&services, "BR", &en),
            utf16("Brazil")
        );
        assert_eq!(
            get_display_name_for_country(&services, "419", &en),
            utf16("Latin America")
        );
        assert_eq!(
            get_display_name_for_country(&services, "XX", &en),
            utf16("XX")
        );
    }

    /// `GetUserFacingUILocaleList`.
    #[test]
    fn get_user_facing_ui_locale_list_test() {
        let services = FakeServices::glib();
        let locales = get_user_facing_ui_locale_list(&services);
        let has = |tag: &str| locales.iter().any(|locale| locale == tag);

        // Common locales that should be available on all platforms.
        assert!(has("en") || has("en-US"));
        assert!(has("en-GB"));
        assert!(has("es") || has("es-ES"));
        assert!(has("fr") || has("fr-FR"));
        assert!(has("zh-CN"));
        assert!(has("zh-TW"));

        // Locales that have valid fallbacks.
        assert!(has("en-CA"));
        assert!(has("es-AR"));
        assert!(has("fr-CA"));

        // Chinese, Chinese (Hong Kong), Norwegian, English (Germany) and
        // Esperanto are not included.
        assert!(!has("zh"));
        assert!(!has("zh-HK"));
        assert!(!has("no"));
        assert!(!has("en-DE"));
        assert!(!has("eo"));
        assert!(!is_user_facing_ui_locale(&services, &services.known("und")));
        let eo = services.language_tag_from_string("eo");
        assert!(eo.is_some());
        if let Some(eo) = eo {
            assert!(!is_user_facing_ui_locale(&services, &eo));
        }
        assert!(is_user_facing_ui_locale(
            &services,
            &services.known("en-GB")
        ));
    }

    /// `IsAcceptLanguageDisplayable`.
    #[test]
    fn is_accept_language_displayable_test() {
        let services = FakeServices::glib();
        assert!(is_accept_language_displayable(
            &services,
            &services.known("en"),
            &services.known("es-419")
        ));
        assert!(is_accept_language_displayable(
            &services,
            &services.known("en"),
            &services.known("en-GB")
        ));
        assert!(is_accept_language_displayable(
            &services,
            &services.known("es"),
            &services.known("fil")
        ));
        assert!(is_accept_language_displayable(
            &services,
            &services.known("de"),
            &services.known("zu")
        ));
        // "iw" is parsed as "he".
        let iw = services.language_tag_from_string("iw");
        assert!(iw.is_some());
        if let Some(iw) = iw {
            assert!(is_accept_language_displayable(
                &services,
                &services.known("es"),
                &iw
            ));
        }
    }

    /// `KeepAcceptedLanguages`.
    #[test]
    fn keep_accepted_languages_test() {
        let services = FakeServices::glib();
        let en = services.known("en");
        let es = services.known("es");
        let fr = services.known("fr");
        let he = services.known("he");

        // All valid languages.
        assert_eq!(
            keep_accepted_languages(&services, &tag_list(&services, "en,es,fr")),
            vec![en.clone(), es.clone(), fr.clone()]
        );
        // iw is parsed as he.
        assert_eq!(
            keep_accepted_languages(&services, &tag_list(&services, "en,es,iw")),
            vec![en.clone(), es.clone(), he.clone()]
        );
        // All invalid languages except iw.
        assert_eq!(
            keep_accepted_languages(&services, &tag_list(&services, "iw,ch_ZN")),
            vec![he.clone()]
        );
        // Empty input.
        assert!(keep_accepted_languages(&services, &[]).is_empty());
        // The order of the languages is kept.
        assert_eq!(
            keep_accepted_languages(&services, &tag_list(&services, "en,aa,es,iw,fr,xx")),
            vec![en, es, he, fr]
        );
    }

    /// `ScopedApplicationLocale`: the ICU locale is set while the guard lives,
    /// and restored after it.
    #[test]
    fn scoped_application_locale() {
        let services = FakeServices::glib();
        let original = services.icu_locale();

        {
            let _zh = ScopedApplicationLocale::new(&services, &services.known("zh-CN"));
            assert_eq!(services.icu_locale(), services.known("zh-CN"));

            {
                let _ar = ScopedApplicationLocale::new(&services, &services.known("ar"));
                assert_eq!(services.icu_locale(), services.known("ar"));
            }

            assert_eq!(services.icu_locale(), services.known("zh-CN"));
        }

        assert_eq!(services.icu_locale(), original);
    }

    /// `base::i18n::ToUpper` and `base::i18n::ToLower`. They are the ICU case
    /// mapping of `base/i18n/case_conversion.cc`, which no slice has. The fake
    /// maps each character with the Rust case mapping. A code unit that is not
    /// a character is kept as it is, so an embedded NUL keeps the length.
    trait CaseConversion {
        fn to_upper(&self, text: &[u16]) -> String16;
        fn to_lower(&self, text: &[u16]) -> String16;
    }

    impl CaseConversion for FakeServices {
        fn to_upper(&self, text: &[u16]) -> String16 {
            map_case(text, true)
        }

        fn to_lower(&self, text: &[u16]) -> String16 {
            map_case(text, false)
        }
    }

    fn map_case(text: &[u16], upper: bool) -> String16 {
        let mut out = String16::new();
        for unit in char::decode_utf16(text.iter().copied()) {
            match unit {
                Ok(c) => {
                    let mapped: Vec<char> = if upper {
                        c.to_uppercase().collect()
                    } else {
                        c.to_lowercase().collect()
                    };
                    for m in mapped {
                        let mut buf = [0u16; 2];
                        out.extend_from_slice(m.encode_utf16(&mut buf));
                    }
                }
                Err(error) => out.push(error.unpaired_surrogate()),
            }
        }
        out
    }

    /// `base::FormatNumber` and `base::FormatDouble`: the numbers of the test
    /// locales, formatted with the default ICU locale. ICU is in no slice. The
    /// separators are those of `en` and `de`, and an unknown language uses `en`.
    fn number_separators(tag: &FakeTag) -> (char, char) {
        match tag.language_subtag() {
            "de" => ('.', ','),
            _ => (',', '.'),
        }
    }

    fn group_digits(digits: &str, group: char) -> String {
        let len = digits.len();
        let mut out = String::new();
        for (i, c) in digits.chars().enumerate() {
            if i > 0 && (len - i).is_multiple_of(3) {
                out.push(group);
            }
            out.push(c);
        }
        out
    }

    impl FakeServices {
        /// `base::FormatNumber`.
        fn format_number(&self, value: i64) -> String16 {
            let (group, _) = number_separators(&self.icu_locale());
            let sign = if value < 0 { "-" } else { "" };
            let digits = group_digits(&value.unsigned_abs().to_string(), group);
            utf16(&format!("{sign}{digits}"))
        }

        /// `base::FormatDouble`: `fractional_digits` digits after the point.
        fn format_double(&self, value: f64, fractional_digits: usize) -> String16 {
            let (group, decimal) = number_separators(&self.icu_locale());
            let sign = if value < 0.0 { "-" } else { "" };
            let text = format!("{:.*}", fractional_digits, value.abs());
            let (int_part, frac_part) = match text.split_once('.') {
                Some((int_part, frac_part)) => (int_part, Some(frac_part)),
                None => (text.as_str(), None),
            };
            let mut out = format!("{sign}{}", group_digits(int_part, group));
            if let Some(frac_part) = frac_part {
                out.push(decimal);
                out.push_str(frac_part);
            }
            utf16(&out)
        }

        /// `icu::ListFormatter::format` with the default ICU locale. The middle
        /// and last separators of each locale are the ICU list patterns.
        fn format_list(&self, items: &[String16]) -> String16 {
            let (middle, last) = list_separators(&self.icu_locale());
            let mut out = String16::new();
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    let separator = if i + 1 == items.len() { last } else { middle };
                    out.extend(utf16(separator));
                }
                out.extend_from_slice(item);
            }
            out
        }
    }

    /// The list patterns of the test locales: the separator between two items,
    /// and the separator before the last item.
    fn list_separators(tag: &FakeTag) -> (&'static str, &'static str) {
        match tag.language_subtag() {
            "fr" => (", ", " et "),
            "es" => (", ", " y "),
            "ja" => ("、", "、"),
            "th" => (" ", " และ"),
            "ar" => (" و", " و"),
            _ => (", ", ", and "),
        }
    }

    /// The part of `GetDisplayNameForLocale` that uses `ToUpper` and `ToLower`
    /// on embedded NULs.
    #[test]
    fn to_upper_and_to_lower_work_with_embedded_nul() {
        let services = FakeServices::glib();
        let with_null: String16 = vec![0, u16::from(b'a'), 0, u16::from(b'b')];

        let upper_with_null = services.to_upper(&with_null);
        assert_eq!(upper_with_null.len(), with_null.len());
        assert_eq!(
            upper_with_null,
            vec![0, u16::from(b'A'), 0, u16::from(b'B')]
        );

        let lower_with_null = services.to_lower(&upper_with_null);
        assert_eq!(lower_with_null.len(), upper_with_null.len());
        assert_eq!(
            lower_with_null,
            vec![0, u16::from(b'a'), 0, u16::from(b'b')]
        );
    }

    /// `ScopedApplicationLocaleFormatsNumbers`: the scoped locale is the one
    /// that the number formatting reads.
    #[test]
    fn scoped_application_locale_formats_numbers() {
        let services = FakeServices::glib();

        {
            let _en = ScopedApplicationLocale::new(&services, &services.known("en-US"));
            assert_eq!(services.format_number(1234567), utf16("1,234,567"));
            assert_eq!(services.format_double(1234.5, 1), utf16("1,234.5"));
        }

        {
            let _de = ScopedApplicationLocale::new(&services, &services.known("de"));
            assert_eq!(services.format_number(1234567), utf16("1.234.567"));
            assert_eq!(services.format_double(1234.5, 1), utf16("1.234,5"));
        }
    }

    /// `ScopedApplicationLocaleFormatsLists`: the whole list pattern of the
    /// scoped locale is used, not only the word "and".
    #[test]
    fn scoped_application_locale_formats_lists() {
        let services = FakeServices::glib();
        let items = [utf16("A"), utf16("B"), utf16("C")];
        let cases = [
            ("en-US", "A, B, and C"),
            ("fr", "A, B et C"),
            ("es", "A, B y C"),
            // Ideographic comma and no conjunction.
            ("ja", "A、B、C"),
            // No separating symbol at all, only spaces and the conjunction "และ".
            ("th", "A B และC"),
            // No separating symbol at all, only the conjunction "و".
            ("ar", "A وB وC"),
        ];

        for (locale, expected) in cases {
            let _scoped = ScopedApplicationLocale::new(&services, &services.known(locale));
            assert_eq!(services.format_list(&items), utf16(expected), "{locale}");
        }
    }
}
