// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/delegating_provider.{h,cc}`.
//!
//! `DelegatingProvider` is a [`MetricsProvider`] that forwards each call to
//! the providers registered with it, in the order they were registered.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::time::TimeTicks;
use chromium_proto::third_party::metrics_proto::chrome_user_metrics_extension::ChromeUserMetricsExtension;
use chromium_proto::third_party::metrics_proto::system_profile::SystemProfileProto;
use components_metrics_s1::metrics_provider::{HistogramSnapshotManager, MetricsProvider};

/// `base::BarrierClosure`: returns a closure that, once it has been called
/// `count` times, runs `done`. A count of zero runs `done` at once, as the C++
/// does, and returns a closure that does nothing.
fn barrier_closure(count: usize, done: Box<dyn FnOnce()>) -> Rc<dyn Fn()> {
    if count == 0 {
        done();
        return Rc::new(|| {});
    }
    let left = Cell::new(count);
    let done = RefCell::new(Some(done));
    Rc::new(move || {
        let remaining = left.get().saturating_sub(1);
        left.set(remaining);
        if remaining == 0 {
            // Taken out so that `done` runs with no borrow held.
            let done = done.borrow_mut().take();
            if let Some(done) = done {
                done();
            }
        }
    })
}

/// `metrics::DelegatingProvider`: a provider that manages other providers.
#[derive(Default)]
pub struct DelegatingProvider {
    emitted: bool,
    metrics_providers: Vec<Box<dyn MetricsProvider>>,
}

impl DelegatingProvider {
    /// `DelegatingProvider::DelegatingProvider()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `DelegatingProvider::RegisterMetricsProvider`: adds a provider that
    /// later calls are forwarded to.
    pub fn register_metrics_provider(&mut self, provider: Box<dyn MetricsProvider>) {
        self.metrics_providers.push(provider);
    }

    /// `DelegatingProvider::GetProviders`: the registered providers.
    pub fn get_providers(&self) -> &[Box<dyn MetricsProvider>] {
        &self.metrics_providers
    }
}

impl MetricsProvider for DelegatingProvider {
    fn emitted(&self) -> bool {
        self.emitted
    }

    fn set_emitted(&mut self, emitted: bool) {
        self.emitted = emitted;
    }

    fn init(&mut self) {
        for provider in &mut self.metrics_providers {
            provider.init();
        }
    }

    fn async_init(&mut self, done_callback: Box<dyn FnOnce()>) {
        let barrier = barrier_closure(self.metrics_providers.len(), done_callback);
        for provider in &mut self.metrics_providers {
            let barrier = barrier.clone();
            provider.async_init(Box::new(move || barrier()));
        }
    }

    fn on_did_create_metrics_log(&mut self) {
        for provider in &mut self.metrics_providers {
            provider.on_did_create_metrics_log();
        }
    }

    fn on_recording_enabled(&mut self) {
        for provider in &mut self.metrics_providers {
            provider.on_recording_enabled();
        }
    }

    fn on_recording_disabled(&mut self) {
        for provider in &mut self.metrics_providers {
            provider.on_recording_disabled();
        }
    }

    fn on_client_state_cleared(&mut self) {
        for provider in &mut self.metrics_providers {
            provider.on_client_state_cleared();
        }
    }

    fn on_app_enter_background(&mut self) {
        for provider in &mut self.metrics_providers {
            provider.on_app_enter_background();
        }
    }

    fn on_page_load_started(&mut self) {
        for provider in &mut self.metrics_providers {
            provider.on_page_load_started();
        }
    }

    /// # Panics
    ///
    /// Always panics, as the C++ `NOTREACHED()` does: the independent metrics
    /// are collected separately for each provider.
    fn has_independent_metrics(&mut self) -> bool {
        panic!("DelegatingProvider::HasIndependentMetrics is not called: the metrics are collected for each provider");
    }

    /// # Panics
    ///
    /// Always panics, as the C++ `NOTREACHED()` does:
    /// [`MetricsProvider::provide_system_profile_metrics_with_log_creation_time`]
    /// must be called instead.
    fn provide_system_profile_metrics(&mut self, _system_profile_proto: &mut SystemProfileProto) {
        panic!("DelegatingProvider::ProvideSystemProfileMetrics is not called: use ProvideSystemProfileMetricsWithLogCreationTime");
    }

    fn provide_system_profile_metrics_with_log_creation_time(
        &mut self,
        log_creation_time: TimeTicks,
        system_profile_proto: &mut SystemProfileProto,
    ) {
        for provider in &mut self.metrics_providers {
            provider.provide_system_profile_metrics_with_log_creation_time(
                log_creation_time,
                system_profile_proto,
            );
        }
    }

    fn has_previous_session_data(&mut self) -> bool {
        // All providers are asked, not only until the first true, in case
        // they do setup work for the later RecordInitialHistogramSnapshots().
        let mut has_stability_metrics = false;
        for provider in &mut self.metrics_providers {
            let has = provider.has_previous_session_data();
            has_stability_metrics |= has;
        }
        has_stability_metrics
    }

    fn provide_previous_session_data(&mut self, uma_proto: &mut ChromeUserMetricsExtension) {
        for provider in &mut self.metrics_providers {
            provider.provide_previous_session_data(uma_proto);
        }
    }

    fn provide_current_session_data(&mut self, uma_proto: &mut ChromeUserMetricsExtension) {
        for provider in &mut self.metrics_providers {
            provider.provide_current_session_data(uma_proto);
        }
    }

    fn provide_current_session_ukm_data(&mut self) {
        for provider in &mut self.metrics_providers {
            provider.provide_current_session_ukm_data();
        }
    }

    fn clear_saved_stability_metrics(&mut self) {
        for provider in &mut self.metrics_providers {
            provider.clear_saved_stability_metrics();
        }
    }

    fn record_histogram_snapshots(&mut self, snapshot_manager: &mut dyn HistogramSnapshotManager) {
        for provider in &mut self.metrics_providers {
            provider.record_histogram_snapshots(&mut *snapshot_manager);
        }
    }

    fn record_initial_histogram_snapshots(
        &mut self,
        snapshot_manager: &mut dyn HistogramSnapshotManager,
    ) {
        for provider in &mut self.metrics_providers {
            provider.record_initial_histogram_snapshots(&mut *snapshot_manager);
        }
    }
}
