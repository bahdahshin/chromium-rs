// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/webdata/autocomplete/
//! autocomplete_entry_label_sensitive.h` and `.cc`.
//!
//! Names, labels and values are UTF-16, as in the C++ `std::u16string`.

use chromium_base::time::Time;

/// `AutocompleteKeyLabelSensitive`: the name, label and value of an autocomplete
/// entry.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AutocompleteKeyLabelSensitive {
    name: Vec<u16>,
    label: Vec<u16>,
    value: Vec<u16>,
}

impl AutocompleteKeyLabelSensitive {
    /// The constructor that takes UTF-16 strings.
    pub fn new(name: Vec<u16>, label: Vec<u16>, value: Vec<u16>) -> Self {
        Self { name, label, value }
    }

    /// The constructor that takes UTF-8 strings. Each is converted to UTF-16.
    /// The input is valid UTF-8, so no replacement characters are needed.
    pub fn from_utf8(name: &str, label: &str, value: &str) -> Self {
        Self {
            name: name.encode_utf16().collect(),
            label: label.encode_utf16().collect(),
            value: value.encode_utf16().collect(),
        }
    }

    pub fn name(&self) -> &[u16] {
        &self.name
    }

    pub fn label(&self) -> &[u16] {
        &self.label
    }

    pub fn value(&self) -> &[u16] {
        &self.value
    }
}

/// `AutocompleteEntryLabelSensitive`: a key with the times it was created and
/// last used.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AutocompleteEntryLabelSensitive {
    key: AutocompleteKeyLabelSensitive,
    date_created: Time,
    date_last_used: Time,
}

impl AutocompleteEntryLabelSensitive {
    pub fn new(
        key: AutocompleteKeyLabelSensitive,
        date_created: Time,
        date_last_used: Time,
    ) -> Self {
        Self {
            key,
            date_created,
            date_last_used,
        }
    }

    pub fn key(&self) -> &AutocompleteKeyLabelSensitive {
        &self.key
    }

    pub fn date_created(&self) -> Time {
        self.date_created
    }

    pub fn date_last_used(&self) -> Time {
        self.date_last_used
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_utf8_converts_to_utf16() {
        let key = AutocompleteKeyLabelSensitive::from_utf8("名前", "l", "é");
        assert_eq!(key.name(), "名前".encode_utf16().collect::<Vec<u16>>());
        assert_eq!(key.label(), &[u16::from(b'l')]);
        assert_eq!(key.value(), &[0x00e9]);
    }

    #[test]
    fn default_is_empty() {
        let entry = AutocompleteEntryLabelSensitive::default();
        assert!(entry.key().name().is_empty());
        assert_eq!(entry.date_created(), Time::default());
    }
}
