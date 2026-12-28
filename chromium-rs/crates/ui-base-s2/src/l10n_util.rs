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
        let Some(value) = env::var_os(var_name) else {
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

    use super::*;

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct FakeTag(String);

    impl LanguageTag for FakeTag {
        fn tag_string(&self) -> &str {
            &self.0
        }
        fn language_subtag(&self) -> &str {
            self.0.split('-').next().unwrap_or_default()
        }
    }

    /// Services with fixed data, so that the tests do not depend on ICU or on
    /// the environment. The candidate locales are not read (ChromeOS mode).
    #[derive(Default)]
    struct FakeServices {
        default_icu_locale: RefCell<Option<FakeTag>>,
    }

    /// The locales with resource data.
    const RESOURCE_LOCALES: &[&str] =
        &["en-US", "de", "fr", "zh-Hant", "zh-Hans", "es", "no", "nb"];
    /// The accept-language list.
    const ACCEPT_LOCALES: &[&str] = &["en-US", "en-GB", "zh-CN", "zh-TW", "de", "fr", "no", "eo"];
    /// The display names that ICU has, in English.
    const DISPLAY_NAMES: &[(&str, &str)] = &[
        ("en-US", "English (United States)"),
        ("en", "English"),
        ("en-GB", "English (United Kingdom)"),
        ("de", "German"),
        ("zh-Hant", "Chinese (Traditional)"),
        ("zh-Hans", "Chinese (Simplified)"),
        ("nb", "Norwegian Bokmål"),
    ];

    fn is_valid_tag(tag: &str) -> bool {
        let mut parts = tag.split('-');
        let language = parts.next().unwrap_or_default();
        (2..=3).contains(&language.len())
            && language.bytes().all(|b| b.is_ascii_alphabetic())
            && parts.all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric()))
    }

    impl L10nServices for FakeServices {
        type Tag = FakeTag;

        fn language_tag_from_string(&self, tag: &str) -> Option<FakeTag> {
            is_valid_tag(tag).then(|| FakeTag(tag.to_string()))
        }

        fn known_language_tag(&self, tag: &str) -> FakeTag {
            FakeTag(tag.to_string())
        }

        fn locale_data_pak_exists(&self, locale: &FakeTag) -> bool {
            RESOURCE_LOCALES.contains(&locale.tag_string())
        }

        fn platform_match(&self, locale: &FakeTag) -> Option<FakeTag> {
            // Exact matches first, then the first locale with the same language.
            RESOURCE_LOCALES
                .iter()
                .find(|candidate| **candidate == locale.tag_string())
                .or_else(|| {
                    RESOURCE_LOCALES.iter().find(|candidate| {
                        candidate.split('-').next() == Some(locale.language_subtag())
                    })
                })
                .map(|candidate| FakeTag(candidate.to_string()))
        }

        fn platform_has_exact_match(&self, locale: &FakeTag) -> bool {
            RESOURCE_LOCALES.contains(&locale.tag_string())
        }

        fn accept_language_match(&self, locale: &FakeTag) -> Option<FakeTag> {
            ACCEPT_LOCALES
                .contains(&locale.tag_string())
                .then(|| locale.clone())
        }

        fn accept_language_tags(&self) -> Vec<FakeTag> {
            ACCEPT_LOCALES
                .iter()
                .map(|tag| FakeTag(tag.to_string()))
                .collect()
        }

        fn platform_language_tags(&self) -> &[FakeTag] {
            &[]
        }

        fn icu_display_name(&self, locale: &FakeTag, _display_locale: &FakeTag) -> String16 {
            // ICU returns the tag itself when it has no translation.
            let name = DISPLAY_NAMES
                .iter()
                .find(|(tag, _)| *tag == locale.tag_string())
                .map_or(locale.tag_string(), |(_, name)| name);
            name.encode_utf16().collect()
        }

        fn icu_display_country(&self, country: &FakeTag, _display_locale: &FakeTag) -> String16 {
            let name = match country.tag_string() {
                "und-BR" => "Brazil",
                "und-XX" => "XX",
                _ => "",
            };
            name.encode_utf16().collect()
        }

        fn set_default_icu_locale(&self, locale: &FakeTag) {
            *self.default_icu_locale.borrow_mut() = Some(locale.clone());
        }

        fn is_rtl(&self) -> bool {
            false
        }

        fn adjust_string_for_locale_direction(&self, _string: &mut String16) {}

        fn sort_strings_16(&self, _locale: &str, strings: &mut [String16]) {
            strings.sort();
        }

        fn is_chromeos(&self) -> bool {
            true
        }
    }

    fn utf16(text: &str) -> String16 {
        text.encode_utf16().collect()
    }

    #[test]
    fn check_and_resolve_locale_uses_exact_then_language_match() {
        let services = FakeServices::default();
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
        let services = FakeServices::default();
        // No candidates are read in ChromeOS mode, so the fallback is en-US.
        assert_eq!(get_application_locale(&services, "", false), "en-US");
        assert_eq!(get_application_locale(&services, "fr-CA", false), "fr");
        // An unsupported preference falls back as well.
        assert_eq!(get_application_locale(&services, "it", false), "en-US");
        assert_eq!(get_application_locale(&services, "", false), "en-US");
    }

    #[test]
    fn application_locale_sets_default_icu_locale() {
        let services = FakeServices::default();
        assert_eq!(get_application_locale(&services, "de", true), "de");
        assert_eq!(
            *services.default_icu_locale.borrow(),
            Some(FakeTag("de".to_string()))
        );
    }

    #[test]
    fn display_name_for_locale_maps_chinese_and_falls_back_to_english() {
        let services = FakeServices::default();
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
        let services = FakeServices::default();
        assert!(get_display_name_for_locale(&services, "not a tag", "en", false, false).is_empty());
        assert!(get_display_name_for_locale(&services, "en", "not a tag", false, false).is_empty());
    }

    #[test]
    fn display_name_for_country_rules() {
        let services = FakeServices::default();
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
        let services = FakeServices::default();
        let en = services.known_language_tag("en");
        assert_eq!(get_display_name_for_country(&services, "", &en), utf16(""));
    }

    #[test]
    fn user_facing_ui_locales_skip_chinese_and_norwegian_without_data() {
        let services = FakeServices::default();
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
        let services = FakeServices::default();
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
        let services = FakeServices::default();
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
        let services = FakeServices::default();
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
        let services = FakeServices::default();
        let mut strings = vec![utf16("b"), utf16("a")];
        sort_strings_16(&services, "en", &mut strings);
        assert_eq!(strings, vec![utf16("a"), utf16("b")]);
    }
}
