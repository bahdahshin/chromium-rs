// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/metrics_provider.{h,cc}`.
//!
//! The C++ class is a base class with virtual methods. Here it is a trait with
//! default methods that do what the C++ defaults do. A provider stores the
//! `emitted_` flag itself and returns it from [`MetricsProvider::emitted`] and
//! [`MetricsProvider::set_emitted`].

use chromium_base::time::TimeTicks;
use chromium_proto::third_party::metrics_proto::chrome_user_metrics_extension::ChromeUserMetricsExtension;
use chromium_proto::third_party::metrics_proto::system_profile::SystemProfileProto;

/// Stands for `base::HistogramSnapshotManager`, which no crate of this port
/// has. This crate only passes the manager on to providers and never calls
/// it, so the trait has no methods.
pub trait HistogramSnapshotManager {}

/// A source of metrics for a log. Each method has the default that the C++
/// base class has.
pub trait MetricsProvider {
    /// The C++ `emitted_` member: whether [`MetricsProvider::provide_histograms`]
    /// emitted histograms in [`MetricsProvider::on_did_create_metrics_log`].
    fn emitted(&self) -> bool;

    /// Sets the C++ `emitted_` member.
    fn set_emitted(&mut self, emitted: bool);

    /// Called after initialization of MetricsService and field trials.
    fn init(&mut self) {}

    /// Called during service initialization to allow the provider to start
    /// any async initialization tasks. The default runs `done_callback` at
    /// once.
    fn async_init(&mut self, done_callback: Box<dyn FnOnce()>) {
        done_callback();
    }

    /// Called by `on_did_create_metrics_log` to provide histograms. Returns
    /// whether histograms were emitted successfully. The default returns true.
    fn provide_histograms(&mut self) -> bool {
        true
    }

    /// Called when a new MetricsLog is created. Stores the result of
    /// [`MetricsProvider::provide_histograms`] in `emitted`.
    fn on_did_create_metrics_log(&mut self) {
        let emitted = self.provide_histograms();
        self.set_emitted(emitted);
    }

    /// Called when metrics recording has been enabled.
    fn on_recording_enabled(&mut self) {}

    /// Called when metrics recording has been disabled.
    fn on_recording_disabled(&mut self) {}

    /// Called when metrics client identifiers have been reset.
    fn on_client_state_cleared(&mut self) {}

    /// Called when the application is going into background mode.
    fn on_app_enter_background(&mut self) {}

    /// Called when a document first starts loading.
    fn on_page_load_started(&mut self) {}

    /// Returns whether there are "independent" metrics that can be retrieved
    /// with a call to [`MetricsProvider::provide_independent_metrics`].
    fn has_independent_metrics(&mut self) -> bool {
        false
    }

    /// Provides a complete and independent uma proto and metrics for
    /// uploading. The default is not valid: a provider that returns true from
    /// [`MetricsProvider::has_independent_metrics`] must override it.
    ///
    /// # Panics
    ///
    /// Panics, as the C++ `NOTREACHED()` does, when the method is not
    /// overridden. Either `has_independent_metrics` was overridden without
    /// this method, or the method was called without checking
    /// `has_independent_metrics` first.
    fn provide_independent_metrics(
        &mut self,
        _serialize_log_callback: Box<dyn FnOnce()>,
        _done_callback: Box<dyn FnOnce(bool)>,
        _uma_proto: &mut ChromeUserMetricsExtension,
        _snapshot_manager: &mut dyn HistogramSnapshotManager,
    ) {
        panic!("provide_independent_metrics called on a provider without independent metrics");
    }

    /// Provides additional metrics into the system profile. Should not be
    /// called directly by services. Do not log histograms within this
    /// function.
    fn provide_system_profile_metrics(&mut self, _system_profile_proto: &mut SystemProfileProto) {}

    /// Provides additional metrics into the system profile. The default calls
    /// [`MetricsProvider::provide_system_profile_metrics`] and ignores
    /// `log_creation_time`.
    fn provide_system_profile_metrics_with_log_creation_time(
        &mut self,
        _log_creation_time: TimeTicks,
        system_profile_proto: &mut SystemProfileProto,
    ) {
        self.provide_system_profile_metrics(system_profile_proto);
    }

    /// Called once at startup to see whether this provider has critical data
    /// to provide about the previous session. The default returns false.
    fn has_previous_session_data(&mut self) -> bool {
        false
    }

    /// Called when building a log about the previous session. The default
    /// provides the stability metrics into the system profile of `uma_proto`.
    fn provide_previous_session_data(&mut self, uma_proto: &mut ChromeUserMetricsExtension) {
        let system_profile = uma_proto
            .system_profile
            .get_or_insert_with(Default::default);
        self.provide_stability_metrics(system_profile);
    }

    /// Called when building a log about the current session. The default
    /// provides the stability metrics, then calls
    /// [`MetricsProvider::provide_histograms`] if nothing was emitted yet.
    fn provide_current_session_data(&mut self, uma_proto: &mut ChromeUserMetricsExtension) {
        let system_profile = uma_proto
            .system_profile
            .get_or_insert_with(Default::default);
        self.provide_stability_metrics(system_profile);

        if !self.emitted() {
            self.provide_histograms();
        }
    }

    /// Called when building a UKM log about the current session. The default
    /// does nothing.
    fn provide_current_session_ukm_data(&mut self) {}

    /// Provides additional stability metrics. The default does nothing.
    fn provide_stability_metrics(&mut self, _system_profile_proto: &mut SystemProfileProto) {}

    /// Called to indicate that saved stability prefs should be cleared. The
    /// default does nothing.
    fn clear_saved_stability_metrics(&mut self) {}

    /// Called during regular collection to explicitly load histogram
    /// snapshots. The default does nothing.
    fn record_histogram_snapshots(&mut self, _snapshot_manager: &mut dyn HistogramSnapshotManager) {
    }

    /// Called during collection of initial metrics to explicitly load
    /// histogram snapshots. The default does nothing.
    fn record_initial_histogram_snapshots(
        &mut self,
        _snapshot_manager: &mut dyn HistogramSnapshotManager,
    ) {
    }
}
