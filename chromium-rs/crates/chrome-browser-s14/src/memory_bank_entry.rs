// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/context_hub/memory_bank/memory_bank_entry.{h,cc}`.
//!
//! Differences from the C++: `MemoryBankEntry::type` is `r#type`. The C++
//! default constructor and the constructor with arguments are [`Default`] and
//! [`MemoryBankEntry::new`], and the copy and move operations are `Clone` and
//! moves.

use chromium_base::time::Time;
use url_s2::gurl::GURL;

/// `context_hub::MemoryBankType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MemoryBankType {
    #[default]
    Tab,
    TextSelection,
    Image,
}

/// `context_hub::MemoryBankEntry`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MemoryBankEntry {
    /// The unique identifier of the entry.
    pub id: i64,
    /// The type of entry.
    pub r#type: MemoryBankType,
    /// The timestamp when the entry was saved to the memory bank.
    pub timestamp: Time,
    /// The URL of the page where the entry originated.
    pub url: GURL,
    /// The title of the tab where the entry originated.
    pub tab_title: String,
    /// The text that the user selected from the page.
    pub selected_text: Option<String>,
    /// The source URL of the image when the entry is of type `Image`. Only the
    /// URL is persisted: the WebUI preview fetches it again, without cookies,
    /// and it has no preview for SVG images, images over 5 MB, and images that
    /// need a sign-in.
    pub image_url: Option<GURL>,
    /// Tags associated with the entry for grouping.
    pub tags: Vec<String>,
    /// User-provided notes for the entry.
    pub note: Option<String>,
    /// The collection name the entry belongs to.
    pub collection: Option<String>,
}

impl MemoryBankEntry {
    /// `MemoryBankEntry(type, url, tab_title, selected_text, image_url)`. The
    /// other fields are as in the C++ default constructor.
    pub fn new(
        r#type: MemoryBankType,
        url: GURL,
        tab_title: String,
        selected_text: Option<String>,
        image_url: Option<GURL>,
    ) -> Self {
        Self {
            r#type,
            url,
            tab_title,
            selected_text,
            image_url,
            ..Self::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use url_parse_s1::gurl;

    use super::*;

    #[test]
    fn default_entry_is_a_tab_with_no_optional_fields() {
        let entry = MemoryBankEntry::default();
        assert_eq!(entry.id, 0);
        assert_eq!(entry.r#type, MemoryBankType::Tab);
        assert!(entry.url.is_empty());
        assert!(entry.selected_text.is_none());
        assert!(entry.image_url.is_none());
        assert!(entry.tags.is_empty());
    }

    #[test]
    fn new_sets_the_constructor_arguments() {
        let entry = MemoryBankEntry::new(
            MemoryBankType::TextSelection,
            gurl("https://example.com/"),
            "Example".to_string(),
            Some("selected".to_string()),
            None,
        );
        assert_eq!(entry.r#type, MemoryBankType::TextSelection);
        assert_eq!(entry.url, gurl("https://example.com/"));
        assert_eq!(entry.tab_title, "Example");
        assert_eq!(entry.selected_text.as_deref(), Some("selected"));
        assert!(entry.image_url.is_none());
    }
}
