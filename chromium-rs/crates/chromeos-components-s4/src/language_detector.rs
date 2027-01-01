// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chromeos/components/quick_answers/utils/language_detector.h` and `.cc`.

use std::rc::Rc;

use chromium_mojom::chromeos::services::machine_learning::public::mojom::text_classifier::{
    TextClassifier, TextLanguage,
};

/// The confidence that the selected text must exceed, and the one that the
/// surrounding text must exceed.
const SELECTED_TEXT_CONFIDENCE_THRESHOLD: f64 = 0.9;
const SURROUNDING_TEXT_CONFIDENCE_THRESHOLD: f64 = 0.9;

/// `base::i18n::LanguageTag`, kept as the text of the tag.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageTag(String);

impl LanguageTag {
    /// Makes a tag from its text. The text is not checked.
    pub fn new(tag: &str) -> Self {
        LanguageTag(tag.to_string())
    }

    /// The text of the tag.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// `LanguageTag::WithLanguageSubtagOnly`: the tag without the subtags that
    /// follow the language subtag.
    pub fn with_language_subtag_only(&self) -> LanguageTag {
        let language = self.0.split('-').next().unwrap_or_default();
        LanguageTag(language.to_string())
    }
}

/// `base::i18n::GetLanguageTagFromString`. This validates the tag with ICU,
/// which is third-party code, so it is a trait here. Returns `None` if the
/// locale is not a valid tag.
pub trait LanguageTagParser {
    fn get_language_tag_from_string(&self, locale: &str) -> Option<LanguageTag>;
}

/// Utility class for language detection.
///
/// The C++ class keeps a raw pointer to the text classifier, which is owned
/// elsewhere. Here the classifier is shared. The replies arrive through
/// callbacks that hold a `Weak` reference, so a reply that arrives after the
/// detector is dropped is not passed on, as with the C++ `WeakPtr`.
pub struct LanguageDetector {
    text_classifier: Rc<dyn TextClassifier>,
    tag_parser: Rc<dyn LanguageTagParser>,
}

/// The callback of [`LanguageDetector::detect_language`].
pub type DetectLanguageCallback = Box<dyn FnOnce(Option<LanguageTag>)>;

impl LanguageDetector {
    pub fn new(
        text_classifier: Rc<dyn TextClassifier>,
        tag_parser: Rc<dyn LanguageTagParser>,
    ) -> Self {
        LanguageDetector {
            text_classifier,
            tag_parser,
        }
    }

    /// Returns the language code of `selected_text`. Falls back to the language
    /// code of `surrounding_text` if the confidence level is not high enough.
    /// Returns no value if no language can be detected.
    pub fn detect_language(
        self: &Rc<Self>,
        surrounding_text: &str,
        selected_text: &str,
        callback: DetectLanguageCallback,
    ) {
        let weak = Rc::downgrade(self);
        let surrounding_text = surrounding_text.to_string();
        self.text_classifier.find_languages(
            selected_text.to_string(),
            Box::new(move |languages| {
                if let Some(detector) = weak.upgrade() {
                    detector.find_languages_for_selected_text_callback(
                        &surrounding_text,
                        callback,
                        languages,
                    );
                }
            }),
        );
    }

    fn find_languages_for_selected_text_callback(
        self: &Rc<Self>,
        surrounding_text: &str,
        callback: DetectLanguageCallback,
        languages: Vec<TextLanguage>,
    ) {
        let locale =
            self.get_language_with_confidence(&languages, SELECTED_TEXT_CONFIDENCE_THRESHOLD);
        if locale.is_some() {
            callback(locale);
            return;
        }

        // If find language failed or the confidence level is too low, fall back
        // to find language for the surrounding text.
        let weak = Rc::downgrade(self);
        self.text_classifier.find_languages(
            surrounding_text.to_string(),
            Box::new(move |languages| {
                if let Some(detector) = weak.upgrade() {
                    detector.find_languages_for_surrounding_text_callback(callback, languages);
                }
            }),
        );
    }

    fn find_languages_for_surrounding_text_callback(
        &self,
        callback: DetectLanguageCallback,
        languages: Vec<TextLanguage>,
    ) {
        let locale =
            self.get_language_with_confidence(&languages, SURROUNDING_TEXT_CONFIDENCE_THRESHOLD);
        callback(locale);
    }

    /// The tag of the first language, if its confidence is above
    /// `confidence_threshold`.
    fn get_language_with_confidence(
        &self,
        languages: &[TextLanguage],
        confidence_threshold: f64,
    ) -> Option<LanguageTag> {
        // The languages are sorted according to the confidence score, from the
        // highest to the lowest (according to the mojom method documentation).
        let first = languages.first()?;
        // The C++ compares the float confidence as a double.
        if f64::from(first.confidence) > confidence_threshold {
            let tag = self
                .tag_parser
                .get_language_tag_from_string(&first.locale)?;
            return Some(tag.with_language_subtag_only());
        }
        None
    }
}

#[cfg(test)]
mod tests;
