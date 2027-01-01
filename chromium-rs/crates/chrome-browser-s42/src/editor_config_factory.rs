// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of chrome/browser/ash/input_method/editor_config_factory.{h,cc}.
//!
//! The orca mojom types (`orca::mojom::EditorConfig` and
//! `PresetTextQueryType`) are in no crate, so they are written here from
//! `chromeos/ash/services/orca/public/mojom/orca_service.mojom`. The C++
//! `base::i18n::LanguageTag` is taken as its tag string.

use chrome_browser_s13::input_methods_by_language::LanguageCategory;

/// `orca::mojom::PresetTextQueryType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PresetTextQueryType {
    #[default]
    Unknown = 0,
    Shorten = 1,
    Elaborate = 2,
    Rephrase = 3,
    Formalize = 4,
    Emojify = 5,
    Proofread = 6,
}

/// `orca::mojom::EditorConfig`. The language code is always set here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EditorConfig {
    pub allowed_query_types: Vec<PresetTextQueryType>,
    pub language_code: Option<String>,
}

fn english_config(locale_tag: &str) -> EditorConfig {
    EditorConfig {
        allowed_query_types: vec![
            PresetTextQueryType::Elaborate,
            PresetTextQueryType::Emojify,
            PresetTextQueryType::Formalize,
            PresetTextQueryType::Proofread,
            PresetTextQueryType::Rephrase,
            PresetTextQueryType::Shorten,
        ],
        language_code: Some(locale_tag.to_owned()),
    }
}

fn internationalized_config(locale_tag: &str) -> EditorConfig {
    EditorConfig {
        allowed_query_types: vec![
            PresetTextQueryType::Elaborate,
            PresetTextQueryType::Emojify,
            PresetTextQueryType::Formalize,
            PresetTextQueryType::Proofread,
            PresetTextQueryType::Rephrase,
            PresetTextQueryType::Shorten,
        ],
        language_code: Some(locale_tag.to_owned()),
    }
}

/// Builds the editor config for a language category and locale tag.
pub fn build_config_for(language: LanguageCategory, locale_tag: &str) -> EditorConfig {
    match language {
        LanguageCategory::Danish
        | LanguageCategory::Dutch
        | LanguageCategory::Finnish
        | LanguageCategory::French
        | LanguageCategory::German
        | LanguageCategory::Italian
        | LanguageCategory::Japanese
        | LanguageCategory::Norwegian
        | LanguageCategory::Portugese
        | LanguageCategory::Spanish
        | LanguageCategory::Swedish => internationalized_config(locale_tag),
        LanguageCategory::English => english_config(locale_tag),
        _ => english_config(locale_tag),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFAULT_LOCALE: &str = "en-US";

    fn all_allowed_types() -> Vec<PresetTextQueryType> {
        vec![
            PresetTextQueryType::Elaborate,
            PresetTextQueryType::Emojify,
            PresetTextQueryType::Formalize,
            PresetTextQueryType::Proofread,
            PresetTextQueryType::Rephrase,
            PresetTextQueryType::Shorten,
        ]
    }

    fn sorted(mut types: Vec<PresetTextQueryType>) -> Vec<PresetTextQueryType> {
        types.sort_by_key(|query_type| *query_type as i32);
        types
    }

    #[test]
    fn builds_correctly_for_english() {
        let config = build_config_for(LanguageCategory::English, DEFAULT_LOCALE);
        assert_eq!(config.language_code.as_deref(), Some(DEFAULT_LOCALE));
        assert_eq!(
            sorted(config.allowed_query_types),
            sorted(all_allowed_types())
        );
    }

    #[test]
    fn builds_correctly_for_french() {
        let config = build_config_for(LanguageCategory::French, "fr");
        assert_eq!(config.language_code.as_deref(), Some("fr"));
        assert_eq!(
            sorted(config.allowed_query_types),
            sorted(all_allowed_types())
        );
    }

    #[test]
    fn internationalized_cases_with_nothing_disabled() {
        let languages = [
            LanguageCategory::Danish,
            LanguageCategory::Dutch,
            LanguageCategory::Finnish,
            LanguageCategory::French,
            LanguageCategory::German,
            LanguageCategory::Italian,
            LanguageCategory::Japanese,
            LanguageCategory::Norwegian,
            LanguageCategory::Portugese,
            LanguageCategory::Spanish,
            LanguageCategory::Swedish,
        ];
        for language in languages {
            let config = build_config_for(language, DEFAULT_LOCALE);
            assert_eq!(
                sorted(config.allowed_query_types),
                sorted(all_allowed_types()),
                "{language:?}"
            );
        }
    }

    #[test]
    fn query_type_values_match_the_mojom() {
        assert_eq!(PresetTextQueryType::Unknown as i32, 0);
        assert_eq!(PresetTextQueryType::Shorten as i32, 1);
        assert_eq!(PresetTextQueryType::Elaborate as i32, 2);
        assert_eq!(PresetTextQueryType::Rephrase as i32, 3);
        assert_eq!(PresetTextQueryType::Formalize as i32, 4);
        assert_eq!(PresetTextQueryType::Emojify as i32, 5);
        assert_eq!(PresetTextQueryType::Proofread as i32, 6);
    }
}
