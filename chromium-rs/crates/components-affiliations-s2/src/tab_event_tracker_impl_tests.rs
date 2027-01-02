// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `tab_event_tracker_impl`, with the inputs and expected values of
//! `tab_event_tracker_impl_unittest.cc`.

use std::cell::Cell;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::time::{Clock, TestClock, TimeDelta};
use components_domain_reliability_s2::features::GROUP_SUGGESTION_SERVICE;
use components_regional_capabilities_s1::url_env::UrlEnv;
use net_base_s1::registry_controlled_domain::RuleList;
use third_party_api::icu::Idna;
use ui_base_s1::page_transition_types::PageTransition;
use url_s2::gurl::GURL;

use crate::tab_event_tracker::{TabEventTracker, TabSelectionCause};
use crate::tab_event_tracker_impl::{TabEventTrackerImpl, ANDROID_NATIVE_NEW_TAB_PAGE_URL};

const TEST_URL: &str = "https://www.example1.com/";

/// The counters of the two callbacks of the tracker.
#[derive(Clone, Default)]
struct Counters {
    trigger: Rc<Cell<u32>>,
    invalidate: Rc<Cell<u32>>,
}

struct Fixture {
    features: FeatureList,
    clock: TestClock,
    counters: Counters,
    tracker: TabEventTrackerImpl,
}

impl Fixture {
    fn new(features: FeatureList) -> Self {
        let clock = TestClock::default();
        let counters = Counters::default();
        let tracker = make_tracker(&features, &clock, &counters);
        Self {
            features,
            clock,
            counters,
            tracker,
        }
    }

    /// Makes a new tracker with the current features, as the C++ tests do after
    /// they change the feature parameters.
    fn recreate(&mut self) {
        self.tracker = make_tracker(&self.features, &self.clock, &self.counters);
    }

    fn count(&self, selected_tab: i32) -> i32 {
        self.tracker.get_selected_count(selected_tab)
    }
}

fn make_tracker(
    features: &FeatureList,
    clock: &TestClock,
    counters: &Counters,
) -> TabEventTrackerImpl {
    let trigger = counters.trigger.clone();
    let invalidate = counters.invalidate.clone();
    TabEventTrackerImpl::new(
        features,
        Rc::new(clock.clone()) as Rc<dyn Clock>,
        Box::new(move || trigger.set(trigger.get() + 1)),
        Box::new(move || invalidate.set(invalidate.get() + 1)),
    )
}

fn default_features() -> FeatureList {
    FeatureList::default()
}

/// The IDNA support of these tests: a name that is not ASCII is not valid.
struct NoIdna;

impl Idna for NoIdna {
    fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
        None
    }
}

/// Parses `spec` as the C++ `GURL(spec)` does.
fn url(spec: &str) -> GURL {
    let idna = NoIdna;
    let suffixes = RuleList::new(&["com"], &[]);
    UrlEnv::new(&idna, &suffixes).gurl(spec.as_bytes())
}

#[test]
fn callback_called() {
    let mut fixture = Fixture::new(default_features());
    // DidAddTab should trigger both callbacks.
    fixture.tracker.did_add_tab(1, 0);
    assert_eq!(fixture.counters.invalidate.get(), 1);
    assert_eq!(fixture.counters.trigger.get(), 1);

    // DidSelectTab should only trigger the main event callback.
    fixture
        .tracker
        .did_select_tab(1, &url(TEST_URL), TabSelectionCause::FromUser, 2);
    assert_eq!(fixture.counters.trigger.get(), 2);
    assert_eq!(fixture.counters.invalidate.get(), 1);

    // TabClosureUndone should trigger invalidation.
    fixture.tracker.tab_closure_undone(1);
    assert_eq!(fixture.counters.invalidate.get(), 2);
}

#[test]
fn switched_count() {
    let mut fixture = Fixture::new(default_features());
    let tab1 = 1;
    let tab2 = 2;
    assert_eq!(fixture.count(tab1), 0);
    assert_eq!(fixture.count(tab2), 0);

    // Add does not change counts.
    fixture.tracker.did_add_tab(1, 0);
    assert_eq!(fixture.count(tab1), 0);
    assert_eq!(fixture.count(tab2), 0);

    // Move does not change counts.
    fixture.tracker.did_move_tab(1, 2, 3);
    assert_eq!(fixture.count(tab1), 0);
    assert_eq!(fixture.count(tab2), 0);

    // Selection with no current tab change does not change counts.
    fixture
        .tracker
        .did_select_tab(1, &url(TEST_URL), TabSelectionCause::FromUser, 1);
    assert_eq!(fixture.count(tab1), 0);
    assert_eq!(fixture.count(tab2), 0);

    fixture
        .tracker
        .did_select_tab(2, &url(TEST_URL), TabSelectionCause::FromUser, 1);
    assert_eq!(fixture.count(tab1), 0);
    assert_eq!(fixture.count(tab2), 1);

    fixture.tracker.did_enter_tab_switcher();
    assert_eq!(fixture.count(tab1), 0);
    assert_eq!(fixture.count(tab2), 1);

    fixture
        .tracker
        .did_select_tab(1, &url(TEST_URL), TabSelectionCause::FromUser, 2);
    assert_eq!(fixture.count(tab1), 1);
    assert_eq!(fixture.count(tab2), 1);
}

