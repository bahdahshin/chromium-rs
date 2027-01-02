// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/translate/core/common/language_detection_details.h`.

use chromium_base::time::Time;
use url_s2::gurl::GURL;

/// `translate::LanguageDetectionDetails`: what language detection found on a page.
///
/// The C++ `std::string` fields can hold any bytes, so they are `Vec<u8>`.
/// `contents` is a `std::u16string`, so it is `Vec<u16>`.
#[derive(Clone, Debug, Default)]
pub struct LanguageDetectionDetails {
    /// Whether language detection has been run on the page.
    pub has_run_lang_detection: bool,
    /// The time when this was created.
    pub time: Time,
    /// The URL.
    pub url: GURL,
    /// The language detected by the content (Content-Language).
    pub content_language: Vec<u8>,
    /// The language detected by the model.
    pub model_detected_language: Vec<u8>,
    /// Whether the model detection is reliable or not.
    pub is_model_reliable: bool,
    /// Whether the notranslate is specified in head tag as a meta.
    pub has_notranslate: bool,
    /// The language written in the lang attribute of the html element.
    pub html_root_language: Vec<u8>,
    /// The adopted language.
    pub adopted_language: Vec<u8>,
    /// The contents which is used for detection.
    pub contents: Vec<u16>,
    /// The reliability score of the language detection model.
    pub model_reliability_score: f32,
    /// The model version that was used to detect the page's language.
    pub detection_model_version: Vec<u8>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_values_match_the_cpp_initializers() {
        let details = LanguageDetectionDetails::default();
        assert!(!details.has_run_lang_detection);
        assert!(!details.is_model_reliable);
        assert!(!details.has_notranslate);
        assert_eq!(details.model_reliability_score, 0.0);
        assert!(details.content_language.is_empty());
        assert!(details.contents.is_empty());
        assert!(details.detection_model_version.is_empty());
        assert!(details.time.is_null());
        assert!(!details.url.is_valid());
    }

    #[test]
    fn clone_keeps_non_utf8_bytes() {
        let details = LanguageDetectionDetails {
            content_language: vec![0xff, b'e', b'n'],
            ..Default::default()
        };
        let copy = details.clone();
        assert_eq!(copy.content_language, vec![0xff, b'e', b'n']);
    }
}
