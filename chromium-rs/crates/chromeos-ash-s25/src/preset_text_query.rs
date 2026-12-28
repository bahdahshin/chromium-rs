// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/editor_menu/public/cpp/preset_text_query.{h,cc}`.
//!
//! The name is UTF-16, as `std::u16string_view` is, and is kept as `Vec<u16>`.

/// `kLobsterPresetId`.
pub const LOBSTER_PRESET_ID: &str = "LOBSTER";

/// `PresetQueryCategory`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresetQueryCategory {
    Unknown = 0,
    Shorten,
    Elaborate,
    Rephrase,
    Formalize,
    Emojify,
    Proofread,
    Lobster,
}

/// `PresetTextQuery`: a query of the editor menu, which has a fixed text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PresetTextQuery {
    pub text_query_id: String,
    pub name: Vec<u16>,
    pub category: PresetQueryCategory,
}

impl PresetTextQuery {
    /// The constructor, which copies the id and the name.
    pub fn new(text_query_id: &str, name: &[u16], category: PresetQueryCategory) -> Self {
        Self {
            text_query_id: text_query_id.to_string(),
            name: name.to_vec(),
            category,
        }
    }
}

/// `PresetTextQueries`.
pub type PresetTextQueries = Vec<PresetTextQuery>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constructor_copies_the_fields() {
        let name: Vec<u16> = "Shorten".encode_utf16().collect();
        let query = PresetTextQuery::new("shorten", &name, PresetQueryCategory::Shorten);
        assert_eq!(query.text_query_id, "shorten");
        assert_eq!(query.name, name);
        assert_eq!(query.category, PresetQueryCategory::Shorten);
        assert_eq!(PresetQueryCategory::Lobster as i32, 7);
        assert_eq!(LOBSTER_PRESET_ID, "LOBSTER");
    }
}
