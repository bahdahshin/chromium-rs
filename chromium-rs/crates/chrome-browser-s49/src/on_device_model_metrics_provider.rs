// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/optimization_guide/model_execution/on_device_model_metrics_provider.{h,cc}`.
//!
//! The C++ build flag `USE_ON_DEVICE_MODEL_SERVICE` is a constructor argument
//! here, since a Rust crate has no build flags of its own. When it is false the
//! provider records nothing, as in the C++ `#else` branch.
//!
//! `base::UmaHistogramEnumeration()` is global in C++. Here the samples go to a
//! [`Histograms`] that the caller passes in.
//!
//! The `uma_proto` argument of `ProvideCurrentSessionData` is not read, as in
//! the C++.

use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_proto::third_party::metrics_proto::chrome_user_metrics_extension::ChromeUserMetricsExtension;
use components_metrics_s1::metrics_provider::MetricsProvider;
use components_optimization_guide_s1::on_device_prefs::{
    get_gen_ai_local_foundational_model_enterprise_policy_settings, localstate,
    GenAILocalFoundationalModelEnterprisePolicySettings,
};
use components_optimization_guide_s5::model_execution::manifest_broker::asset_ledger::AssetLedger;
use components_prefs_s2::pref_service::PrefService;

/// `OnDeviceModelMetricsProvider::UserSettingState`. The values are persisted
/// to logs: entries are not renumbered and numeric values are never reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UserSettingState {
    DisabledByPolicy = 0,
    EnabledByDefault = 1,
    EnabledByUser = 2,
    DisabledByDefault = 3,
    DisabledByUser = 4,
}

impl UserSettingState {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::DisabledByUser;
}

/// The histogram of the user setting state.
pub const USER_SETTING_STATE_HISTOGRAM: &str = "OptimizationGuide.OnDeviceModel.UserSettingState";

/// The histogram of the user setting state, for clients that have ever had a
/// model installed.
pub const USER_SETTING_STATE_EVER_INSTALLED_HISTOGRAM: &str =
    "OptimizationGuide.OnDeviceModel.UserSettingState.EverInstalled";

/// `ComputeUserSettingState()`.
fn compute_user_setting_state(local_state: &PrefService) -> UserSettingState {
    // The policy pref is checked directly, rather than through
    // `ManifestMonitor::IsAllowedByPolicy()`, which also gates on the feature
    // kill switch and the 32-bit Windows exclusion.
    if get_gen_ai_local_foundational_model_enterprise_policy_settings(local_state)
        != GenAILocalFoundationalModelEnterprisePolicySettings::ALLOWED
    {
        return UserSettingState::DisabledByPolicy;
    }

    let pref = local_state.find_preference(localstate::ON_DEVICE_AI_USER_SETTINGS_ENABLED);
    assert!(
        pref.is_some(),
        "CHECK(pref) failed: the user setting pref is registered"
    );
    let is_default = pref.is_some_and(|pref| pref.is_default_value());
    let enabled = local_state.get_boolean(localstate::ON_DEVICE_AI_USER_SETTINGS_ENABLED);
    match (is_default, enabled) {
        (true, true) => UserSettingState::EnabledByDefault,
        (true, false) => UserSettingState::DisabledByDefault,
        (false, true) => UserSettingState::EnabledByUser,
        (false, false) => UserSettingState::DisabledByUser,
    }
}

/// Records steady-state on-device AI user setting state on every current-session
/// UMA log upload. It is a no-op when the on-device model service is not built.
pub struct OnDeviceModelMetricsProvider {
    /// The C++ `raw_ref<const PrefService>`.
    local_state: Rc<PrefService>,
    /// The C++ `USE_ON_DEVICE_MODEL_SERVICE` build flag.
    use_on_device_model_service: bool,
    histograms: Histograms,
    /// The C++ `emitted_` member of `MetricsProvider`.
    emitted: bool,
}

impl OnDeviceModelMetricsProvider {
    /// `local_state` is the C++ `const PrefService*`, which must be non-null and
    /// outlive this provider. `use_on_device_model_service` is the build flag.
    pub fn new(
        local_state: Rc<PrefService>,
        histograms: Histograms,
        use_on_device_model_service: bool,
    ) -> Self {
        Self {
            local_state,
            use_on_device_model_service,
            histograms,
            emitted: false,
        }
    }

    /// The histograms that the provider records to.
    pub fn histograms(&self) -> &Histograms {
        &self.histograms
    }
}

impl MetricsProvider for OnDeviceModelMetricsProvider {
    fn emitted(&self) -> bool {
        self.emitted
    }

    fn set_emitted(&mut self, emitted: bool) {
        self.emitted = emitted;
    }

