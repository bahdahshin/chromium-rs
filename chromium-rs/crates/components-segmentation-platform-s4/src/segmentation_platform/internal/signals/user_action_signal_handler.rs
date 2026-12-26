// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/signals/user_action_signal_handler.{h,cc}`.
//!
//! `base::AddActionCallback`, `base::RemoveActionCallback` and
//! `base::GetRecordActionTaskRunner` are not in chromium-base. The caller
//! supplies them as a [`UserActionRecorder`]. `base::HashMetricName` is taken
//! as a [`MetricNameHasher`].

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;
use chromium_base::time::TimeTicks;
use chromium_proto::components::segmentation_platform::public::proto::types::SignalType;
use components_segmentation_platform_s1::internal::database::ukm_types::UmaMetricEntry;
use components_segmentation_platform_s1::internal::metadata::metadata_writer::MetricNameHasher;
use components_segmentation_platform_s2::internal::database::signal_database::SignalDatabase;
use components_segmentation_platform_s2::internal::database::ukm_database::UkmDatabase;

use crate::system_clock::now as time_now;

/// `base::ActionCallback`: called with the name of the user action and the
/// time it happened. Compared by identity, as `RemoveActionCallback` does.
pub type ActionCallback = Rc<dyn Fn(&str, TimeTicks)>;

/// The user action recording of `base`: the action callbacks, and whether
/// recording runs at all (`base::GetRecordActionTaskRunner()` is not null).
pub trait UserActionRecorder {
    /// True when `base::GetRecordActionTaskRunner()` is not null.
    fn has_record_action_task_runner(&self) -> bool;

    /// `base::AddActionCallback`.
    fn add_action_callback(&self, callback: ActionCallback);

    /// `base::RemoveActionCallback`.
    fn remove_action_callback(&self, callback: &ActionCallback);
}

/// `UserActionSignalHandler::Observer`.
pub trait UserActionSignalHandlerObserver {
    /// Called when a user action tracked by segmentation platform is written
    /// to the database.
    fn on_user_action(&self, user_action: &str, action_time: TimeTicks);
}

/// The state that the callbacks reach through a `Weak`.
struct Shared {
    /// The observers, kept apart from `state` so that they run without a
    /// borrow of the state.
    observers: ObserverList<dyn UserActionSignalHandlerObserver>,
    /// The callback registered with the user action recording.
    action_callback: ActionCallback,
    state: RefCell<State>,
}

struct State {
    profile_id: String,
    /// The database storing relevant user actions.
    db: Rc<RefCell<dyn SignalDatabase>>,
    ukm_db: Option<Rc<RefCell<dyn UkmDatabase>>>,
    recorder: Rc<dyn UserActionRecorder>,
    hasher: Rc<dyn MetricNameHasher>,
    /// The user action hashes relevant to segmentation platform. Everything
    /// else is filtered out.
    user_actions: BTreeSet<u64>,
    /// Whether or not the segmentation platform should record metrics events.
    metrics_enabled: bool,
}

/// `UserActionSignalHandler`: persists the relevant user actions.
pub struct UserActionSignalHandler {
    shared: Rc<Shared>,
}

impl UserActionSignalHandler {
    /// `UserActionSignalHandler(profile_id, signal_database, ukm_db)`, with
    /// the recorder and the hasher of the names that the C++ takes from base.
    /// `ukm_db` can be `None`, as the C++ null pointer.
    pub fn new(
        profile_id: &str,
        signal_database: Rc<RefCell<dyn SignalDatabase>>,
        ukm_db: Option<Rc<RefCell<dyn UkmDatabase>>>,
        recorder: Rc<dyn UserActionRecorder>,
        hasher: Rc<dyn MetricNameHasher>,
    ) -> Self {
        let shared = Rc::new_cyclic(|weak: &Weak<Shared>| {
            let weak = weak.clone();
            let action_callback: ActionCallback = Rc::new(move |user_action, action_time| {
                if let Some(shared) = weak.upgrade() {
                    on_user_action(&shared, user_action, action_time);
                }
            });
            Shared {
                observers: ObserverList::default(),
                action_callback,
                state: RefCell::new(State {
                    profile_id: profile_id.to_string(),
                    db: signal_database,
                    ukm_db,
                    recorder,
                    hasher,
                    user_actions: BTreeSet::new(),
                    metrics_enabled: false,
                }),
            }
        });
        UserActionSignalHandler { shared }
    }