#[test]
fn switched_count_ignore_old_switch() {
    let mut fixture = Fixture::new(default_features());
    let tab1 = 1;
    let tab2 = 2;
    assert_eq!(fixture.count(tab1), 0);
    assert_eq!(fixture.count(tab2), 0);

    fixture
        .tracker
        .did_select_tab(1, &url(TEST_URL), TabSelectionCause::FromUser, 2);
    assert_eq!(fixture.count(tab1), 1);
    assert_eq!(fixture.count(tab2), 0);

    fixture.clock.advance(TimeDelta::from_minutes(6));
    fixture
        .tracker
        .did_select_tab(2, &url(TEST_URL), TabSelectionCause::FromUser, 1);
    assert_eq!(fixture.count(tab1), 1);
    assert_eq!(fixture.count(tab2), 1);

    fixture.clock.advance(TimeDelta::from_minutes(6));
    assert_eq!(fixture.count(tab1), 0);
    assert_eq!(fixture.count(tab2), 1);

    fixture.clock.advance(TimeDelta::from_minutes(6));
    assert_eq!(fixture.count(tab1), 0);
    assert_eq!(fixture.count(tab2), 0);
}

#[test]
fn switched_count_close_tab() {
    let mut fixture = Fixture::new(default_features());
    let tab1 = 1;
    let tab2 = 2;
    fixture
        .tracker
        .did_select_tab(2, &url(TEST_URL), TabSelectionCause::FromUser, 1);
    fixture
        .tracker
        .did_select_tab(1, &url(TEST_URL), TabSelectionCause::FromUser, 2);
    assert_eq!(fixture.count(tab1), 1);
    assert_eq!(fixture.count(tab2), 1);

    fixture.tracker.will_close_tab(1);
    assert_eq!(fixture.count(tab1), 0);
    assert_eq!(fixture.count(tab2), 1);

    fixture.tracker.tab_closure_committed(2);
    assert_eq!(fixture.count(tab1), 0);
    assert_eq!(fixture.count(tab2), 0);

    fixture.tracker.tab_closure_undone(1);
    assert_eq!(fixture.count(tab1), 1);
    assert_eq!(fixture.count(tab2), 0);
}

#[test]
fn switched_count_ignore_ntp() {
    let mut fixture = Fixture::new(default_features());
    let tab1 = 1;
    let tab2 = 2;
    assert_eq!(fixture.count(tab1), 0);
    assert_eq!(fixture.count(tab2), 0);

    let ntp = url(ANDROID_NATIVE_NEW_TAB_PAGE_URL);
    fixture
        .tracker
        .did_select_tab(1, &ntp, TabSelectionCause::FromUser, 2);
    fixture
        .tracker
        .did_select_tab(2, &ntp, TabSelectionCause::FromUser, 1);
    assert_eq!(fixture.count(tab1), 0);
    assert_eq!(fixture.count(tab2), 0);
}

#[test]
fn did_enter_tab_switcher() {
    let mut fixture = Fixture::new(default_features());
    fixture.tracker.did_enter_tab_switcher();
    assert_eq!(fixture.counters.trigger.get(), 0);

    let mut features = default_features();
    features.set_enabled(&GROUP_SUGGESTION_SERVICE, true);
    features.set_param(
        &GROUP_SUGGESTION_SERVICE,
        "group_suggestion_enable_tab_switcher_only",
        "true",
    );
    fixture.features = features;
    fixture.recreate();
    fixture.tracker.did_enter_tab_switcher();
    assert_eq!(fixture.counters.trigger.get(), 1);
}

