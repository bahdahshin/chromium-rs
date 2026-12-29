// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/webdata/autocomplete/autocomplete_entry.h`
//! and `.cc`: a name and value pair that was entered in a form, with the dates
//! it was created and last used.
//!
//! The C++ `std::u16string` fields are `String`s here, so they cannot hold
//! unpaired surrogates. See the crate documentation.

use chromium_base::time::Time;

/// The name and value of an autocomplete entry.
///
/// The derived order compares UTF-8 bytes, which is the code point order. The
/// C++ `operator<=>` compares UTF-16 code units. The two orders differ only
/// when one text has a character from U+10000 up and the other a character
/// from U+E000 to U+FFFF.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AutocompleteKey {
    name: String,
    value: String,
}

impl AutocompleteKey {
    /// `AutocompleteKey(const std::u16string& name, const std::u16string& value)`.
    pub fn new(name: String, value: String) -> Self {
        Self { name, value }
    }

    /// `AutocompleteKey(const std::string& name, const std::string& value)`.
    /// The C++ converts UTF-8 to UTF-16. A `&str` is valid UTF-8 already, so
    /// the text is kept as it is.
    pub fn from_utf8(name: &str, value: &str) -> Self {
        Self {
            name: name.to_owned(),
            value: value.to_owned(),
        }
    }

    /// The name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The value.
    pub fn value(&self) -> &str {
        &self.value
    }
}

/// An autocomplete entry: the key, and when it was created and last used.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AutocompleteEntry {
    key: AutocompleteKey,
    date_created: Time,
    date_last_used: Time,
}

impl AutocompleteEntry {
    /// `AutocompleteEntry(const AutocompleteKey& key, base::Time date_created,
    /// base::Time date_last_used)`.
    pub fn new(key: AutocompleteKey, date_created: Time, date_last_used: Time) -> Self {
        Self {
            key,
            date_created,
            date_last_used,
        }
    }

    /// The key.
    pub fn key(&self) -> &AutocompleteKey {
        &self.key
    }

    /// When the entry was created.
    pub fn date_created(&self) -> &Time {
        &self.date_created
    }

    /// When the entry was last used.
    pub fn date_last_used(&self) -> &Time {
        &self.date_last_used
    }
}