    /// `SetRelevantUserActions`: the user actions to keep.
    pub fn set_relevant_user_actions(&mut self, user_actions: BTreeSet<u64>) {
        self.shared.state.borrow_mut().user_actions = user_actions;
    }

    /// `EnableMetrics`: registers or unregisters the action callback. This can
    /// be called before the relevant user actions are known. Nothing happens
    /// when user action recording is not available.
    pub fn enable_metrics(&mut self, enable_metrics: bool) {
        let recorder = {
            let mut state = self.shared.state.borrow_mut();
            if state.metrics_enabled == enable_metrics
                || !state.recorder.has_record_action_task_runner()
            {
                return;
            }
            state.metrics_enabled = enable_metrics;
            state.recorder.clone()
        };

        // As an optimization, the callback is unregistered when metrics are
        // disabled.
        if enable_metrics {
            recorder.add_action_callback(self.shared.action_callback.clone());
        } else {
            recorder.remove_action_callback(&self.shared.action_callback);
        }
    }

    /// `AddObserver`. Adding an observer again has no effect.
    pub fn add_observer(&mut self, observer: &Rc<dyn UserActionSignalHandlerObserver>) {
        self.shared.observers.add(observer);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&mut self, observer: &Rc<dyn UserActionSignalHandlerObserver>) {
        self.shared.observers.remove(observer);
    }
}

impl Drop for UserActionSignalHandler {
    /// `~UserActionSignalHandler`: the observers must be gone, and the action
    /// callback is unregistered when metrics are on.
    fn drop(&mut self) {
        debug_assert!(self.shared.observers.is_empty());
        let (metrics_enabled, recorder) = {
            let state = self.shared.state.borrow();
            (state.metrics_enabled, state.recorder.clone())
        };
        if metrics_enabled && recorder.has_record_action_task_runner() {
            recorder.remove_action_callback(&self.shared.action_callback);
        }
    }
}

/// `OnUserAction`: writes a relevant user action to the database, and to the
/// UKM database when there is one.
fn on_user_action(shared: &Rc<Shared>, user_action: &str, action_time: TimeTicks) {
    let (db, ukm_db, profile_id, user_action_hash, relevant) = {
        let state = shared.state.borrow();
        debug_assert!(state.metrics_enabled);
        let user_action_hash = state.hasher.hash_metric_name(user_action);
        let relevant = state.user_actions.contains(&user_action_hash);
        (
            state.db.clone(),
            state.ukm_db.clone(),
            state.profile_id.clone(),
            user_action_hash,
            relevant,
        )
    };
    if !relevant {
        return;
    }

    let weak = Rc::downgrade(shared);
    let action = user_action.to_string();
    db.borrow_mut().write_sample(
        SignalType::USER_ACTION,
        user_action_hash,
        None,
        Box::new(move |success| {
            if let Some(shared) = weak.upgrade() {
                on_sample_written(&shared, &action, action_time, success);
            }
        }),
    );

    if let Some(ukm_db) = ukm_db {
        ukm_db.borrow_mut().add_uma_metric(
            &profile_id,
            &UmaMetricEntry {
                r#type: SignalType::USER_ACTION,
                name_hash: user_action_hash,
                time: time_now(),
                value: 0,
            },
        );
    }
}

/// `OnSampleWritten`: tells the observers about an action that was written.
fn on_sample_written(
    shared: &Rc<Shared>,
    user_action: &str,
    action_time: TimeTicks,
    success: bool,
) {
    if !success {
        return;
    }
    shared
        .observers
        .notify(|observer| observer.on_user_action(user_action, action_time));
}

#[cfg(test)]
mod tests;
