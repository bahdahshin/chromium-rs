// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/visited_url_ranking/public/url_grouping/tab_event_tracker.h`.

use ui_base_s1::page_transition_types::PageTransition;
use url_s2::gurl::GURL;

/// `TabEventTracker::TabSelectionCause`: the reason for a tab to be selected.
/// Each variant has the C++ meaning given below.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabSelectionCause {
    /// Selection of adjacent tab when the active tab is closed.
    FromCloseActiveTab,
    /// Selection of adjacent tab when the active tab is closed upon app exit.
    FromAppExit,
    /// Selection of newly created tab.
    FromNewTab,
    /// User-originated switch, or selection of last tab on startup.
    FromUser,
    /// Switch to existing tab from Omnibox tab suggestion.
    FromOmnibox,
    /// Selection of a previously closed tab when closure is undone.
    FromUndoClosure,
    /// Unknown reason.
    #[default]
    Unknown,
}

/// `visited_url_ranking::TabEventTracker`: receives the events of the tabs.
pub trait TabEventTracker {
    /// Called when a new tab is added.
    fn did_add_tab(&mut self, tab_id: i32, tab_launch_type: i32);

    /// Called when a tab is selected. Should be called at initialization time
    /// with the active tab at startup.
    fn did_select_tab(
        &mut self,
        tab_id: i32,
        url: &GURL,
        tab_selection_cause: TabSelectionCause,
        last_tab_id: i32,
    );

    /// Called when a tab will be closed.
    fn will_close_tab(&mut self, tab_id: i32);

    /// Called when a tab closure is undone.
    fn tab_closure_undone(&mut self, tab_id: i32);

    /// Called when a tab closure is committed.
    fn tab_closure_committed(&mut self, tab_id: i32);

    /// Called when a tab is moved in the window.
    fn did_move_tab(&mut self, tab_id: i32, new_index: i32, current_index: i32);

    /// Called when user-initiated page navigation finishes on any candidate tab.
    fn on_did_finish_navigation(&mut self, tab_id: i32, page_transition: PageTransition);

    /// Called when users enter tab switcher.
    fn did_enter_tab_switcher(&mut self);
}
