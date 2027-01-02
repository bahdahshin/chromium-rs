// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/country_locale_filter/country_locale_filter.h` and
//! `country_locale_filter.cc`.
//!
//! `base::i18n::LanguageTag` is not ported, so the locale comparison takes the
//! [`LanguageTag`] trait: its `parse` is `base::i18n::GetLanguageTagFromString`
//! and the `PartialEq` of the implementation is the C++ `operator==`. A parse
//! that fails is `None`, which matches no locale (the C++ ignores such an
//! entry).

use chromium_base::strings::trim_ascii_whitespace;

/// `base::i18n::LanguageTag`, as this crate uses it. The implementation is
/// supplied by the caller.
pub trait LanguageTag: Clone + PartialEq {
    /// `base::i18n::GetLanguageTagFromString(entry)`. `None` if `entry` is not
    /// a valid language tag.
    fn parse(entry: &str) -> Option<Self>;
}

/// Which of the client's variations countries are matched against country lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CountryMatch {
    /// The session (latest) country, or the permanent country if the session
    /// country is unknown (e.g., before the first variations seed fetch).
    Session,
    /// Either the session or the permanent country. Note that this means that a
    /// client is blocked if either country is in the deny list.
    SessionOrPermanent,
}

/// The signals used to evaluate a client's region.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegionSignals<L> {
    /// ISO 3166-1 alpha-2 country codes, which are compared case-insensitively.
    /// Typically, these are the variations service's permanent country and
    /// latest (session) country. Either may be empty if unknown.
    pub permanent_country: String,
    pub session_country: String,
    /// Resolved application (UI) locale, e.g., "en-US".
    pub locale: L,
}

impl<L> RegionSignals<L> {
    /// `RegionSignals(permanent_country, session_country, locale)`.
    pub fn new(permanent_country: String, session_country: String, locale: L) -> Self {
        Self {
            permanent_country,
            session_country,
            locale,
        }
    }
}

/// Allow and deny lists for both country and locale.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FilterLists<'a> {
    pub enabled_countries: &'a str,
    pub disabled_countries: &'a str,
    pub enabled_locales: &'a str,
    pub disabled_locales: &'a str,
}

/// The outcome of evaluating both country and locale.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RegionFilterResult {
    pub country_allowed: bool,
    pub locale_allowed: bool,
}

impl RegionFilterResult {
    /// Returns true if both the country and locale are allowed.
    pub fn is_allowed(&self) -> bool {
        self.country_allowed && self.locale_allowed
    }
}

/// `kListSeparators`: ", \t\n'\"". Quotes are included so that lists which have
/// accidentally been quoted are still interpreted as intended.
const LIST_SEPARATORS: [char; 6] = [',', ' ', '\t', '\n', '\'', '"'];

/// `SplitList`: the non-empty, trimmed entries of `list`.
fn split_list(list: &str) -> Vec<&str> {
    list.split(|c: char| LIST_SEPARATORS.contains(&c))
        .map(trim_ascii_whitespace)
        .filter(|entry| !entry.is_empty())
        .collect()
}

/// `IsWildcard`: the list is exactly "*".
fn is_wildcard(list: &[&str]) -> bool {
    matches!(list, ["*"])
}

/// `IsAllowedByLists`: evaluates allow and deny lists, given a predicate which
/// determines whether a list entry matches the client. The deny list takes
/// precedence.
fn is_allowed_by_lists(
    enabled_list: &str,
    disabled_list: &str,
    matches: impl Fn(&str) -> bool,
) -> bool {
    if split_list(disabled_list).into_iter().any(&matches) {
        return false;
    }
    let enabled = split_list(enabled_list);
    is_wildcard(&enabled) || enabled.into_iter().any(matches)
}

/// `CountryMatches`: whether a country list entry matches `country`. Unknown
/// (empty) countries never match.
fn country_matches(entry: &str, country: &str) -> bool {
    !country.is_empty() && entry.eq_ignore_ascii_case(country)
}

/// `IsCountryAllowed`.
fn is_country_allowed(
    enabled_list: &str,
    disabled_list: &str,
    permanent_country: &str,
    session_country: &str,
    country_match: CountryMatch,
) -> bool {
    match country_match {
        CountryMatch::Session => {
            // Fall back to the permanent country only if the session country is
            // unknown.
            let country = if session_country.is_empty() {
                permanent_country
            } else {
                session_country
            };
            is_allowed_by_lists(enabled_list, disabled_list, |entry| {
                country_matches(entry, country)
            })
        }
        CountryMatch::SessionOrPermanent => {
            is_allowed_by_lists(enabled_list, disabled_list, |entry| {
                country_matches(entry, session_country) || country_matches(entry, permanent_country)
            })
        }
    }
}

