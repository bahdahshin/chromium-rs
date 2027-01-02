// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/reporting/health/health_module.{h,cc}`.
//!
//! The C++ module posts every call to the delegate on a sequenced task runner
//! from the thread pool. Here the sequence is a [`SequencedTaskRunner`], and the
//! delegate is shared with `Arc<Mutex<_>>`, which the tasks capture. The
//! `base::WeakPtr` of the C++ is not needed: a task that outlives the module
//! keeps the delegate alive, and the last task to run drops it, which is what
//! the C++ `DeleteSoon` of the delegate does.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use chromium_proto::components::reporting::proto::synced::health::{
    ERPHealthData, HealthDataHistory,
};
use components_reporting_s2::health_module_delegate::{
    HealthCallback, HealthModuleDelegate, HealthModuleDelegateImpl,
};

use crate::sequenced_runner::SequencedTaskRunner;

/// The callback of [`HealthModule::get_health_data`]. It runs on the sequence,
/// so it must be `Send`.
pub type HealthDataCallback = Box<dyn FnOnce(ERPHealthData) + Send>;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `reporting::HealthModule`.
pub struct HealthModule<D: HealthModuleDelegateImpl + Send + 'static> {
    delegate: Arc<Mutex<HealthModuleDelegate<D>>>,
    task_runner: SequencedTaskRunner,
}

impl<D: HealthModuleDelegateImpl + Send + 'static> HealthModule<D> {
    /// `HealthModule::Create`: the delegate is wrapped into a
    /// [`HealthModuleDelegate`] and its `Init` runs on the sequence.
    pub fn create(implementation: D) -> Arc<Self> {
        let delegate = Arc::new(Mutex::new(HealthModuleDelegate::new(implementation)));
        let task_runner = SequencedTaskRunner::new();
        let init_delegate = Arc::clone(&delegate);
        task_runner.post_task(move || lock(&init_delegate).init());
        Arc::new(Self {
            delegate,
            task_runner,
        })
    }

    /// `PostHealthRecord`: queues `history` for the delegate.
    pub fn post_health_record(&self, history: HealthDataHistory) {
        let delegate = Arc::clone(&self.delegate);
        self.task_runner
            .post_task(move || lock(&delegate).post_health_record(history));
    }

    /// `GetHealthData`: queues a copy of the health data for `cb`.
    pub fn get_health_data(&self, cb: HealthDataCallback) {
        let delegate = Arc::clone(&self.delegate);
        self.task_runner.post_task(move || {
            let callback: HealthCallback = Box::new(cb);
            lock(&delegate).get_erp_health_data(callback);
        });
    }
}

impl<D: HealthModuleDelegateImpl + Send + 'static> Drop for HealthModule<D> {
    fn drop(&mut self) {
        // Destruct the delegate on the sequence, as the C++ DeleteSoon does.
        let delegate = Arc::clone(&self.delegate);
        self.task_runner.post_task(move || drop(delegate));
    }
}

/// `HealthModule::Recorder`: collects one history record, and posts it to the
/// module when it is dropped.
pub struct Recorder<D: HealthModuleDelegateImpl + Send + 'static> {
    history: HealthDataHistory,
    health_module: Option<Arc<HealthModule<D>>>,
}

impl<D: HealthModuleDelegateImpl + Send + 'static> Recorder<D> {
    /// `Recorder(scoped_refptr<HealthModule>)`: with no module, the recorder is
    /// inactive and nothing is posted. An active recorder is stamped with the
    /// time in seconds since the Epoch.
    pub fn new(health_module: Option<Arc<HealthModule<D>>>) -> Self {
        let mut history = HealthDataHistory::default();
        if health_module.is_some() {
            history.timestamp_seconds = Some(now_seconds());
        }
        Self {
            history,
            health_module,
        }
    }

    /// `operator bool`: whether the recorder has a module.
    pub fn is_active(&self) -> bool {
        self.health_module.is_some()
    }

    /// `operator*` and `operator->`: the history being recorded.
    pub fn history_mut(&mut self) -> &mut HealthDataHistory {
        &mut self.history
    }

    /// `operator*` and `operator->`: the history being recorded.
    pub fn history(&self) -> &HealthDataHistory {
        &self.history
    }
}

impl<D: HealthModuleDelegateImpl + Send + 'static> Drop for Recorder<D> {
    fn drop(&mut self) {
        if let Some(health_module) = self.health_module.take() {
            health_module.post_health_record(std::mem::take(&mut self.history));
        }
    }
}

/// `base::Time::Now().ToTimeT()`.
fn now_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| i64::try_from(elapsed.as_secs()).ok())
        .unwrap_or(0)
}
