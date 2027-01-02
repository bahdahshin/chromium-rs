// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/contextual_tasks/contextual_tasks_auto_suggestion_manager.h`
//! and `contextual_tasks_auto_suggestion_manager.cc`.
//!
//! `base::UmaHistogramBoolean` records into [`Histograms`], which the caller
//! supplies. `base::RecordAction` is not ported: the user actions that the C++
//! records are kept in a list that [`user_actions`](ContextualTasksAutoSuggestionManager::user_actions)
//! returns.

use std::collections::BTreeSet;

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeTicks;
use url_s2::gurl::GURL;

/// `contextual_tasks::SuggestedTabInfo`: a suggested tab to be shown in the
/// composebox.
#[derive(Clone, Debug, PartialEq)]
pub struct SuggestedTabInfo {
    pub tab_id: i32,
    /// UTF-16 text, as `std::u16string` is. It may hold unpaired surrogates.
    pub title: Vec<u16>,
    pub url: GURL,
    pub last_active: TimeTicks,
}

impl Default for SuggestedTabInfo {
    fn default() -> Self {
        Self {
            tab_id: -1,
            title: Vec::new(),
            url: GURL::default(),
            last_active: TimeTicks::default(),
        }
    }
}

/// The histogram of `AddedActiveTabAfterDeletingAutoSuggestion`.
const ADDED_ACTIVE_TAB_AFTER_DELETING_AUTO_SUGGESTION: &str =
    "ContextualTasks.Composebox.UserAction.AddedActiveTabAfterDeletingAutoSuggestion";

/// Manages the state and logic for auto-suggestions in Contextual Tasks. It is
/// platform-agnostic and handles the blocklist of dismissed suggestions.
#[derive(Debug, Default)]
pub struct ContextualTasksAutoSuggestionManager {
    /// URLs that have been explicitly dismissed by the user, keyed by their
    /// spec, which is how `GURL::operator<` orders them.
    blocklisted_suggestions: BTreeSet<Vec<u8>>,
    /// The current candidate suggestion.
    current_suggestion: Option<Box<SuggestedTabInfo>>,
    /// Where the histograms of this class are recorded.
    histograms: Histograms,
    /// The user actions that were recorded, in order.
    user_actions: Vec<String>,
}

impl ContextualTasksAutoSuggestionManager {
    /// `ContextualTasksAutoSuggestionManager()`, recording into `histograms`.
    pub fn new(histograms: Histograms) -> Self {
        Self {
            histograms,
            ..Self::default()
        }
    }

    /// The histograms that this manager records into.
    pub fn histograms(&self) -> &Histograms {
        &self.histograms
    }

    /// The user actions that this manager recorded, in order.
    pub fn user_actions(&self) -> &[String] {
        &self.user_actions
    }

    /// `SetCurrentSuggestion`: updates the current candidate suggestion. If the
    /// suggestion is blocklisted, it is ignored and the current suggestion is
    /// cleared.
    pub fn set_current_suggestion(&mut self, info: Option<Box<SuggestedTabInfo>>) {
        let Some(info) = info else {
            self.current_suggestion = None;
            return;
        };
        if self.is_url_blocklisted(&info.url) {
            self.current_suggestion = None;
            return;
        }
        self.current_suggestion = Some(info);
    }

    /// `OnTabContextAdded`: the user added a tab context explicitly. The URL is
    /// removed from the blocklist so that it can be suggested again.
    pub fn on_tab_context_added(&mut self, url: &GURL, is_active_tab: bool) {
        if is_active_tab && !self.blocklisted_suggestions.is_empty() {
            self.histograms
                .record(ADDED_ACTIVE_TAB_AFTER_DELETING_AUTO_SUGGESTION, 1);
            self.user_actions
                .push(ADDED_ACTIVE_TAB_AFTER_DELETING_AUTO_SUGGESTION.to_owned());
        }
        self.blocklisted_suggestions.remove(url.spec());
    }

    /// `OnTabContextRemoved`: the user removed a manual tab context chip. The
    /// URL is added to the blocklist, and the current suggestion is cleared if
    /// it matches this URL.
    pub fn on_tab_context_removed(&mut self, url: &GURL) {
        self.blocklisted_suggestions.insert(url.spec().to_vec());
        // If the removed URL matches the current candidate, clear it.
        if self
            .current_suggestion
            .as_ref()
            .is_some_and(|suggestion| suggestion.url == *url)
        {
            self.current_suggestion = None;
        }
    }

    /// `OnAutoSuggestionDismissed`: the user dismissed the auto-suggestion chip
    /// that is showing. Its URL is added to the blocklist, and the current
    /// suggestion is cleared.
    pub fn on_auto_suggestion_dismissed(&mut self) {
        if let Some(suggestion) = self.current_suggestion.take() {
            self.blocklisted_suggestions
                .insert(suggestion.url.spec().to_vec());
        }
    }