/// `IsLocaleAllowed`.
fn is_locale_allowed<L: LanguageTag>(enabled_list: &str, disabled_list: &str, locale: &L) -> bool {
    is_allowed_by_lists(enabled_list, disabled_list, |entry| {
        L::parse(entry).is_some_and(|tag| tag == *locale)
    })
}

/// `Evaluate`: evaluates `signals` against `lists`, matching countries according
/// to `country_match`.
pub fn evaluate<L: LanguageTag>(
    lists: &FilterLists<'_>,
    signals: &RegionSignals<L>,
    country_match: CountryMatch,
) -> RegionFilterResult {
    RegionFilterResult {
        country_allowed: is_country_allowed(
            lists.enabled_countries,
            lists.disabled_countries,
            &signals.permanent_country,
            &signals.session_country,
            country_match,
        ),
        locale_allowed: is_locale_allowed(
            lists.enabled_locales,
            lists.disabled_locales,
            &signals.locale,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A test-only stand-in for `base::i18n::LanguageTag`. It canonicalizes
    /// the way the C++ tests expect for the tags used here: case-insensitive,
    /// "_" read as "-", two or three letter language, and "iw" as "he". It is not
    /// the ICU canonicalization.
    #[derive(Clone, Debug, PartialEq)]
    struct Tag(String);

    impl LanguageTag for Tag {
        fn parse(entry: &str) -> Option<Self> {
            let text = entry.replace('_', "-").to_ascii_lowercase();
            let mut parts = text.split('-');
            let language = parts.next()?;
            if !(2..=3).contains(&language.len())
                || !language.bytes().all(|b| b.is_ascii_lowercase())
            {
                return None;
            }
            let language = if language == "iw" { "he" } else { language };
            let mut canonical = language.to_string();
            for part in parts {
                if part.is_empty()
                    || part.len() > 8
                    || !part.bytes().all(|b| b.is_ascii_alphanumeric())
                {
                    return None;
                }
                canonical.push('-');
                canonical.push_str(&part.to_ascii_uppercase());
            }
            Some(Tag(canonical))
        }
    }

    fn tag(text: &str) -> Tag {
        Tag::parse(text).expect("valid test tag")
    }

    /// Evaluates only the country, with any locale allowed.
    fn is_country_allowed_for(
        enabled_countries: &str,
        disabled_countries: &str,
        permanent_country: &str,
        session_country: &str,
        country_match: CountryMatch,
    ) -> bool {
        let result = evaluate(
            &FilterLists {
                enabled_countries,
                disabled_countries,
                enabled_locales: "*",
                disabled_locales: "",
            },
            &RegionSignals::new(
                permanent_country.to_string(),
                session_country.to_string(),
                tag("en-US"),
            ),
            country_match,
        );
        assert!(result.locale_allowed);
        result.country_allowed
    }

    fn country(enabled: &str, disabled: &str, permanent: &str, session: &str) -> bool {
        is_country_allowed_for(
            enabled,
            disabled,
            permanent,
            session,
            CountryMatch::SessionOrPermanent,
        )
    }

    /// Evaluates only the locale, with any country allowed.
    fn is_locale_allowed_for(enabled: &str, disabled: &str, locale: &Tag) -> bool {
        let result = evaluate(
            &FilterLists {
                enabled_countries: "*",
                enabled_locales: enabled,
                disabled_locales: disabled,
                disabled_countries: "",
            },
            &RegionSignals::new("us".into(), "us".into(), locale.clone()),
            CountryMatch::SessionOrPermanent,
        );
        assert!(result.country_allowed);
        result.locale_allowed
    }

    #[test]
    fn country_in_allow_list() {
        assert!(country("us", "", "us", ""));
        assert!(country("ca,us,gb", "", "us", ""));
    }

    #[test]
    fn country_not_in_allow_list() {
        assert!(!country("us", "", "ca", ""));
        assert!(!country("", "", "us", ""));
    }

    #[test]
    fn country_matches_either_permanent_or_session() {
        assert!(country("us", "", "us", "ca"));
        assert!(country("us", "", "ca", "us"));
        assert!(!country("us", "", "ca", "gb"));
    }

    #[test]
    fn country_is_case_insensitive() {
        assert!(country("US", "", "us", ""));
        assert!(country("us", "", "US", ""));
        assert!(country("us", "", "ca", "Us"));
    }

    #[test]
    fn empty_countries_never_match() {
        assert!(!country("us", "", "", ""));
        // An empty session country must not match anything, even via odd lists.
        assert!(!country("us,,", "", "ca", ""));
    }

    #[test]
    fn country_wildcard() {
        assert!(country("*", "", "us", ""));
        assert!(country("*", "", "", ""));
        // The wildcard only applies when it is the sole entry.
        assert!(!country("*,ca", "", "us", ""));
    }

    #[test]
    fn country_deny_list_takes_precedence() {
        assert!(!country("us", "us", "us", ""));
        assert!(!country("*", "gb", "gb", ""));
        assert!(country("*", "gb", "us", ""));
        // Either country being denied blocks.
        assert!(!country("*", "gb", "us", "gb"));
        assert!(!country("us,gb", "gb", "gb", "us"));
    }

    #[test]
    fn list_separators() {
        assert!(country(" ca , us ", "", "us", ""));
        assert!(country("ca us\tgb\nau", "", "au", ""));
        assert!(country("'ca','us'", "", "us", ""));
        assert!(country("\"*\"", "", "ca", ""));
    }

    #[test]
    fn session_country_match() {
        // When the session country is known, only it is considered, for both the
        // allow and deny lists.
        let session = CountryMatch::Session;
        assert!(!is_country_allowed_for("us", "", "us", "ca", session));
        assert!(is_country_allowed_for("us", "", "ca", "us", session));
        assert!(is_country_allowed_for("*", "ca", "ca", "us", session));
        assert!(!is_country_allowed_for("*", "ca", "us", "ca", session));
        // Otherwise, the permanent country is used.
        assert!(is_country_allowed_for("us", "", "us", "", session));
        assert!(!is_country_allowed_for("us", "", "ca", "", session));
        assert!(!is_country_allowed_for("us", "", "", "", session));
    }

    #[test]
    fn locale_in_allow_list() {
        let en_us = tag("en-US");
        assert!(is_locale_allowed_for("en-US", "", &en_us));
        assert!(is_locale_allowed_for("en-GB,en-US", "", &en_us));
    }

    #[test]
    fn locale_list_canonicalization() {
        let en_us = tag("en-US");
        assert!(is_locale_allowed_for("en-us", "", &en_us));
        assert!(is_locale_allowed_for("en_US", "", &en_us));
        assert!(is_locale_allowed_for("EN_us", "", &en_us));
        // Deprecated language codes are replaced with their preferred equivalents.
        assert!(is_locale_allowed_for("iw", "", &tag("he")));
    }

    #[test]
    fn malformed_locale_entries_are_ignored() {
        let en_us = tag("en-US");
        assert!(!is_locale_allowed_for("e", "", &en_us));
        assert!(is_locale_allowed_for("e,en-US", "", &en_us));
        assert!(is_locale_allowed_for("en-US", "e", &en_us));
    }

    #[test]
    fn locale_matching_is_exact() {
        assert!(!is_locale_allowed_for("en-US", "", &tag("en-GB")));
        assert!(!is_locale_allowed_for("en", "", &tag("en-US")));
        assert!(!is_locale_allowed_for("es", "", &tag("es-419")));
    }

    #[test]
    fn locale_wildcard_and_deny_list() {
        let fr = tag("fr");
        assert!(is_locale_allowed_for("*", "", &fr));
        assert!(!is_locale_allowed_for("*", "fr", &fr));
        assert!(!is_locale_allowed_for("en-US", "en_us", &tag("en-US")));
    }

    #[test]
    fn evaluate_combines_country_and_locale() {
        let lists = FilterLists {
            enabled_countries: "us",
            disabled_countries: "",
            enabled_locales: "en-US",
            disabled_locales: "",
        };
        let mut result = evaluate(
            &lists,
            &RegionSignals::new("us".into(), String::new(), tag("en-US")),
            CountryMatch::SessionOrPermanent,
        );
        assert!(result.country_allowed);
        assert!(result.locale_allowed);
        assert!(result.is_allowed());

        result = evaluate(
            &lists,
            &RegionSignals::new("ca".into(), String::new(), tag("en-US")),
            CountryMatch::SessionOrPermanent,
        );
        assert!(!result.country_allowed);
        assert!(result.locale_allowed);
        assert!(!result.is_allowed());

        result = evaluate(
            &lists,
            &RegionSignals::new("us".into(), String::new(), tag("fr")),
            CountryMatch::SessionOrPermanent,
        );
        assert!(result.country_allowed);
        assert!(!result.locale_allowed);
        assert!(!result.is_allowed());
    }
}
