// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/visited_url_ranking/internal/url_grouping/tab_event_tracker_impl.h`
//! and `.cc`.
//!
//! The C++ `Get()` of the feature parameters and `base::Time::Now()` read global
//! state. Here the feature list is passed to the constructor, and the time
//! comes from a [`Clock`].

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::time::{Clock, Time, TimeDelta};
use components_domain_reliability_s2::features::{
    GROUP_SUGGESTION_ENABLE_RECENTLY_OPENED, GROUP_SUGGESTION_ENABLE_SAME_ORIGIN,
    GROUP_SUGGESTION_ENABLE_TAB_SWITCHER_ONLY, GROUP_SUGGESTION_TRIGGER_CALCULATION_ON_PAGE_LOAD,
};
use ui_base_s1::page_transition_types::{page_transition_core_type_is, PageTransition};
use url_s2::gurl::GURL;

use crate::tab_event_tracker::{TabEventTracker, TabSelectionCause};

/// `kAndroidNativeNewTabPageURL`.
pub const ANDROID_NATIVE_NEW_TAB_PAGE_URL: &str = "chrome-native://newtab/";

/// `kSelectionTimeWindow`.
fn selection_time_window() -> TimeDelta {
    TimeDelta::from_minutes(10)
}

/// Whether `page_transition` has the `PAGE_TRANSITION_FROM_ADDRESS_BAR` flag:
/// `(page_transition & ui::PAGE_TRANSITION_FROM_ADDRESS_BAR) != 0`.
fn page_transition_has_from_address_bar(page_transition: PageTransition) -> bool {
    (page_transition & PageTransition::FROM_ADDRESS_BAR).bits() != 0
}

/// `TabEventTrackerImpl::TabSelection`.
#[derive(Clone, Debug, PartialEq)]
struct TabSelection {
    tab_id: i32,
    tab_selection_cause: TabSelectionCause,
    time: Time,
    /// Whether this selection has been committed to the tracker to store.
    committed: bool,
}

impl Default for TabSelection {
    /// `TabSelection()`: no tab, unknown cause, and not committed.
    fn default() -> Self {
        Self {
            tab_id: -1,
            tab_selection_cause: TabSelectionCause::Unknown,
            time: Time::default(),
            committed: false,
        }
    }
}

impl TabSelection {
    /// `TabSelection(tab_id, tab_selection_cause, time)`.
    fn new(tab_id: i32, tab_selection_cause: TabSelectionCause, time: Time) -> Self {
        Self {
            tab_id,
            tab_selection_cause,
            time,
            committed: false,
        }
    }
}

/// `visited_url_ranking::TabEventTrackerImpl`.
pub struct TabEventTrackerImpl {
    clock: Rc<dyn Clock>,
    tab_id_selection_map: BTreeMap<i32, Vec<TabSelection>>,
    closing_tabs: BTreeSet<i32>,
    current_selection: Option<TabSelection>,
    trigger_event_callback: Box<dyn Fn()>,
    invalidate_cache_callback: Box<dyn Fn()>,
    tab_switcher_trigger_only: bool,
    trigger_on_navigation: bool,
}

impl TabEventTrackerImpl {
    /// `TabEventTrackerImpl(trigger_event_callback, invalidate_cache_callback)`.
    /// The feature parameters are read from `features` once, as the C++ reads
    /// them once in its constructor.
    pub fn new(
        features: &FeatureList,
        clock: Rc<dyn Clock>,
        trigger_event_callback: Box<dyn Fn()>,
        invalidate_cache_callback: Box<dyn Fn()>,
    ) -> Self {
        let tab_switcher_trigger_only = GROUP_SUGGESTION_ENABLE_TAB_SWITCHER_ONLY.get(features);
        let trigger_on_navigation = GROUP_SUGGESTION_ENABLE_RECENTLY_OPENED.get(features)
            || GROUP_SUGGESTION_ENABLE_SAME_ORIGIN.get(features)
            || GROUP_SUGGESTION_TRIGGER_CALCULATION_ON_PAGE_LOAD.get(features);
        Self {
            clock,
            tab_id_selection_map: BTreeMap::new(),
            closing_tabs: BTreeSet::new(),
            current_selection: None,
            trigger_event_callback,
            invalidate_cache_callback,
            tab_switcher_trigger_only,
            trigger_on_navigation,
        }
    }

