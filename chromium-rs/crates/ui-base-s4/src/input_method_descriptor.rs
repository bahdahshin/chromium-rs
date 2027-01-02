// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/ime/ash/input_method_descriptor.{h,cc}`.

use ui_display_s1::extension_ime_util;
use url_s2::gurl::GURL;

/// Describes an input method (IME) that ChromeOS offers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InputMethodDescriptor {
    id: String,
    name: String,
    keyboard_layout: String,
    language_codes: Vec<String>,
    indicator: String,
    is_login_keyboard: bool,
    options_page_url: GURL,
    input_view_url: GURL,
    handwriting_language: Option<String>,
}

/// A list of input methods.
pub type InputMethodDescriptors = Vec<InputMethodDescriptor>;

impl InputMethodDescriptor {
    /// Creates a descriptor with every field given.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: &str,
        name: &str,
        indicator: &str,
        keyboard_layout: &str,
        language_codes: &[String],
        is_login_keyboard: bool,
        options_page_url: GURL,
        input_view_url: GURL,
        handwriting_language: Option<&str>,
    ) -> Self {
        InputMethodDescriptor {
            id: id.to_string(),
            name: name.to_string(),
            keyboard_layout: keyboard_layout.to_string(),
            language_codes: language_codes.to_vec(),
            indicator: indicator.to_string(),
            is_login_keyboard,
            options_page_url,
            input_view_url,
            handwriting_language: handwriting_language.map(str::to_string),
        }
    }

    /// Returns the id.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Returns the name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns the indicator, as given.
    pub fn indicator(&self) -> &str {
        &self.indicator
    }

    /// Returns the language codes.
    pub fn language_codes(&self) -> &[String] {
        &self.language_codes
    }

    /// Returns the options page URL.
    pub fn options_page_url(&self) -> &GURL {
        &self.options_page_url
    }

    /// Returns the input view URL.
    pub fn input_view_url(&self) -> &GURL {
        &self.input_view_url
    }

    /// Returns the keyboard layout.
    pub fn keyboard_layout(&self) -> &str {
        &self.keyboard_layout
    }

    /// Returns true for a keyboard that is offered at login.
    pub fn is_login_keyboard(&self) -> bool {
        self.is_login_keyboard
    }

    /// Returns the handwriting language, if there is one.
    pub fn handwriting_language(&self) -> Option<&str> {
        self.handwriting_language.as_deref()
    }

    /// Returns the text that the shelf shows for this input method.
    ///
    /// ARC input methods have none. Without an indicator, the first two bytes of
    /// the keyboard layout (for a keyboard layout extension) or of the first
    /// language code are used, in upper case. Bytes that are not UTF-8 are
    /// replaced with U+FFFD.
    ///
    /// # Panics
    ///
    /// Panics if there is no indicator and no language code, and the input
    /// method is not a keyboard layout extension.
    pub fn get_indicator(&self) -> String {
        // Return the empty string for ARC IMEs.
        if extension_ime_util::is_arc_ime(&self.id) {
            return String::new();
        }
        // If indicator is empty, use the first two character in its keyboard
        // layout or language code.
        if self.indicator.is_empty() {
            if extension_ime_util::is_keyboard_layout_extension(&self.id) {
                return upper_ascii_prefix(self.keyboard_layout.as_bytes());
            }
            assert!(
                !self.language_codes.is_empty(),
                "CHECK(language_codes_.size() > 0)"
            );
            let first = self
                .language_codes
                .first()
                .map_or(&[][..], |code| code.as_bytes());
            return upper_ascii_prefix(first);
        }
        self.indicator.clone()
    }
}

/// `base::ToUpperASCII` of the first two bytes of `text`, as UTF-8 text.
fn upper_ascii_prefix(text: &[u8]) -> String {
    let prefix = text.get(..2).unwrap_or(text);
    String::from_utf8_lossy(&prefix.to_ascii_uppercase()).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_desc(
        id: &str,
        layout: &str,
        language_codes: &[&str],
        indicator: &str,
    ) -> InputMethodDescriptor {
        let codes: Vec<String> = language_codes.iter().map(|code| code.to_string()).collect();
        InputMethodDescriptor::new(
            &extension_ime_util::get_input_method_id_by_engine_id(id),
            "",
            indicator,
            layout,
            &codes,
            true,
            GURL::default(),
            GURL::default(),
            None,
        )
    }

    #[test]
    fn get_indicator_test() {
        // Test invalid cases. Two-letter language code should be returned.
        {
            let desc = create_desc("invalid-id", "us", &["xx"], "");
            // Upper-case string of the unknown language code, "xx", should be returned.
            assert_eq!(desc.get_indicator(), "XX");
        }
        // Test special cases.
        {
            let desc = create_desc("xkb:us:dvorak:eng", "us", &["en-US"], "DV");
            assert_eq!(desc.get_indicator(), "DV");
        }
        {
            let desc = create_desc("xkb:us:colemak:eng", "us", &["en-US"], "CO");
            assert_eq!(desc.get_indicator(), "CO");
        }
        {
            let desc = create_desc("xkb:us:altgr-intl:eng", "us", &["en-US"], "EXTD");
            assert_eq!(desc.get_indicator(), "EXTD");
        }
        {
            let desc = create_desc("xkb:us:intl:eng", "us", &["en-US"], "INTL");
            assert_eq!(desc.get_indicator(), "INTL");
        }
        {
            let desc = create_desc("xkb:de:neo:ger", "de(neo)", &["de"], "NEO");
            assert_eq!(desc.get_indicator(), "NEO");
        }
        {
            let desc = create_desc("xkb:es:cat:cat", "es(cat)", &["ca"], "CAT");
            assert_eq!(desc.get_indicator(), "CAT");
        }
        {
            let desc = create_desc("zh-t-i0-pinyin", "us", &["zh-CN"], "拼");
            assert_eq!(desc.get_indicator(), "拼");
        }
        {
            let desc = create_desc("zh-hant-t-i0-und", "us", &["zh-TW"], "注");
            assert_eq!(desc.get_indicator(), "注");
        }
    }

    #[test]
    fn keyboard_layout_prefix_is_used_without_indicator() {
        let id = extension_ime_util::get_input_method_id_by_engine_id("xkb:us::eng");
        let desc = InputMethodDescriptor::new(
            &id,
            "",
            "",
            "us(dvorak)",
            &[],
            true,
            GURL::default(),
            GURL::default(),
            None,
        );
        assert_eq!(desc.get_indicator(), "US");
    }

    #[test]
    fn accessors_return_the_constructed_values() {
        let codes = vec!["en-US".to_string()];
        let desc = InputMethodDescriptor::new(
            "id1",
            "Name",
            "IN",
            "us",
            &codes,
            false,
            GURL::default(),
            GURL::default(),
            Some("en"),
        );
        assert_eq!(desc.id(), "id1");
        assert_eq!(desc.name(), "Name");
        assert_eq!(desc.indicator(), "IN");
        assert_eq!(desc.keyboard_layout(), "us");
        assert_eq!(desc.language_codes(), codes.as_slice());
        assert!(!desc.is_login_keyboard());
        assert_eq!(desc.handwriting_language(), Some("en"));
        assert_eq!(desc.get_indicator(), "IN");
    }

    #[test]
    fn default_has_no_handwriting_language() {
        let desc = InputMethodDescriptor::default();
        assert!(desc.handwriting_language().is_none());
        assert!(!desc.is_login_keyboard());
    }
}
