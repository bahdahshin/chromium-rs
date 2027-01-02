// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/critical_actions/core/browser/critical_action_redirect_metrics_recorder.{h,cc}`.
//!
//! Records `CriticalActions.EventLoggedInRedirect.{RedirectType}.{ActionSource}`
//! for critical actions whose visit was later redirected away to another visit.
//!
//! The owner reports every visit and every critical action resolved to a visit.
//! Visits and actions may come in either order, so both are cached, in caches
//! with a capacity, until they can be matched.
//!
//! The C++ `base::LRUCache` has no port in `chromium-base`. [`LruCache`] is the
//! part of it that this file uses. Its entries are kept most recently used
//! first, and the caches are small, so a linear search is used.
//!
//! The histograms are recorded on the thread of the recorder, as
//! [`histograms`] returns them.

use std::collections::BTreeSet;

use chromium_base::metrics::Histograms;
use components_critical_actions_s1::critical_action_types::{ActionSource, ActionType};
use components_history_s1::url_row::{VisitId, INVALID_VISIT_ID};
use components_history_s2::history_types::VisitRow;
use components_page_load_metrics_s1::critical_action_metrics::action_source_to_histogram_suffix;
use ui_base_s1::page_transition_types::{page_transition_is_redirect, PageTransition};

thread_local! {
    /// The histograms of the thread, for the `UmaHistogram*` calls of this file.
    static HISTOGRAMS: Histograms = Histograms::default();
}

/// The histograms that this file records to. Clones share the samples.
pub fn histograms() -> Histograms {
    HISTOGRAMS.with(Clone::clone)
}

/// A capacity-limited cache that forgets its least recently used entry when
/// it is full. Like `base::LRUCache`, [`LruCache::put`] and
/// [`LruCache::get_mut`] make an entry the most recently used one, and
/// [`LruCache::peek`] does not.
#[derive(Debug)]
struct LruCache<K, V> {
    capacity: usize,
    /// The entries, the most recently used first.
    entries: Vec<(K, V)>,
}

impl<K: PartialEq, V> LruCache<K, V> {
    fn new(capacity: usize) -> Self {
        Self {
            capacity,
            entries: Vec::new(),
        }
    }

    /// The position of `key`.
    fn position(&self, key: &K) -> Option<usize> {
        self.entries.iter().position(|(k, _)| k == key)
    }

    /// Stores `value` under `key` as the most recently used entry. The entry
    /// of the same key is replaced. Otherwise, when the cache is full, the
    /// least recently used entry is dropped.
    fn put(&mut self, key: K, value: V) {
        if let Some(index) = self.position(&key) {
            self.entries.remove(index);
        } else if self.entries.len() >= self.capacity {
            self.entries.pop();
        }
        self.entries.insert(0, (key, value));
    }

    /// The value of `key`, without changing the order of the entries.
    fn peek(&self, key: &K) -> Option<&V> {
        self.position(key).map(|index| &self.entries[index].1)
    }

    /// The value of `key`, which becomes the most recently used entry.
    fn get_mut(&mut self, key: &K) -> Option<&mut V> {
        let index = self.position(key)?;
        let entry = self.entries.remove(index);
        self.entries.insert(0, entry);
        Some(&mut self.entries[0].1)
    }

    /// Removes the entry of `key`, and gives its value.
    fn erase(&mut self, key: &K) -> Option<V> {
        let index = self.position(key)?;
        Some(self.entries.remove(index).1)
    }

    /// Keeps the entries for which `keep` gives true.
    fn retain(&mut self, mut keep: impl FnMut(&K) -> bool) {
        self.entries.retain(|(key, _)| keep(key));
    }

    fn clear(&mut self) {
        self.entries.clear();
    }
}

/// `CriticalActionRedirectMetricsRecorder::RedirectType`. Its values are in
/// the histogram names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RedirectType {
    Server,
    Client,
}

/// `CriticalActionRedirectMetricsRecorder::VisitAction`: a critical action
/// logged on a visit, whose recording is deferred.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct VisitAction {
    action_source: ActionSource,
    action_type: ActionType,
}

/// `CriticalActionRedirectMetricsRecorder`.
#[derive(Debug)]
pub struct CriticalActionRedirectMetricsRecorder {
    /// The visits that have critical actions, but are not yet known to have
    /// been redirected. Maps a visit to the actions whose recording is
    /// deferred.
    visits_to_actions_cache: LruCache<VisitId, Vec<VisitAction>>,
    /// The visits known to have been redirected to another visit, whether or
    /// not they have critical actions yet. Maps a visit to its redirect type.
    visit_redirect_types: LruCache<VisitId, RedirectType>,
}

