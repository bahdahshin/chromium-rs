// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/touch_to_search/core/browser/resolved_search_term.{h,cc}`.
//!
//! The C++ members are `const`. Here they are public fields, and the struct
//! is not changed after it is created.

/// `QuickActionCategory`. The values are the C++ values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum QuickActionCategory {
    #[default]
    None = 0,
    Address = 1,
    Email = 2,
    Event = 3,
    Phone = 4,
    Website = 5,
    Boundary = 6,
}

/// `ResolvedSearchTerm`: the search term that was resolved for a touch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedSearchTerm {
    pub is_invalid: bool,
    pub response_code: i32,
    pub search_term: String,
    pub display_text: String,
    pub alternate_term: String,
    /// Mid (entity ID), or empty.
    pub mid: String,
    pub prevent_preload: bool,
    pub selection_start_adjust: i32,
    pub selection_end_adjust: i32,
    pub context_language: String,
    pub thumbnail_url: String,
    pub caption: String,
    pub quick_action_uri: String,
    pub quick_action_category: QuickActionCategory,
    pub search_url_full: String,
    pub search_url_preload: String,
    pub coca_card_tag: i32,
    pub related_searches_json: String,
}

impl ResolvedSearchTerm {
    /// `kResponseCodeUninitialized`.
    pub const RESPONSE_CODE_UNINITIALIZED: i32 = -1;

    /// `ResolvedSearchTerm(int response_code)`: a term with every string empty.
    /// The term is invalid if `response_code` is
    /// [`Self::RESPONSE_CODE_UNINITIALIZED`].
    pub fn new(response_code: i32) -> Self {
        Self {
            is_invalid: response_code == Self::RESPONSE_CODE_UNINITIALIZED,
            response_code,
            search_term: String::new(),
            display_text: String::new(),
            alternate_term: String::new(),
            mid: String::new(),
            prevent_preload: false,
            selection_start_adjust: 0,
            selection_end_adjust: 0,
            context_language: String::new(),
            thumbnail_url: String::new(),
            caption: String::new(),
            quick_action_uri: String::new(),
            quick_action_category: QuickActionCategory::None,
            search_url_full: String::new(),
            search_url_preload: String::new(),
            coca_card_tag: 0,
            related_searches_json: String::new(),
        }
    }

    /// `ResolvedSearchTerm(bool is_invalid, ...)`: a term with every field set
    /// as given.
    #[allow(clippy::too_many_arguments)]
    pub fn new_with_fields(
        is_invalid: bool,
        response_code: i32,
        search_term: &str,
        display_text: &str,
        alternate_term: &str,
        mid: &str,
        prevent_preload: bool,
        selection_start_adjust: i32,
        selection_end_adjust: i32,
        context_language: &str,
        thumbnail_url: &str,
        caption: &str,
        quick_action_uri: &str,
        quick_action_category: QuickActionCategory,
        search_url_full: &str,
        search_url_preload: &str,
        coca_card_tag: i32,
        related_searches_json: &str,
    ) -> Self {
        Self {
            is_invalid,
            response_code,
            search_term: search_term.to_owned(),
            display_text: display_text.to_owned(),
            alternate_term: alternate_term.to_owned(),
            mid: mid.to_owned(),
            prevent_preload,
            selection_start_adjust,
            selection_end_adjust,
            context_language: context_language.to_owned(),
            thumbnail_url: thumbnail_url.to_owned(),
            caption: caption.to_owned(),
            quick_action_uri: quick_action_uri.to_owned(),
            quick_action_category,
            search_url_full: search_url_full.to_owned(),
            search_url_preload: search_url_preload.to_owned(),
            coca_card_tag,
            related_searches_json: related_searches_json.to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uninitialized_response_code_is_invalid() {
        let term = ResolvedSearchTerm::new(ResolvedSearchTerm::RESPONSE_CODE_UNINITIALIZED);
        assert!(term.is_invalid);
        assert_eq!(term.response_code, -1);
        assert_eq!(term.quick_action_category, QuickActionCategory::None);
        assert!(term.search_term.is_empty());
        assert_eq!(term.coca_card_tag, 0);
    }

    #[test]
    fn other_response_codes_are_valid() {
        let term = ResolvedSearchTerm::new(200);
        assert!(!term.is_invalid);
        assert_eq!(term.response_code, 200);
    }

    #[test]
    fn full_constructor_keeps_every_field() {
        let term = ResolvedSearchTerm::new_with_fields(
            false,
            200,
            "term",
            "display",
            "alternate",
            "/m/0abc",
            true,
            -2,
            3,
            "en",
            "https://example.com/t.png",
            "caption",
            "tel:123",
            QuickActionCategory::Phone,
            "https://example.com/search?q=term",
            "https://example.com/preload",
            7,
            "[]",
        );
        assert!(!term.is_invalid);
        assert_eq!(term.response_code, 200);
        assert_eq!(term.search_term, "term");
        assert_eq!(term.display_text, "display");
        assert_eq!(term.alternate_term, "alternate");
        assert_eq!(term.mid, "/m/0abc");
        assert!(term.prevent_preload);
        assert_eq!(term.selection_start_adjust, -2);
        assert_eq!(term.selection_end_adjust, 3);
        assert_eq!(term.context_language, "en");
        assert_eq!(term.thumbnail_url, "https://example.com/t.png");
        assert_eq!(term.caption, "caption");
        assert_eq!(term.quick_action_uri, "tel:123");
        assert_eq!(term.quick_action_category, QuickActionCategory::Phone);
        assert_eq!(term.search_url_full, "https://example.com/search?q=term");
        assert_eq!(term.search_url_preload, "https://example.com/preload");
        assert_eq!(term.coca_card_tag, 7);
        assert_eq!(term.related_searches_json, "[]");
    }

    #[test]
    fn category_values_match_c_plus_plus() {
        assert_eq!(QuickActionCategory::None as i32, 0);
        assert_eq!(QuickActionCategory::Website as i32, 5);
        assert_eq!(QuickActionCategory::Boundary as i32, 6);
    }
}