#[test]
fn switched_count_ignore_types() {
    let mut fixture = Fixture::new(default_features());
    let tab1 = 1;
    let tab2 = 2;
    assert_eq!(fixture.count(tab1), 0);
    assert_eq!(fixture.count(tab2), 0);

    fixture
        .tracker
        .did_select_tab(1, &url(TEST_URL), TabSelectionCause::FromCloseActiveTab, 2);
    fixture
        .tracker
        .did_select_tab(2, &url(TEST_URL), TabSelectionCause::FromUndoClosure, 1);
    assert_eq!(fixture.count(tab1), 0);
    assert_eq!(fixture.count(tab2), 0);

    fixture
        .tracker
        .did_select_tab(1, &url(TEST_URL), TabSelectionCause::FromUser, 2);
    fixture
        .tracker
        .did_select_tab(2, &url(TEST_URL), TabSelectionCause::FromOmnibox, 1);
    assert_eq!(fixture.count(tab1), 1);
    assert_eq!(fixture.count(tab2), 1);
}

#[test]
fn on_did_finish_navigation_commits_selection() {
    let mut fixture = Fixture::new(default_features());
    let tab = 1;
    fixture.tracker.did_select_tab(
        tab,
        &url(TEST_URL),
        TabSelectionCause::FromCloseActiveTab,
        2,
    );
    assert_eq!(fixture.count(tab), 0);

    fixture
        .tracker
        .on_did_finish_navigation(tab, PageTransition::LINK);
    assert_eq!(fixture.count(tab), 1);

    fixture
        .tracker
        .on_did_finish_navigation(tab, PageTransition::LINK);
    assert_eq!(fixture.count(tab), 1);
}

#[test]
fn on_did_finish_navigation_ignore_navigation_types() {
    let mut fixture = Fixture::new(default_features());
    let tab = 1;
    fixture.tracker.did_select_tab(
        tab,
        &url(TEST_URL),
        TabSelectionCause::FromCloseActiveTab,
        2,
    );
    assert_eq!(fixture.count(tab), 0);

    fixture
        .tracker
        .on_did_finish_navigation(tab, PageTransition::RELOAD);
    assert_eq!(fixture.count(tab), 0);

    fixture
        .tracker
        .on_did_finish_navigation(tab, PageTransition::AUTO_SUBFRAME);
    assert_eq!(fixture.count(tab), 0);

    fixture
        .tracker
        .on_did_finish_navigation(tab, PageTransition::LINK | PageTransition::FROM_ADDRESS_BAR);
    assert_eq!(fixture.count(tab), 1);
}

#[test]
fn on_did_finish_navigation_no_repeat_commit() {
    let mut fixture = Fixture::new(default_features());
    let tab = 1;
    fixture
        .tracker
        .did_select_tab(tab, &url(TEST_URL), TabSelectionCause::FromUser, 2);
    assert_eq!(fixture.count(tab), 1);

    fixture
        .tracker
        .on_did_finish_navigation(tab, PageTransition::LINK);
    fixture
        .tracker
        .on_did_finish_navigation(tab, PageTransition::LINK);
    assert_eq!(fixture.count(tab), 1);
}

#[test]
fn on_did_finish_navigation_trigger_callback() {
    let mut features = default_features();
    // Reset heuristics so that Recently Opened heuristics is enabled.
    features.set_enabled(&GROUP_SUGGESTION_SERVICE, true);
    features.set_param(
        &GROUP_SUGGESTION_SERVICE,
        "group_suggestion_enable_recently_opened",
        "true",
    );
    let mut fixture = Fixture::new(features);
    let tab = 1;
    fixture.tracker.did_select_tab(
        tab,
        &url(TEST_URL),
        TabSelectionCause::FromCloseActiveTab,
        2,
    );
    assert_eq!(fixture.count(tab), 0);
    let before = fixture.counters.trigger.get();
    fixture
        .tracker
        .on_did_finish_navigation(tab, PageTransition::LINK);
    assert_eq!(fixture.counters.trigger.get(), before + 1);
}

#[test]
fn on_did_finish_navigation_not_trigger_callback() {
    let mut features = default_features();
    // Reset heuristics so that trigger calculation on navigation is enabled.
    features.set_enabled(&GROUP_SUGGESTION_SERVICE, true);
    features.set_param(
        &GROUP_SUGGESTION_SERVICE,
        "group_suggestion_trigger_calculation_on_page_load",
        "false",
    );
    let mut fixture = Fixture::new(features);
    let tab = 1;
    fixture.tracker.did_select_tab(
        tab,
        &url(TEST_URL),
        TabSelectionCause::FromCloseActiveTab,
        2,
    );
    assert_eq!(fixture.count(tab), 0);
    let before = fixture.counters.trigger.get();
    fixture
        .tracker
        .on_did_finish_navigation(tab, PageTransition::LINK);
    assert_eq!(fixture.counters.trigger.get(), before);
}
