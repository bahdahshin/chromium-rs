// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/login/localized_values_builder.h` and `.cc`.
//!
//! The C++ class writes localized strings into a `base::DictValue`. The
//! `l10n_util` lookups are the trait [`LocalizedStrings`], which the caller
//! supplies, because the message ids are only numbers at build time.
//!
//! The C++ overloads of `Add` and `AddF` are separate methods in Rust:
//! [`LocalizedValuesBuilder::add_string`], [`LocalizedValuesBuilder::add_utf16`],
//! [`LocalizedValuesBuilder::add_message`] and [`LocalizedValuesBuilder::add_f`],
//! [`LocalizedValuesBuilder::add_f_message`].

use chromium_base::value::{Dict, Value};

/// The text lookups of `l10n_util`.
pub trait LocalizedStrings {
    /// `l10n_util::GetStringUTF16(message_id)`.
    fn get_string_utf16(&self, message_id: i32) -> Vec<u16>;

    /// `l10n_util::GetStringFUTF16(message_id, ...)`, with the replacements in
    /// order.
    fn get_string_f_utf16(&self, message_id: i32, replacements: &[&[u16]]) -> Vec<u16>;
}

/// Adds localized strings to a dictionary. `login::LocalizedValuesBuilder` in C++.
pub struct LocalizedValuesBuilder<'a> {
    dict: &'a mut Dict,
    strings: &'a dyn LocalizedStrings,
}

impl<'a> LocalizedValuesBuilder<'a> {
    /// Writes into `dict`, and looks up the text in `strings`.
    pub fn new(dict: &'a mut Dict, strings: &'a dyn LocalizedStrings) -> Self {
        Self { dict, strings }
    }

    /// Sets `key` to a UTF-8 string.
    pub fn add_string(&mut self, key: &str, message: &str) {
        self.dict
            .insert(key.to_string(), Value::String(message.to_string()));
    }

    /// Sets `key` to a UTF-16 string. The value is stored as UTF-8, and each
    /// unpaired surrogate becomes U+FFFD, as `base::UTF16ToUTF8` does.
    pub fn add_utf16(&mut self, key: &str, message: &[u16]) {
        self.dict.insert(
            key.to_string(),
            Value::String(String::from_utf16_lossy(message)),
        );
    }

    /// Sets `key` to the text of `message_id`.
    pub fn add_message(&mut self, key: &str, message_id: i32) {
        let text = self.strings.get_string_utf16(message_id);
        self.add_utf16(key, &text);
    }

    /// Sets `key` to the text of `message_id` with the replacements `args`.
    pub fn add_f(&mut self, key: &str, message_id: i32, args: &[&[u16]]) {
        let text = self.strings.get_string_f_utf16(message_id, args);
        self.add_utf16(key, &text);
    }

    /// Sets `key` to the text of `message_id` with the text of
    /// `message_id_a` as its one replacement.
    pub fn add_f_message(&mut self, key: &str, message_id: i32, message_id_a: i32) {
        let a = self.strings.get_string_utf16(message_id_a);
        self.add_f(key, message_id, &[&a]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns the id as text, and the replacements joined with `|`.
    struct FakeStrings;

    impl LocalizedStrings for FakeStrings {
        fn get_string_utf16(&self, message_id: i32) -> Vec<u16> {
            format!("msg{message_id}").encode_utf16().collect()
        }

        fn get_string_f_utf16(&self, message_id: i32, replacements: &[&[u16]]) -> Vec<u16> {
            let mut text = format!("f{message_id}");
            for replacement in replacements {
                text.push('|');
                text.push_str(&String::from_utf16_lossy(replacement));
            }
            text.encode_utf16().collect()
        }
    }

    #[test]
    fn adds_strings_and_localized_messages() {
        let mut dict = Dict::new();
        let strings = FakeStrings;
        let mut builder = LocalizedValuesBuilder::new(&mut dict, &strings);
        builder.add_string("plain", "text");
        builder.add_utf16("utf16", &[0x00e9, 0x0041]);
        builder.add_message("message", 7);
        assert_eq!(dict.get("plain"), Some(&Value::String("text".to_string())));
        assert_eq!(
            dict.get("utf16"),
            Some(&Value::String("\u{e9}A".to_string()))
        );
        assert_eq!(
            dict.get("message"),
            Some(&Value::String("msg7".to_string()))
        );
    }

    #[test]
    fn adds_formatted_messages() {
        let mut dict = Dict::new();
        let strings = FakeStrings;
        let mut builder = LocalizedValuesBuilder::new(&mut dict, &strings);
        let a: Vec<u16> = "a".encode_utf16().collect();
        let b: Vec<u16> = "b".encode_utf16().collect();
        builder.add_f("one", 1, &[&a]);
        builder.add_f("two", 2, &[&a, &b]);
        builder.add_f_message("message_arg", 3, 4);
        assert_eq!(dict.get("one"), Some(&Value::String("f1|a".to_string())));
        assert_eq!(dict.get("two"), Some(&Value::String("f2|a|b".to_string())));
        assert_eq!(
            dict.get("message_arg"),
            Some(&Value::String("f3|msg4".to_string()))
        );
    }

    #[test]
    fn unpaired_surrogate_becomes_replacement_character() {
        let mut dict = Dict::new();
        let strings = FakeStrings;
        let mut builder = LocalizedValuesBuilder::new(&mut dict, &strings);
        builder.add_utf16("bad", &[0xd800]);
        assert_eq!(
            dict.get("bad"),
            Some(&Value::String("\u{fffd}".to_string()))
        );
    }
}
