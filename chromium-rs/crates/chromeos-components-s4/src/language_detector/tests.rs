// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `language_detector`. The replies of the text classifier are
//! synchronous here, so each test reads the result right after the call.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_mojom::chromeos::services::machine_learning::public::mojom::text_classifier::{
    CodepointSpan, REMOVED_TextSuggestSelectionRequest, TextAnnotation, TextAnnotationRequest,
    TextClassifier, TextLanguage,
};

use super::{LanguageDetector, LanguageTag, LanguageTagParser};

/// Returns the tag of every locale, as `base::i18n::GetKnownLanguageTag` does
/// for the locales of these tests.
struct FakeTagParser;

impl LanguageTagParser for FakeTagParser {
    fn get_language_tag_from_string(&self, locale: &str) -> Option<LanguageTag> {
        Some(LanguageTag::new(locale))
    }
}

/// A classifier that answers with the results that were registered for the
/// text. Any other text is "en" with confidence 1.
#[derive(Default)]
struct FakeTextClassifier {
    detection_results: RefCell<BTreeMap<String, TextLanguage>>,
}

impl FakeTextClassifier {
    fn register_detection_result(&self, text: &str, language: TextLanguage) {
        self.detection_results
            .borrow_mut()
            .insert(text.to_string(), language);
    }
}

fn default_language() -> TextLanguage {
    TextLanguage {
        locale: "en".to_string(),
        confidence: 1.0,
    }
}

fn text_language(locale: &str, confidence: f32) -> TextLanguage {
    TextLanguage {
        locale: locale.to_string(),
        confidence,
    }
}

impl TextClassifier for FakeTextClassifier {
    fn annotate(
        &self,
        _request: TextAnnotationRequest,
        _callback: Box<dyn FnOnce(Vec<TextAnnotation>)>,
    ) {
        // Like the C++ fake, this never replies.
    }

    fn find_languages(&self, text: String, callback: Box<dyn FnOnce(Vec<TextLanguage>)>) {
        let language = self
            .detection_results
            .borrow()
            .get(&text)
            .cloned()
            .unwrap_or_else(default_language);
        callback(vec![language]);
    }

    fn removed_1(
        &self,
        _request: REMOVED_TextSuggestSelectionRequest,
        _callback: Box<dyn FnOnce(CodepointSpan)>,
    ) {
        // Like the C++ fake, this never replies.
    }
}

struct Fixture {
    text_classifier: Rc<FakeTextClassifier>,
    detector: Rc<LanguageDetector>,
}

impl Fixture {
    fn new() -> Self {
        let text_classifier = Rc::new(FakeTextClassifier::default());
        let shared: Rc<dyn TextClassifier> = text_classifier.clone();
        let detector = Rc::new(LanguageDetector::new(shared, Rc::new(FakeTagParser)));
        Fixture {
            text_classifier,
            detector,
        }
    }

    fn detect_language(&self, surrounding_text: &str, selected_text: &str) -> Option<LanguageTag> {
        let result: Rc<RefCell<Option<Option<LanguageTag>>>> = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&result);
        self.detector.detect_language(
            surrounding_text,
            selected_text,
            Box::new(move |locale| {
                *sink.borrow_mut() = Some(locale);
            }),
        );
        let taken = result.borrow_mut().take();
        taken.flatten()
    }
}

#[test]
fn detect_language() {
    let f = Fixture::new();
    let selected_text = "entrada de prueba";
    let surrounding_text = "otros textos entrada de prueba otros textos";
    f.text_classifier
        .register_detection_result(selected_text, text_language("es", 0.95));
    f.text_classifier
        .register_detection_result(surrounding_text, text_language("es", 1.0));

    let detected_locale = f.detect_language(surrounding_text, selected_text);
    assert_eq!(detected_locale, Some(LanguageTag::new("es")));
}

#[test]
fn detect_language_should_prefer_selected_texts() {
    let f = Fixture::new();
    let selected_text = "entrada de prueba";
    let surrounding_text = "周围的文字 entrada de prueba 周围的文字";
    f.text_classifier
        .register_detection_result(selected_text, text_language("es", 0.95));
    f.text_classifier
        .register_detection_result(surrounding_text, text_language("zh", 0.98));

    let detected_locale = f.detect_language(surrounding_text, selected_text);
    // Should prefer selected texts for the detected locale.
    assert_eq!(detected_locale, Some(LanguageTag::new("es")));
}

#[test]
fn detect_language_fallback_to_surrounding_texts() {
    let f = Fixture::new();
    let selected_text = "immagini";
    let surrounding_text =
        "Cerca informazioni in tutto il mondo come pagine web, immagini, video, ecc.";
    f.text_classifier
        .register_detection_result(selected_text, text_language("la", 0.6));
    f.text_classifier
        .register_detection_result(surrounding_text, text_language("it", 0.98));

    let detected_locale = f.detect_language(surrounding_text, selected_text);
    // Should fallback to surrounding texts result since the confidence level for
    // the detected result of selected texts is too low.
    assert_eq!(detected_locale, Some(LanguageTag::new("it")));
}

#[test]
fn detect_language_low_confidence() {
    let f = Fixture::new();
    let selected_text = "video";
    let surrounding_text = "web, immagini, video, ecc";
    f.text_classifier
        .register_detection_result(selected_text, text_language("es", 0.4));
    f.text_classifier
        .register_detection_result(surrounding_text, text_language("it", 0.4));

    let detected_locale = f.detect_language(surrounding_text, selected_text);
    // Should return empty result since the confidence level is too low.
    assert!(detected_locale.is_none());
}

/// The confidence is a float that the C++ compares as a double, so a float
/// of 0.9 is not above the threshold 0.9.
#[test]
fn detect_language_confidence_equal_to_threshold_is_rejected() {
    let f = Fixture::new();
    let selected_text = "uno";
    let surrounding_text = "uno dos tres";
    f.text_classifier
        .register_detection_result(selected_text, text_language("es", 0.9));
    f.text_classifier
        .register_detection_result(surrounding_text, text_language("it", 0.9));

    assert!(f.detect_language(surrounding_text, selected_text).is_none());
}

#[test]
fn language_tag_with_language_subtag_only() {
    assert_eq!(
        LanguageTag::new("en-US").with_language_subtag_only(),
        LanguageTag::new("en")
    );
    assert_eq!(
        LanguageTag::new("es").with_language_subtag_only(),
        LanguageTag::new("es")
    );
}
