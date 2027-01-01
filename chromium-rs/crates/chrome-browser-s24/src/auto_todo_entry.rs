// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The data of an automatically generated to-do item of the context hub.
//!
//! Port of `chrome/browser/context_hub/auto_todos/auto_todo_entry.h`. The
//! header has only types and inline helpers.
//!
//! `GURL` is [`url_s2::gurl::GURL`]. Its default is the empty, invalid URL, as
//! the C++ default `GURL` is. `std::string` fields are `String`: they are the
//! text of the to-do item, which is generated from page and history text.

use chromium_base::time::Time;
use url_s2::gurl::GURL;

/// `GmailReference`: a Gmail message that a to-do item was generated from.
#[derive(Debug, Clone, Default)]
pub struct GmailReference {
    /// `url`.
    pub url: GURL,
    /// `subject`.
    pub subject: String,
}

/// `ChromeHistoryEntry`: a page in the history that a to-do item was
/// generated from.
#[derive(Debug, Clone, Default)]
pub struct ChromeHistoryEntry {
    /// `url`.
    pub url: GURL,
    /// `title`.
    pub title: String,
    /// `visit_timestamp`.
    pub visit_timestamp: Time,
}

/// `SearchQuery`: a search that a to-do item was generated from.
#[derive(Debug, Clone, Default)]
pub struct SearchQuery {
    /// `query`.
    pub query: String,
    /// `search_url`: the search URL for `query`, from the default search
    /// provider. It is set only when Google is the default search provider.
    /// References that cannot be given a URL are dropped when parsing.
    pub search_url: GURL,
    /// `timestamp`.
    pub timestamp: Time,
}

/// `SourceReference`: where a first-party to-do item was generated from.
#[derive(Debug, Clone)]
pub enum SourceReference {
    /// A `GmailReference`.
    Gmail(GmailReference),
    /// A `ChromeHistoryEntry`.
    ChromeHistoryEntry(ChromeHistoryEntry),
    /// A `SearchQuery`.
    SearchQuery(SearchQuery),
}

/// `FirstPartyData`.
#[derive(Debug, Clone, Default)]
pub struct FirstPartyData {
    /// `source_references`: where the to-do item was generated from.
    pub source_references: Vec<SourceReference>,
    /// `actionable_url`: where the user can complete the to-do item. `None`
    /// when the source references are used instead.
    pub actionable_url: Option<GURL>,
}

/// `ThirdPartyData::GroupType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GroupType {
    /// `kNoMatch`.
    #[default]
    NoMatch,
    /// `kNudgeToClose`.
    NudgeToClose,
    /// `kReadingList`.
    ReadingList,
    /// `kUnfinishedAction`.
    UnfinishedAction,
    /// `kShoppingCart`.
    ShoppingCart,
}

impl GroupType {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ShoppingCart;
}

/// `ThirdPartyData`: a to-do item of a tab.
#[derive(Debug, Clone, Default)]
pub struct ThirdPartyData {
    /// `tab_id`: the session id of the associated tab.
    pub tab_id: i64,
    /// `last_active_timestamp`: when the associated tab was last active.
    pub last_active_timestamp: Time,
    /// `group_type`: the type of the group of to-do items.
    pub group_type: GroupType,
}

/// `AutoTodoEntry::Status`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AutoTodoStatus {
    /// `kActive`.
    #[default]
    Active,
    /// `kCompleted`.
    Completed,
    /// `kDismissed`.
    Dismissed,
}

impl AutoTodoStatus {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Dismissed;
}

/// The payload of an [`AutoTodoEntry`]: `std::variant<FirstPartyData, ThirdPartyData>`.
#[derive(Debug, Clone)]
pub enum AutoTodoData {
    /// A `FirstPartyData`.
    FirstParty(FirstPartyData),
    /// A `ThirdPartyData`.
    ThirdParty(ThirdPartyData),
}

impl Default for AutoTodoData {
    /// A variant holds its first alternative by default, as in C++.
    fn default() -> Self {
        AutoTodoData::FirstParty(FirstPartyData::default())
    }
}

/// `AutoTodoEntry`.
#[derive(Debug, Clone, Default)]
pub struct AutoTodoEntry {
    /// `id`.
    pub id: String,
    /// `title`.
    pub title: String,
    /// `description`.
    pub description: String,
    /// `status`: the status of the to-do item.
    pub status: AutoTodoStatus,
    /// `importance_score`: from 0.0 to 1.0.
    pub importance_score: f32,
    /// `data`: the type-specific payload.
    pub data: AutoTodoData,
    /// `last_modified_timestamp`: when the to-do item was last modified. Used
    /// for the time to live.
    pub last_modified_timestamp: Time,
}

impl AutoTodoEntry {
    /// `is_third_party()`.
    pub fn is_third_party(&self) -> bool {
        matches!(self.data, AutoTodoData::ThirdParty(_))
    }

    /// `is_first_party()`.
    pub fn is_first_party(&self) -> bool {
        matches!(self.data, AutoTodoData::FirstParty(_))
    }

    /// `tab_id()`: the tab of a third-party item, or `None`.
    pub fn tab_id(&self) -> Option<i64> {
        match &self.data {
            AutoTodoData::ThirdParty(third_party) => Some(third_party.tab_id),
            AutoTodoData::FirstParty(_) => None,
        }
    }

    /// `group_type()`: the group of a third-party item, or `None`.
    pub fn group_type(&self) -> Option<GroupType> {
        match &self.data {
            AutoTodoData::ThirdParty(third_party) => Some(third_party.group_type),
            AutoTodoData::FirstParty(_) => None,
        }
    }
}

/// `AutoTodosGenerationMetadata`.
#[derive(Debug, Clone, Default)]
pub struct AutoTodosGenerationMetadata {
    /// `last_generation_time`: of the last successful generation.
    pub last_generation_time: Time,
    /// `has_error`: whether the last generation attempt failed.
    pub has_error: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn third_party(tab_id: i64, group_type: GroupType) -> AutoTodoEntry {
        AutoTodoEntry {
            data: AutoTodoData::ThirdParty(ThirdPartyData {
                tab_id,
                group_type,
                ..ThirdPartyData::default()
            }),
            ..AutoTodoEntry::default()
        }
    }

    #[test]
    fn a_default_entry_is_first_party_and_active() {
        let entry = AutoTodoEntry::default();
        assert!(entry.is_first_party());
        assert!(!entry.is_third_party());
        assert_eq!(entry.status, AutoTodoStatus::Active);
        assert_eq!(entry.importance_score, 0.0);
        assert_eq!(entry.tab_id(), None);
        assert_eq!(entry.group_type(), None);
    }

    #[test]
    fn third_party_entries_have_a_tab_and_a_group() {
        let entry = third_party(12, GroupType::ReadingList);
        assert!(entry.is_third_party());
        assert!(!entry.is_first_party());
        assert_eq!(entry.tab_id(), Some(12));
        assert_eq!(entry.group_type(), Some(GroupType::ReadingList));
    }

    #[test]
    fn default_third_party_group_is_no_match() {
        let data = ThirdPartyData::default();
        assert_eq!(data.tab_id, 0);
        assert_eq!(data.group_type, GroupType::NoMatch);
        assert_eq!(GroupType::MAX_VALUE, GroupType::ShoppingCart);
        assert_eq!(AutoTodoStatus::MAX_VALUE, AutoTodoStatus::Dismissed);
    }

    #[test]
    fn metadata_starts_without_error() {
        let metadata = AutoTodosGenerationMetadata::default();
        assert!(!metadata.has_error);
    }
}