    /// `Reset`: clears all state, the blocklist and the current suggestion.
    pub fn reset(&mut self) {
        self.blocklisted_suggestions.clear();
        self.current_suggestion = None;
    }

    /// `GetCurrentSuggestion`: the current candidate suggestion, or `None` if
    /// there is none, or if it is blocklisted.
    pub fn get_current_suggestion(&self) -> Option<&SuggestedTabInfo> {
        self.current_suggestion.as_deref()
    }

    /// `IsUrlBlocklisted`: true if the given URL is in the blocklist.
    pub fn is_url_blocklisted(&self, url: &GURL) -> bool {
        self.blocklisted_suggestions.contains(url.spec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::gurl;

    fn suggestion(url: &str) -> Box<SuggestedTabInfo> {
        Box::new(SuggestedTabInfo {
            url: gurl(url),
            ..SuggestedTabInfo::default()
        })
    }

    #[test]
    fn suggested_tab_info_defaults() {
        let info = SuggestedTabInfo::default();
        assert_eq!(info.tab_id, -1);
        assert!(info.title.is_empty());
        assert!(info.url.is_empty());
    }

    #[test]
    fn set_current_suggestion_stores_unblocked_suggestion() {
        let mut manager = ContextualTasksAutoSuggestionManager::default();
        manager.set_current_suggestion(Some(suggestion("https://a.com/")));
        assert_eq!(
            manager.get_current_suggestion().map(|s| s.url.clone()),
            Some(gurl("https://a.com/"))
        );
        manager.set_current_suggestion(None);
        assert!(manager.get_current_suggestion().is_none());
    }

    #[test]
    fn set_current_suggestion_ignores_blocklisted_url() {
        let mut manager = ContextualTasksAutoSuggestionManager::default();
        manager.set_current_suggestion(Some(suggestion("https://a.com/")));
        manager.on_auto_suggestion_dismissed();
        manager.set_current_suggestion(Some(suggestion("https://a.com/")));
        assert!(manager.get_current_suggestion().is_none());
        assert!(manager.is_url_blocklisted(&gurl("https://a.com/")));
    }

    #[test]
    fn tab_context_removed_blocklists_and_clears_matching_suggestion() {
        let mut manager = ContextualTasksAutoSuggestionManager::default();
        manager.set_current_suggestion(Some(suggestion("https://a.com/")));
        manager.on_tab_context_removed(&gurl("https://b.com/"));
        assert!(manager.get_current_suggestion().is_some());
        assert!(manager.is_url_blocklisted(&gurl("https://b.com/")));

        manager.on_tab_context_removed(&gurl("https://a.com/"));
        assert!(manager.get_current_suggestion().is_none());
        assert!(manager.is_url_blocklisted(&gurl("https://a.com/")));
    }

    #[test]
    fn dismissed_suggestion_is_blocklisted_and_cleared() {
        let mut manager = ContextualTasksAutoSuggestionManager::default();
        // Nothing to dismiss: no blocklist entry is made.
        manager.on_auto_suggestion_dismissed();
        assert!(!manager.is_url_blocklisted(&gurl("https://a.com/")));

        manager.set_current_suggestion(Some(suggestion("https://a.com/")));
        manager.on_auto_suggestion_dismissed();
        assert!(manager.get_current_suggestion().is_none());
        assert!(manager.is_url_blocklisted(&gurl("https://a.com/")));
    }

    #[test]
    fn tab_context_added_removes_from_blocklist_and_records_active_tab() {
        let mut manager = ContextualTasksAutoSuggestionManager::new(Histograms::default());
        let url = gurl("https://a.com/");
        manager.on_tab_context_removed(&url);

        // An inactive tab is not recorded, but it still leaves the blocklist.
        manager.on_tab_context_added(&url, false);
        assert!(!manager.is_url_blocklisted(&url));
        assert_eq!(
            manager
                .histograms()
                .total(ADDED_ACTIVE_TAB_AFTER_DELETING_AUTO_SUGGESTION),
            0
        );
        assert!(manager.user_actions().is_empty());

        manager.on_tab_context_removed(&url);
        manager.on_tab_context_added(&url, true);
        assert_eq!(
            manager
                .histograms()
                .samples(ADDED_ACTIVE_TAB_AFTER_DELETING_AUTO_SUGGESTION),
            vec![1]
        );
        assert_eq!(
            manager.user_actions(),
            [ADDED_ACTIVE_TAB_AFTER_DELETING_AUTO_SUGGESTION.to_owned()]
        );
    }

    #[test]
    fn active_tab_added_with_empty_blocklist_is_not_recorded() {
        let mut manager = ContextualTasksAutoSuggestionManager::default();
        manager.on_tab_context_added(&gurl("https://a.com/"), true);
        assert!(manager.user_actions().is_empty());
    }

    #[test]
    fn reset_clears_blocklist_and_current_suggestion() {
        let mut manager = ContextualTasksAutoSuggestionManager::default();
        manager.on_tab_context_removed(&gurl("https://a.com/"));
        manager.set_current_suggestion(Some(suggestion("https://b.com/")));
        manager.reset();
        assert!(!manager.is_url_blocklisted(&gurl("https://a.com/")));
        assert!(manager.get_current_suggestion().is_none());
    }
}

#[cfg(test)]
mod unittest_port {
    //! `contextual_tasks_auto_suggestion_manager_unittest.cc`, test by test.

    use super::*;
    use url_parse_s1::gurl;

    const METRIC_NAME: &str =
        "ContextualTasks.Composebox.UserAction.AddedActiveTabAfterDeletingAutoSuggestion";

    /// `CreateTabInfo`: a suggestion for `url_str` with the title "Test Title".
    fn create_tab_info(url_str: &str) -> Box<SuggestedTabInfo> {
        Box::new(SuggestedTabInfo {
            url: gurl(url_str),
            title: "Test Title".encode_utf16().collect(),
            ..SuggestedTabInfo::default()
        })
    }

    fn manager() -> ContextualTasksAutoSuggestionManager {
        ContextualTasksAutoSuggestionManager::new(Histograms::default())
    }

    #[test]
    fn set_current_suggestion() {
        let mut manager = manager();
        manager.set_current_suggestion(Some(create_tab_info("https://example.com")));
        let current = manager.get_current_suggestion();
        assert!(current.is_some());
        assert_eq!(
            current.map(|s| s.url.clone()),
            Some(gurl("https://example.com"))
        );
        // Set to null.
        manager.set_current_suggestion(None);
        assert!(manager.get_current_suggestion().is_none());
    }

    #[test]
    fn on_auto_suggestion_dismissed() {
        let mut manager = manager();
        let url = "https://example.com";
        manager.set_current_suggestion(Some(create_tab_info(url)));
        // Dismiss.
        manager.on_auto_suggestion_dismissed();
        assert!(manager.get_current_suggestion().is_none());
        // Try to set the same URL again. It is ignored due to the blocklist.
        manager.set_current_suggestion(Some(create_tab_info(url)));
        assert!(manager.get_current_suggestion().is_none());
    }

    #[test]
    fn on_tab_context_added_removes_from_blocklist() {
        let mut manager = manager();
        let url = gurl("https://example.com");
        manager.set_current_suggestion(Some(create_tab_info("https://example.com")));
        manager.on_auto_suggestion_dismissed();
        assert!(manager.get_current_suggestion().is_none());
        // Mark as added (manual add).
        manager.on_tab_context_added(&url, false);
        // It is allowed again.
        manager.set_current_suggestion(Some(create_tab_info("https://example.com")));
        let current = manager.get_current_suggestion();
        assert!(current.is_some());
        assert_eq!(current.map(|s| s.url.clone()), Some(url));
    }

    #[test]
    fn on_tab_context_removed_clears_matching_suggestion() {
        let mut manager = manager();
        let url = "https://example.com";
        manager.set_current_suggestion(Some(create_tab_info(url)));
        assert!(manager.get_current_suggestion().is_some());
        // Remove the same URL.
        manager.on_tab_context_removed(&gurl(url));
        assert!(manager.get_current_suggestion().is_none());
        // It is blocklisted now.
        manager.set_current_suggestion(Some(create_tab_info(url)));
        assert!(manager.get_current_suggestion().is_none());
    }

    #[test]
    fn reset_clears_everything() {
        let mut manager = manager();
        let url = "https://example.com";
        manager.set_current_suggestion(Some(create_tab_info(url)));
        manager.on_auto_suggestion_dismissed();
        assert!(manager.get_current_suggestion().is_none());
        manager.reset();
        // The blocklist is clear.
        manager.set_current_suggestion(Some(create_tab_info(url)));
        assert!(manager.get_current_suggestion().is_some());
    }

    #[test]
    fn record_metric_on_active_tab_added() {
        let mut manager = manager();
        let url = gurl("https://example.com");

        // 1. Add active tab without blocklist.
        manager.on_tab_context_added(&url, true);
        assert_eq!(manager.histograms().total(METRIC_NAME), 0);

        // 2. Blocklist a URL.
        manager.on_tab_context_removed(&url);

        // 3. Add active tab with non-empty blocklist.
        manager.on_tab_context_added(&url, true);
        assert_eq!(manager.histograms().total(METRIC_NAME), 1);
        let actions = manager
            .user_actions()
            .iter()
            .filter(|action| action.as_str() == METRIC_NAME)
            .count();
        assert_eq!(actions, 1);
    }

    #[test]
    fn switching_suggestions() {
        let mut manager = manager();
        manager.set_current_suggestion(Some(create_tab_info("https://a.com")));
        assert_eq!(
            manager.get_current_suggestion().map(|s| s.url.clone()),
            Some(gurl("https://a.com"))
        );
        manager.set_current_suggestion(Some(create_tab_info("https://b.com")));
        assert_eq!(
            manager.get_current_suggestion().map(|s| s.url.clone()),
            Some(gurl("https://b.com"))
        );
    }
}
