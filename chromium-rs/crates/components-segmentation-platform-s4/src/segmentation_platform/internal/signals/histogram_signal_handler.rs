// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/signals/histogram_signal_handler.{h,cc}`.
//!
//! The C++ `base::WeakPtr` of the callbacks is a `Weak` of the shared state.
//! A callback whose handler is gone does nothing, as it does in C++.
//!
//! `base::StatisticsRecorder` is not in chromium-base. The caller supplies it
//! as a [`HistogramSampleRecorder`].

use std::any::Any;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;
use chromium_proto::components::segmentation_platform::public::proto::types::SignalType;
use components_segmentation_platform_s1::internal::database::ukm_types::UmaMetricEntry;
use components_segmentation_platform_s2::internal::database::signal_database::SignalDatabase;
use components_segmentation_platform_s2::internal::database::ukm_database::UkmDatabase;

use crate::system_clock::now as time_now;

/// `HistogramSignalHandler::RelevantHistograms`: the histogram names with
/// their signal types.
pub type RelevantHistograms = BTreeSet<(String, SignalType)>;

/// `base::StatisticsRecorder::ScopedHistogramSampleObserver`. The observation
/// lasts while this handle is alive: dropping it stops the observation.
pub type ScopedHistogramSampleObserver = Box<dyn Any>;

/// `HistogramSampleCallback`: called with the histogram name, its name hash
/// and the sample.
pub type HistogramSampleCallback = Rc<dyn Fn(&str, u64, i32)>;

/// Stand-in for `base::StatisticsRecorder`, which is not in chromium-base.
/// Samples of the histogram are passed to the callback, which runs on the
/// thread that records the sample.
pub trait HistogramSampleRecorder {
    /// `ScopedHistogramSampleObserver(histogram_name, callback)`.
    fn add_histogram_sample_observer(
        &self,
        histogram_name: &str,
        callback: HistogramSampleCallback,
    ) -> ScopedHistogramSampleObserver;
}

/// `HistogramSignalHandler::Observer`.
pub trait HistogramSignalHandlerObserver {
    /// Called when a histogram signal tracked by segmentation platform is
    /// updated and written to the database.
    fn on_histogram_signal_updated(&self, histogram_name: &str, sample: i32);
}

/// The state that the callbacks reach through a `Weak`.
struct Shared {
    /// The observers, kept apart from `state` so that they run without a
    /// borrow of the state.
    observers: ObserverList<dyn HistogramSignalHandlerObserver>,
    state: RefCell<State>,
}

struct State {
    profile_id: String,
    /// The database storing relevant histogram samples.
    db: Rc<RefCell<dyn SignalDatabase>>,
    ukm_db: Option<Rc<RefCell<dyn UkmDatabase>>>,
    recorder: Rc<dyn HistogramSampleRecorder>,
    /// Whether or not the segmentation platform should record metrics events.
    metrics_enabled: bool,
    /// The histogram names being listened to, with their observations.
    histogram_observers: BTreeMap<(String, SignalType), ScopedHistogramSampleObserver>,
}

/// `HistogramSignalHandler`: listens to histogram sample collection events and
/// persists them to the internal database for future processing.
pub struct HistogramSignalHandler {
    shared: Rc<Shared>,
}

impl HistogramSignalHandler {
    /// `HistogramSignalHandler(profile_id, signal_database, ukm_db)`. `ukm_db`
    /// can be `None`, as the C++ null pointer.
    pub fn new(
        profile_id: &str,
        signal_database: Rc<RefCell<dyn SignalDatabase>>,
        ukm_db: Option<Rc<RefCell<dyn UkmDatabase>>>,
        recorder: Rc<dyn HistogramSampleRecorder>,
    ) -> Self {
        HistogramSignalHandler {
            shared: Rc::new(Shared {
                observers: ObserverList::default(),
                state: RefCell::new(State {
                    profile_id: profile_id.to_string(),
                    db: signal_database,
                    ukm_db,
                    recorder,
                    metrics_enabled: false,
                    histogram_observers: BTreeMap::new(),
                }),
            }),
        }
    }