    /// `GetSelectedCount(tab_id)`: the number of selections of the tab in the
    /// last ten minutes. A closing tab has none.
    pub fn get_selected_count(&self, tab_id: i32) -> i32 {
        if !self.closing_tabs.contains(&tab_id) {
            if let Some(selection_list) = self.tab_id_selection_map.get(&tab_id) {
                let time_now = self.clock.now();
                let count = selection_list
                    .iter()
                    .filter(|selection| time_now - selection.time <= selection_time_window())
                    .count();
                return i32::try_from(count).unwrap_or(i32::MAX);
            }
        }
        0
    }
}

impl TabEventTracker for TabEventTrackerImpl {
    /// `DidAddTab(tab_id, tab_launch_type)`.
    fn did_add_tab(&mut self, _tab_id: i32, _tab_launch_type: i32) {
        // The cache could have suggestions without the opened tab, which may need
        // to be included.
        (self.invalidate_cache_callback)();
        if !self.tab_switcher_trigger_only {
            (self.trigger_event_callback)();
        }
    }

    /// `DidSelectTab(tab_id, url, tab_selection_cause, last_tab_id)`.
    fn did_select_tab(
        &mut self,
        tab_id: i32,
        url: &GURL,
        tab_selection_cause: TabSelectionCause,
        last_tab_id: i32,
    ) {
        self.current_selection = Some(TabSelection::new(
            tab_id,
            tab_selection_cause,
            self.clock.now(),
        ));
        if (tab_selection_cause != TabSelectionCause::FromUser
            && tab_selection_cause != TabSelectionCause::FromOmnibox)
            || last_tab_id == tab_id
            || url.spec() == ANDROID_NATIVE_NEW_TAB_PAGE_URL.as_bytes()
        {
            return;
        }
        if let Some(selection) = self.current_selection.as_mut() {
            selection.committed = true;
        }
        if let Some(selection) = self.current_selection.clone() {
            self.tab_id_selection_map
                .entry(tab_id)
                .or_default()
                .push(selection);
        }
        if !self.tab_switcher_trigger_only {
            (self.trigger_event_callback)();
        }
    }

    /// `WillCloseTab(tab_id)`.
    fn will_close_tab(&mut self, tab_id: i32) {
        self.closing_tabs.insert(tab_id);
    }

    /// `TabClosureUndone(tab_id)`.
    fn tab_closure_undone(&mut self, tab_id: i32) {
        self.closing_tabs.remove(&tab_id);
        // The cache could have suggestions without the reopened tab, which may need
        // to be included.
        (self.invalidate_cache_callback)();
    }

    /// `TabClosureCommitted(tab_id)`.
    fn tab_closure_committed(&mut self, tab_id: i32) {
        self.closing_tabs.remove(&tab_id);
        self.tab_id_selection_map.remove(&tab_id);
    }

    /// `DidMoveTab`: nothing to record.
    fn did_move_tab(&mut self, _tab_id: i32, _new_index: i32, _current_index: i32) {}

    /// `OnDidFinishNavigation(tab_id, page_transition)`.
    fn on_did_finish_navigation(&mut self, tab_id: i32, page_transition: PageTransition) {
        if !page_transition_core_type_is(page_transition, PageTransition::LINK)
            && !page_transition_core_type_is(page_transition, PageTransition::TYPED)
            && !page_transition_core_type_is(page_transition, PageTransition::AUTO_BOOKMARK)
            && !page_transition_has_from_address_bar(page_transition)
        {
            return;
        }
        if let Some(selection) = self.current_selection.as_mut() {
            if selection.tab_id == tab_id && !selection.committed {
                selection.committed = true;
                let committed = selection.clone();
                self.tab_id_selection_map
                    .entry(tab_id)
                    .or_default()
                    .push(committed);
            }
        }
        if !self.tab_switcher_trigger_only && self.trigger_on_navigation {
            (self.trigger_event_callback)();
        }
    }

    /// `DidEnterTabSwitcher()`.
    fn did_enter_tab_switcher(&mut self) {
        if self.tab_switcher_trigger_only {
            (self.trigger_event_callback)();
        }
    }
}