impl CriticalActionRedirectMetricsRecorder {
    /// `cache_capacity` is the maximum number of visits that each cache
    /// tracks.
    ///
    /// # Panics
    ///
    /// If `cache_capacity` is zero.
    pub fn new(cache_capacity: usize) -> Self {
        assert!(cache_capacity > 0, "the cache capacity must be positive");
        Self {
            visits_to_actions_cache: LruCache::new(cache_capacity),
            visit_redirect_types: LruCache::new(cache_capacity),
        }
    }

    /// `OnURLVisited`: called for every new visit. When the visit continues a
    /// redirect chain, its referring visit is marked as redirected, and the
    /// actions waiting on the referring visit are recorded.
    pub fn on_url_visited(&mut self, visit_row: &VisitRow) {
        let referring_visit_id = visit_row.referring_visit;
        let transition = visit_row.transition;
        if referring_visit_id == INVALID_VISIT_ID || !is_redirect_chain_continuation(transition) {
            return;
        }

        let redirect_type = if is_server_redirect(transition) {
            RedirectType::Server
        } else {
            RedirectType::Client
        };

        // Remember the redirect, so that the critical actions that arrive
        // for the referring visit later are recorded at once.
        self.visit_redirect_types
            .put(referring_visit_id, redirect_type);
        let Some(actions) = self
            .visits_to_actions_cache
            .peek(&referring_visit_id)
            .cloned()
        else {
            return;
        };
        for action in &actions {
            record_event_logged_in_redirect_histogram(
                redirect_type,
                action.action_source,
                action.action_type,
            );
        }
        self.visits_to_actions_cache.erase(&referring_visit_id);
    }

    /// `OnActionResolvedToVisit`: called for every critical action that is
    /// resolved to `visit_id`. Records the histogram when the visit is known
    /// to be redirected. Otherwise the action is kept until a redirect away
    /// from the visit is seen.
    pub fn on_action_resolved_to_visit(
        &mut self,
        visit_id: VisitId,
        source: ActionSource,
        action_type: ActionType,
    ) {
        if let Some(&redirect_type) = self.visit_redirect_types.peek(&visit_id) {
            record_event_logged_in_redirect_histogram(redirect_type, source, action_type);
            return;
        }

        // Recording is deferred for a visit that is not known to be
        // redirected yet, in case a later redirect hop from it is seen.
        let action = VisitAction {
            action_source: source,
            action_type,
        };
        if let Some(actions) = self.visits_to_actions_cache.get_mut(&visit_id) {
            actions.push(action);
        } else {
            self.visits_to_actions_cache.put(visit_id, vec![action]);
        }
    }

    /// `RemoveVisits`: drops the cached actions and redirect state of
    /// `visit_ids`, without recording anything.
    pub fn remove_visits(&mut self, visit_ids: &BTreeSet<VisitId>) {
        if visit_ids.is_empty() {
            return;
        }
        self.visits_to_actions_cache
            .retain(|visit_id| !visit_ids.contains(visit_id));
        self.visit_redirect_types
            .retain(|visit_id| !visit_ids.contains(visit_id));
    }

    /// `Clear`: drops all the cached visits and actions, without recording
    /// anything.
    pub fn clear(&mut self) {
        self.visits_to_actions_cache.clear();
        self.visit_redirect_types.clear();
    }
}

/// `IsRedirectChainStart`.
fn is_redirect_chain_start(transition: PageTransition) -> bool {
    (transition & PageTransition::CHAIN_START).bits() != 0
}

/// `IsRedirectChainContinuation`.
fn is_redirect_chain_continuation(transition: PageTransition) -> bool {
    page_transition_is_redirect(transition) && !is_redirect_chain_start(transition)
}

/// `IsServerRedirect`.
fn is_server_redirect(transition: PageTransition) -> bool {
    (transition & PageTransition::SERVER_REDIRECT).bits() != 0
}

/// `RecordEventLoggedInRedirectHistogram`.
fn record_event_logged_in_redirect_histogram(
    redirect_type: RedirectType,
    source: ActionSource,
    action_type: ActionType,
) {
    let redirect_type_suffix = match redirect_type {
        RedirectType::Server => "ServerRedirect",
        RedirectType::Client => "ClientRedirect",
    };
    histograms().record(
        &format!(
            "CriticalActions.EventLoggedInRedirect.{}.{}",
            redirect_type_suffix,
            action_source_to_histogram_suffix(source)
        ),
        action_type as i64,
    );
}