    /// `SetRelevantHistograms`: listens to the histograms in `histograms`, and
    /// stops listening to the others.
    pub fn set_relevant_histograms(&mut self, histograms: &RelevantHistograms) {
        let shared = &self.shared;
        // The observations that are no longer relevant are dropped after the
        // borrow ends, as dropping an observation can run code.
        let (removed, recorder, new_pairs) = {
            let mut state = shared.state.borrow_mut();
            let mut removed = Vec::new();
            let keys: Vec<(String, SignalType)> =
                state.histogram_observers.keys().cloned().collect();
            for key in keys {
                if !histograms.contains(&key) {
                    if let Some(observer) = state.histogram_observers.remove(&key) {
                        removed.push(observer);
                    }
                }
            }
            let new_pairs: Vec<(String, SignalType)> = histograms
                .iter()
                .filter(|pair| !state.histogram_observers.contains_key(*pair))
                .cloned()
                .collect();
            (removed, state.recorder.clone(), new_pairs)
        };
        drop(removed);

        for pair in new_pairs {
            let (histogram_name, signal_type) = pair.clone();
            let weak: Weak<Shared> = Rc::downgrade(shared);
            let callback: HistogramSampleCallback =
                Rc::new(move |name: &str, name_hash, sample| {
                    if let Some(shared) = weak.upgrade() {
                        on_histogram_sample(&shared, signal_type, name, name_hash, sample);
                    }
                });
            let observer = recorder.add_histogram_sample_observer(&histogram_name, callback);
            shared
                .state
                .borrow_mut()
                .histogram_observers
                .insert(pair, observer);
        }
    }

    /// `EnableMetrics`: enables or disables metrics collection.
    pub fn enable_metrics(&mut self, enable_metrics: bool) {
        let mut state = self.shared.state.borrow_mut();
        if state.metrics_enabled == enable_metrics {
            return;
        }
        state.metrics_enabled = enable_metrics;
    }

    /// `AddObserver`. Adding an observer again has no effect.
    pub fn add_observer(&mut self, observer: &Rc<dyn HistogramSignalHandlerObserver>) {
        self.shared.observers.add(observer);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&mut self, observer: &Rc<dyn HistogramSignalHandlerObserver>) {
        self.shared.observers.remove(observer);
    }
}

impl Drop for HistogramSignalHandler {
    /// `~HistogramSignalHandler`: the observers are removed before the handler
    /// is destroyed.
    fn drop(&mut self) {
        debug_assert!(self.shared.observers.is_empty());
    }
}

/// `OnHistogramSample`: writes a sample of a relevant histogram to the
/// database, and to the UKM database when there is one.
fn on_histogram_sample(
    shared: &Rc<Shared>,
    signal_type: SignalType,
    histogram_name: &str,
    name_hash: u64,
    sample: i32,
) {
    let (db, ukm_db, profile_id) = {
        let state = shared.state.borrow();
        if !state.metrics_enabled {
            return;
        }
        (
            state.db.clone(),
            state.ukm_db.clone(),
            state.profile_id.clone(),
        )
    };

    let weak = Rc::downgrade(shared);
    let name = histogram_name.to_string();
    db.borrow_mut().write_sample(
        signal_type,
        name_hash,
        Some(sample),
        Box::new(move |success| {
            if let Some(shared) = weak.upgrade() {
                on_sample_written(&shared, &name, sample, success);
            }
        }),
    );

    if let Some(ukm_db) = ukm_db {
        ukm_db.borrow_mut().add_uma_metric(
            &profile_id,
            &UmaMetricEntry {
                r#type: signal_type,
                name_hash,
                time: time_now(),
                value: sample,
            },
        );
    }
}

/// `OnSampleWritten`: tells the observers about a sample that was written.
fn on_sample_written(shared: &Rc<Shared>, histogram_name: &str, sample: i32, success: bool) {
    if !success {
        return;
    }
    shared
        .observers
        .notify(|observer| observer.on_histogram_signal_updated(histogram_name, sample));
}

#[cfg(test)]
mod tests;