    fn provide_current_session_data(&mut self, _uma_proto: &mut ChromeUserMetricsExtension) {
        if !self.use_on_device_model_service {
            return;
        }
        let state = compute_user_setting_state(&self.local_state);
        self.histograms
            .record(USER_SETTING_STATE_HISTOGRAM, state as i64);

        // Also slice by clients that currently or previously installed a model, so
        // that unexposed desktop clients do not dilute experiment arm comparisons.
        if AssetLedger::has_ever_installed_model(&self.local_state) {
            self.histograms
                .record(USER_SETTING_STATE_EVER_INSTALLED_HISTOGRAM, state as i64);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::{Dict, Value};
    use components_optimization_guide_s3::on_device_capability::ModelInstallState;
    use components_prefs_s1::pref_registry::{
        PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS,
    };
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;
    use components_prefs_s2::scoped_user_pref_update::ScopedDictPrefUpdate;
    use components_private_insights_s1::in_memory_pref_store::InMemoryPrefStore;

    /// The prefs that `model_execution::prefs::RegisterLocalStatePrefs` registers
    /// and that these tests read. `PrefRegistrySimple` keeps its registry private,
    /// so the registrations are repeated here with the same names and defaults.
    fn local_state_with_prefs() -> Rc<PrefService> {
        let registry = Rc::new(PrefRegistry::new());
        registry.register_preference(
            localstate::GEN_AI_LOCAL_FOUNDATIONAL_MODEL_ENTERPRISE_POLICY_SETTINGS,
            Value::Int(0),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
        registry.register_preference(
            localstate::ON_DEVICE_AI_USER_SETTINGS_ENABLED,
            Value::Bool(true),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
        registry.register_preference(
            localstate::MANIFEST_ASSET_LEDGER,
            Value::Dict(Dict::new()),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
        // `RegisterTimePref(..., base::Time())`: the null time, which is
        // `Time::from_origin(TimeDelta::MIN)` here, stored as microseconds.
        registry.register_preference(
            localstate::LAST_TIME_ELIGIBLE_FOR_ON_DEVICE_MODEL_DOWNLOAD,
            Value::String(i64::MIN.to_string()),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Time,
        );
        let mut factory = PrefServiceFactory::default();
        factory.set_user_prefs(Some(Rc::new(InMemoryPrefStore::new())));
        factory.create(registry)
    }

    struct Fixture {
        local_state: Rc<PrefService>,
        histograms: Histograms,
        provider: OnDeviceModelMetricsProvider,
    }

    fn fixture() -> Fixture {
        let local_state = local_state_with_prefs();
        let histograms = Histograms::default();
        let provider =
            OnDeviceModelMetricsProvider::new(local_state.clone(), histograms.clone(), true);
        Fixture {
            local_state,
            histograms,
            provider,
        }
    }

    fn provide(provider: &mut OnDeviceModelMetricsProvider) {
        let mut uma = ChromeUserMetricsExtension::default();
        provider.provide_current_session_data(&mut uma);
    }

    fn add_ledger_entry(
        local_state: &PrefService,
        key: &str,
        requested_version: &str,
        install_state: ModelInstallState,
    ) {
        let mut entry = Dict::new();
        entry.insert(
            "asset_id".to_string(),
            Value::String("gemma4_component".to_string()),
        );
        entry.insert(
            "requested_version".to_string(),
            Value::String(requested_version.to_string()),
        );
        entry.insert(
            "install_state".to_string(),
            Value::Int(install_state as i32),
        );
        ScopedDictPrefUpdate::new(local_state, localstate::MANIFEST_ASSET_LEDGER).get(|dict| {
            dict.insert(key.to_string(), Value::Dict(entry));
        });
    }

    fn disallow_by_policy(local_state: &PrefService) {
        local_state.set_integer(
            localstate::GEN_AI_LOCAL_FOUNDATIONAL_MODEL_ENTERPRISE_POLICY_SETTINGS,
            GenAILocalFoundationalModelEnterprisePolicySettings::DISALLOWED.0,
        );
    }

    fn unique_sample(histograms: &Histograms, name: &str, sample: UserSettingState) {
        assert_eq!(histograms.samples(name), vec![sample as i64]);
    }

    fn total_count(histograms: &Histograms, name: &str) -> usize {
        histograms.total(name)
    }

    #[test]
    fn records_enabled_by_default() {
        let mut f = fixture();
        provide(&mut f.provider);

        unique_sample(
            &f.histograms,
            USER_SETTING_STATE_HISTOGRAM,
            UserSettingState::EnabledByDefault,
        );
        assert_eq!(
            total_count(&f.histograms, USER_SETTING_STATE_EVER_INSTALLED_HISTOGRAM),
            0
        );
    }

    #[test]
    fn records_disabled_by_default() {
        let mut f = fixture();
        f.local_state.set_default_pref_value(
            localstate::ON_DEVICE_AI_USER_SETTINGS_ENABLED,
            Value::Bool(false),
        );
        provide(&mut f.provider);

        unique_sample(
            &f.histograms,
            USER_SETTING_STATE_HISTOGRAM,
            UserSettingState::DisabledByDefault,
        );
        assert_eq!(
            total_count(&f.histograms, USER_SETTING_STATE_EVER_INSTALLED_HISTOGRAM),
            0
        );
    }

    #[test]
    fn records_enabled_by_user() {
        let mut f = fixture();
        f.local_state.set_default_pref_value(
            localstate::ON_DEVICE_AI_USER_SETTINGS_ENABLED,
            Value::Bool(false),
        );
        f.local_state
            .set_boolean(localstate::ON_DEVICE_AI_USER_SETTINGS_ENABLED, true);
        provide(&mut f.provider);

        unique_sample(
            &f.histograms,
            USER_SETTING_STATE_HISTOGRAM,
            UserSettingState::EnabledByUser,
        );
    }

    #[test]
    fn records_disabled_by_user() {
        let mut f = fixture();
        f.local_state
            .set_boolean(localstate::ON_DEVICE_AI_USER_SETTINGS_ENABLED, false);
        provide(&mut f.provider);

        unique_sample(
            &f.histograms,
            USER_SETTING_STATE_HISTOGRAM,
            UserSettingState::DisabledByUser,
        );
    }

    #[test]
    fn policy_takes_precedence_over_user_setting() {
        let mut f = fixture();
        f.local_state
            .set_boolean(localstate::ON_DEVICE_AI_USER_SETTINGS_ENABLED, true);
        disallow_by_policy(&f.local_state);
        provide(&mut f.provider);

        unique_sample(
            &f.histograms,
            USER_SETTING_STATE_HISTOGRAM,
            UserSettingState::DisabledByPolicy,
        );
    }

    #[test]
    fn ever_installed_slice_recorded_for_active_install() {
        let mut f = fixture();
        add_ledger_entry(
            &f.local_state,
            "key",
            "1.0.0.0",
            ModelInstallState::Installed,
        );
        provide(&mut f.provider);

        unique_sample(
            &f.histograms,
            USER_SETTING_STATE_HISTOGRAM,
            UserSettingState::EnabledByDefault,
        );
        unique_sample(
            &f.histograms,
            USER_SETTING_STATE_EVER_INSTALLED_HISTOGRAM,
            UserSettingState::EnabledByDefault,
        );
    }

    #[test]
    fn ever_installed_slice_retains_uninstalled_opt_out() {
        let mut f = fixture();
        add_ledger_entry(&f.local_state, "key", "", ModelInstallState::Uninstalled);
        f.local_state
            .set_boolean(localstate::ON_DEVICE_AI_USER_SETTINGS_ENABLED, false);
        provide(&mut f.provider);

        unique_sample(
            &f.histograms,
            USER_SETTING_STATE_HISTOGRAM,
            UserSettingState::DisabledByUser,
        );
        unique_sample(
            &f.histograms,
            USER_SETTING_STATE_EVER_INSTALLED_HISTOGRAM,
            UserSettingState::DisabledByUser,
        );
    }

    #[test]
    fn ever_installed_slice_recorded_for_legacy_timestamp() {
        let mut f = fixture();
        f.local_state.set_time(
            localstate::LAST_TIME_ELIGIBLE_FOR_ON_DEVICE_MODEL_DOWNLOAD,
            chromium_base::time::Time::from_time_t(1_700_000_000),
        );
        provide(&mut f.provider);

        unique_sample(
            &f.histograms,
            USER_SETTING_STATE_EVER_INSTALLED_HISTOGRAM,
            UserSettingState::EnabledByDefault,
        );
    }

    #[test]
    fn ever_installed_slice_omitted_for_never_installed_entry() {
        let mut f = fixture();
        add_ledger_entry(
            &f.local_state,
            "key",
            "1.0.0.0",
            ModelInstallState::NeverInstalled,
        );
        provide(&mut f.provider);

        assert_eq!(total_count(&f.histograms, USER_SETTING_STATE_HISTOGRAM), 1);
        assert_eq!(
            total_count(&f.histograms, USER_SETTING_STATE_EVER_INSTALLED_HISTOGRAM),
            0
        );
    }

    #[test]
    fn no_op_when_service_disabled() {
        let local_state = local_state_with_prefs();
        let histograms = Histograms::default();
        let mut provider =
            OnDeviceModelMetricsProvider::new(local_state, histograms.clone(), false);
        provide(&mut provider);

        assert_eq!(total_count(&histograms, USER_SETTING_STATE_HISTOGRAM), 0);
        assert_eq!(
            total_count(&histograms, USER_SETTING_STATE_EVER_INSTALLED_HISTOGRAM),
            0
        );
    }
}
