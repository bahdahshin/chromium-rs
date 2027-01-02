// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/web_applications/model/localized_text.{h,cc}`.
//!
//! `std::u16string` is `Vec<u16>` here, because a manifest string may hold
//! unpaired surrogates, which a `String` cannot.

use chromium_base::value::{Dict, Value};
use third_party_blink_s1::manifest_types::TextDirection;
use third_party_blink_s6::manifest_util::text_direction_to_string;

/// `LocalizedText`: a string of a manifest, with the language and the text
/// direction it has, if any.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocalizedText {
    value: Vec<u16>,
    lang: Option<Vec<u16>>,
    dir: Option<TextDirection>,
}

impl LocalizedText {
    /// `LocalizedText(value, lang, dir)`. `value` must not be empty: use
    /// [`LocalizedText::default`] for an empty text.
    ///
    /// # Panics
    ///
    /// Panics if `value` is empty (`CHECK`).
    pub fn new(value: Vec<u16>, lang: Option<Vec<u16>>, dir: Option<TextDirection>) -> Self {
        assert!(
            !value.is_empty(),
            "the value of a LocalizedText must not be empty"
        );
        Self { value, lang, dir }
    }

    /// `operator=(T&& value)`: the value, with no language or direction.
    pub fn set_value(&mut self, value: Vec<u16>) {
        self.value = value;
        self.lang = None;
        self.dir = None;
    }

    /// `operator==(std::u16string_view)`: whether the value is `other`.
    pub fn value_equals(&self, other: &[u16]) -> bool {
        self.value == other
    }

    /// `empty()`: true if the value is empty and the optional fields are not
    /// set.
    ///
    /// # Panics
    ///
    /// Panics if the language or the direction is set and the value is empty
    /// (`CHECK`).
    pub fn empty(&self) -> bool {
        if self.lang.is_some() || self.dir.is_some() {
            assert!(
                !self.value.is_empty(),
                "LocalizedText missing a value when lang or dir is populated"
            );
        }
        self.value.is_empty()
    }

    /// `AsDebugValue()`: the fields as a dictionary.
    pub fn as_debug_value(&self) -> Value {
        let mut dict = Dict::new();
        dict.insert(
            "value".to_owned(),
            Value::String(String::from_utf16_lossy(&self.value)),
        );
        if let Some(lang) = &self.lang {
            dict.insert(
                "lang".to_owned(),
                Value::String(String::from_utf16_lossy(lang)),
            );
        }
        if let Some(dir) = self.dir {
            dict.insert(
                "dir".to_owned(),
                Value::String(text_direction_to_string(dir).to_owned()),
            );
        }
        Value::Dict(dict)
    }

    /// `value()`.
    pub fn value(&self) -> &[u16] {
        &self.value
    }

    /// `lang()`.
    pub fn lang(&self) -> Option<&[u16]> {
        self.lang.as_deref()
    }

    /// `dir()`.
    pub fn dir(&self) -> Option<TextDirection> {
        self.dir
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn default_is_empty() {
        let text = LocalizedText::default();
        assert!(text.empty());
        assert_eq!(text.lang(), None);
        assert_eq!(text.dir(), None);
    }

    #[test]
    fn debug_value_has_the_set_fields() {
        let text = LocalizedText::new(utf16("Hello"), Some(utf16("en")), Some(TextDirection::Rtl));
        assert!(!text.empty());
        assert!(text.value_equals(&utf16("Hello")));
        let Value::Dict(dict) = text.as_debug_value() else {
            panic!("the debug value is a dictionary");
        };
        assert_eq!(dict.get("value"), Some(&Value::String("Hello".to_owned())));
        assert_eq!(dict.get("lang"), Some(&Value::String("en".to_owned())));
        assert_eq!(dict.get("dir"), Some(&Value::String("rtl".to_owned())));
    }

    #[test]
    fn set_value_clears_language_and_direction() {
        let mut text = LocalizedText::new(utf16("a"), Some(utf16("de")), Some(TextDirection::Ltr));
        text.set_value(utf16("b"));
        assert_eq!(text.value(), utf16("b").as_slice());
        assert_eq!(text.lang(), None);
        assert_eq!(text.dir(), None);
    }

    #[test]
    fn lone_surrogate_becomes_replacement_character() {
        let text = LocalizedText::new(vec![0xd800], None, None);
        let Value::Dict(dict) = text.as_debug_value() else {
            panic!("the debug value is a dictionary");
        };
        assert_eq!(
            dict.get("value"),
            Some(&Value::String("\u{fffd}".to_owned()))
        );
    }
}
