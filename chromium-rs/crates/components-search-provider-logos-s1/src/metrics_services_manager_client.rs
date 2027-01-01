// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/metrics_services_manager/metrics_services_manager_client.h`:
//! the interface that the embedder implements for the metrics services.
//!
//! The classes that the methods return are in other slices, so they are
//! associated types.

use std::rc::Rc;

use chromium_base::feature::Feature;

/// `metrics_services_manager::kOffloadUpdateRunningServicesWin`. The feature
/// is defined in `metrics_services_manager.cc`, and is disabled by default.
pub static OFFLOAD_UPDATE_RUNNING_SERVICES_WIN: Feature = Feature {
    name: "OffloadUpdateRunningServicesWin",
    enabled_by_default: false,
};

/// `metrics_services_manager::MetricsServicesManagerClient`.
pub trait MetricsServicesManagerClient {
    /// `metrics::MetricsServiceClient`, from `metrics/`.
    type MetricsServiceClient: ?Sized;
    /// `variations::VariationsService`.
    type VariationsService: ?Sized;
    /// `variations::SyntheticTrialRegistry`.
    type SyntheticTrialRegistry: ?Sized;
    /// `metrics::MetricsStateManager`.
    type MetricsStateManager: ?Sized;
    /// `metrics::EnabledStateProvider`.
    type EnabledStateProvider: ?Sized;
    /// `network::SharedURLLoaderFactory`.
    type SharedUrlLoaderFactory: ?Sized;

    fn create_variations_service(&mut self) -> Box<Self::VariationsService>;

    fn create_metrics_service_client(
        &mut self,
        synthetic_trial_registry: &mut Self::SyntheticTrialRegistry,
    ) -> Box<Self::MetricsServiceClient>;

    /// Returns `None` where the C++ returns a null pointer.
    fn get_metrics_state_manager(&mut self) -> Option<&mut Self::MetricsStateManager>;

    fn get_url_loader_factory(&mut self) -> Rc<Self::SharedUrlLoaderFactory>;

    fn get_enabled_state_provider(&self) -> &Self::EnabledStateProvider;

    fn is_off_the_record_session_active(&self) -> bool;

    /// The C++ default body does nothing.
    fn update_running_services(&mut self, _may_record_and_upload: bool) {}

    /// The C++ default body does nothing.
    fn on_page_load_started(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feature_is_disabled_by_default() {
        assert_eq!(
            OFFLOAD_UPDATE_RUNNING_SERVICES_WIN.name,
            "OffloadUpdateRunningServicesWin"
        );
        assert!(!OFFLOAD_UPDATE_RUNNING_SERVICES_WIN.enabled_by_default);
    }
}
