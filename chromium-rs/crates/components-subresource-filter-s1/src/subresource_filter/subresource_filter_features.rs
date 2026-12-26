// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/subresource_filter/core/browser/subresource_filter_features.h`
//! and `.cc`.
//!
//! The C++ feature list and the cache of parsed configurations are global. Here
//! the feature list is passed in, and the cache is per thread. The field trial
//! parameters are read from the feature list, for the parameter names that this
//! file reads.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use chromium_base::feature::{Feature, FeatureList, FeatureParam};
use chromium_base::strings::trim_ascii_whitespace;
use chromium_base::time::TimeDelta;
use chromium_base::token::Random;
use chromium_mojom::components::subresource_filter::core::mojom::subresource_filter::{
    ActivationLevel, ActivationState, SubresourceFilterDisabledReason,
};
use components_trusted_vault_s2::common_features::AD_TAGGING;

use super::activation_list::ActivationList;
use super::activation_scope::ActivationScope;
use super::trace_value::TracedValue;

// Feature and variation parameter definitions ---------------------------------

/// The primary toggle to enable/disable the Safe Browsing Subresource Filter.
pub static SAFE_BROWSING_SUBRESOURCE_FILTER: Feature = Feature {
    name: "SubresourceFilter",
    enabled_by_default: true,
};

/// Enables the blocking of ads on sites that are abusive.
pub static FILTER_ADS_ON_ABUSIVE_SITES: Feature = Feature {
    name: "kFilterAdsOnAbusiveSites",
    enabled_by_default: true,
};

/// Enables the blocking of ads on sites that have ads violations.
pub static ADS_INTERVENTIONS_ENFORCED: Feature = Feature {
    name: "kAdsInterventionsEnforced",
    enabled_by_default: false,
};

/// The maximum duration that an ads intervention is active for.
pub static ADS_INTERVENTION_DURATION: FeatureParam<TimeDelta> = FeatureParam {
    feature: &ADS_INTERVENTIONS_ENFORCED,
    name: "kAdsInterventionDuration",
    default: TimeDelta::from_days(3),
};

// Legacy name `activation_state` is used in variation parameters.
pub const ACTIVATION_LEVEL_PARAMETER_NAME: &str = "activation_state";
pub const ACTIVATION_LEVEL_DRY_RUN: &str = "dryrun";
pub const ACTIVATION_LEVEL_ENABLED: &str = "enabled";
pub const ACTIVATION_LEVEL_DISABLED: &str = "disabled";
pub const ACTIVATION_SCOPE_PARAMETER_NAME: &str = "activation_scope";
pub const ACTIVATION_SCOPE_ALL_SITES: &str = "all_sites";
pub const ACTIVATION_SCOPE_ACTIVATION_LIST: &str = "activation_list";
pub const ACTIVATION_SCOPE_NO_SITES: &str = "no_sites";
pub const ACTIVATION_LISTS_PARAMETER_NAME: &str = "activation_lists";
pub const ACTIVATION_LIST_PHISHING_INTERSTITIAL: &str = "phishing_interstitial";
pub const ACTIVATION_LIST_BETTER_ADS: &str = "better_ads";
pub const ACTIVATION_PRIORITY_PARAMETER_NAME: &str = "activation_priority";
pub const PERFORMANCE_MEASUREMENT_RATE_PARAMETER_NAME: &str = "performance_measurement_rate";
pub const SUPPRESS_NOTIFICATIONS_PARAMETER_NAME: &str = "suppress_notifications";
pub const ALLOWLIST_SITE_ON_RELOAD_PARAMETER_NAME: &str = "allowlist_site_on_reload";
pub const RULESET_FLAVOR_PARAMETER_NAME: &str = "ruleset_flavor";
pub const ENABLE_PRESETS_PARAMETER_NAME: &str = "enable_presets";
pub const DISABLE_PRESETS_PARAMETER_NAME: &str = "disable_presets";
pub const PRESET_LIVE_RUN_ON_PHISHING_SITES: &str = "liverun_on_phishing_sites";
pub const PRESET_PERFORMANCE_TESTING_DRY_RUN_ON_ALL_SITES: &str =
    "performance_testing_dryrun_on_all_sites";
pub const PRESET_LIVE_RUN_FOR_BETTER_ADS: &str = "liverun_on_better_ads_violating_sites";

/// The variation parameters that are read from the feature, in the order of the
/// C++ `ParseEnabledConfigurations`.
const READ_PARAMETER_NAMES: [&str; 8] = [
    ACTIVATION_LEVEL_PARAMETER_NAME,
    ACTIVATION_SCOPE_PARAMETER_NAME,
    ACTIVATION_LISTS_PARAMETER_NAME,
    ACTIVATION_PRIORITY_PARAMETER_NAME,
    PERFORMANCE_MEASUREMENT_RATE_PARAMETER_NAME,
    RULESET_FLAVOR_PARAMETER_NAME,
    ENABLE_PRESETS_PARAMETER_NAME,
    DISABLE_PRESETS_PARAMETER_NAME,
];

// Configuration --------------------------------------------------------------

/// The conditions that determine whether subresource filtering should be
/// activated for a root frame navigation with a configuration.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ActivationConditions {
    /// The subset of page loads where filtering is activated. With `NoSites`,
    /// this configuration is never active.
    pub activation_scope: ActivationScope,
    /// The activation list to use when the scope is `ActivationList`.
    pub activation_list: ActivationList,
    /// Used to break ties. A greater value indicates higher priority.
    pub priority: i32,
}

impl ActivationConditions {
    /// `ActivationConditions::AddToValue`.
    pub fn add_to_value(&self, value: &mut TracedValue) {
        value.set_string("activation_scope", &self.activation_scope.to_string());
        value.set_string("activation_list", &self.activation_list.to_string());
        value.set_integer("priority", i64::from(self.priority));
    }

    /// `ActivationConditions::ToTracedValue`.
    pub fn to_traced_value(&self) -> TracedValue {
        let mut value = TracedValue::new();
        self.add_to_value(&mut value);
        value
    }
}

/// The details of how filtering should operate when it is activated with a
/// configuration.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ActivationOptions {
    /// The maximum degree to which filtering should be activated on any
    /// RenderFrame. With `Disabled`, the configuration de-activates filtering if
    /// it is the highest priority one with its conditions met.
    pub activation_level: ActivationLevel,
    /// A number in [0, 1]: the fraction of page loads with extended performance
    /// measurements.
    pub performance_measurement_rate: f64,
}

/// General settings that apply outside the scope of a navigation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GeneralSettings {
    /// The ruleset flavor to download. The empty string means the default
    /// ruleset.
    pub ruleset_flavor: String,
}

/// A set of parameters that define how the subresource filter should operate.
/// Several configurations may be enabled. Each navigation is activated by
/// exactly one of them: the one with the highest priority whose activation
/// conditions are otherwise satisfied.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Configuration {
    pub activation_conditions: ActivationConditions,
    pub activation_options: ActivationOptions,
    pub general_settings: GeneralSettings,
}

impl Configuration {
    /// `Configuration(activation_level, activation_scope, activation_list)`.
    pub fn new(
        activation_level: ActivationLevel,
        activation_scope: ActivationScope,
        activation_list: ActivationList,
    ) -> Self {
        Self {
            activation_conditions: ActivationConditions {
                activation_scope,
                activation_list,
                priority: 0,
            },
            activation_options: ActivationOptions {
                activation_level,
                performance_measurement_rate: 0.0,
            },
            general_settings: GeneralSettings::default(),
        }
    }

    /// `MakePresetForLiveRunOnPhishingSites`.
    pub fn make_preset_for_live_run_on_phishing_sites() -> Self {
        let mut config = Self::new(
            ActivationLevel::kEnabled,
            ActivationScope::ActivationList,
            ActivationList::PhishingInterstitial,
        );
        config.activation_conditions.priority = 1000;
        config
    }

    /// `MakePresetForPerformanceTestingDryRunOnAllSites`.
    pub fn make_preset_for_performance_testing_dry_run_on_all_sites() -> Self {
        let mut config = Self::new(
            ActivationLevel::kDryRun,
            ActivationScope::AllSites,
            ActivationList::None,
        );
        config.activation_options.performance_measurement_rate = 0.01;
        config.activation_conditions.priority = 500;
        config
    }

    /// `MakePresetForLiveRunForBetterAds`.
    pub fn make_preset_for_live_run_for_better_ads() -> Self {
        let mut config = Self::new(
            ActivationLevel::kEnabled,
            ActivationScope::ActivationList,
            ActivationList::BetterAds,
        );
        config.activation_conditions.priority = 800;
        config
    }

    /// `AddToValue`: writes this configuration into `value`.
    pub fn add_to_value(&self, value: &mut TracedValue) {
        value.begin_dictionary("activation_conditions");
        self.activation_conditions.add_to_value(value);
        value.end_dictionary();
        value.set_string(
            "activation_level",
            &activation_level_number(self.activation_options.activation_level),
        );
        value.set_double(
            "performance_measurement_rate",
            self.activation_options.performance_measurement_rate,
        );
        value.set_string("ruleset_flavor", &self.general_settings.ruleset_flavor);
    }

    /// `ToTracedValue`.
    pub fn to_traced_value(&self) -> TracedValue {
        let mut value = TracedValue::new();
        self.add_to_value(&mut value);
        value
    }

    /// `GetActivationState`: the state that page loads matching this
    /// configuration are activated with. `effective_activation_level` may differ
    /// from this configuration's level, for warning mode or client allowlisting.
    ///
    /// `thread_ticks_supported` is `base::ThreadTicks::IsSupported()`. The
    /// performance measurement is taken with a random draw from `random` when the
    /// rate is below one.
    pub fn get_activation_state(
        &self,
        effective_activation_level: ActivationLevel,
        disabled_reason: SubresourceFilterDisabledReason,
        thread_ticks_supported: bool,
        random: &dyn Random,
    ) -> ActivationState {
        let measurement_rate = self.activation_options.performance_measurement_rate;
        let measure_performance = thread_ticks_supported
            && (measurement_rate == 1.0 || random.double() < measurement_rate);
        ActivationState {
            activation_level: effective_activation_level,
            disabled_reason,
            measure_performance,
            // Tracks enforcement-style logging, not warning logging.
            enable_logging: effective_activation_level == ActivationLevel::kEnabled,
            ..ActivationState::default()
        }
    }
}

/// Writes the number of an activation level, as the C++ `StreamToString` of the
/// mojom enum does.
fn activation_level_number(level: ActivationLevel) -> String {
    let number = match level {
        ActivationLevel::kDisabled => 0,
        ActivationLevel::kDryRun => 1,
        ActivationLevel::kEnabled => 2,
    };
    number.to_string()
}

/// `operator<<`: the configuration as JSON text.
impl fmt::Display for Configuration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_traced_value().to_json())
    }
}

// ConfigurationList ----------------------------------------------------------

/// An immutable list of configurations. Share it with `Arc`.
#[derive(Debug)]
pub struct ConfigurationList {
    configs_by_decreasing_priority: Vec<Configuration>,
    lexicographically_greatest_ruleset_flavor: String,
}

impl ConfigurationList {
    /// Sorts `configs` by decreasing priority. The sort is stable, so equal
    /// priorities keep their order. C++ `std::sort` does not promise that.
    pub fn new(mut configs: Vec<Configuration>) -> Self {
        sort_configs_by_decreasing_priority(&mut configs);
        let lexicographically_greatest_ruleset_flavor =
            get_lexicographically_greatest_ruleset_flavor(&configs).to_owned();
        Self {
            configs_by_decreasing_priority: configs,
            lexicographically_greatest_ruleset_flavor,
        }
    }

    /// The lexicographically greatest flavor that any configuration prescribes.
    pub fn lexicographically_greatest_ruleset_flavor(&self) -> &str {
        &self.lexicographically_greatest_ruleset_flavor
    }

    /// The configurations in decreasing order of priority.
    pub fn configs_by_decreasing_priority(&self) -> &[Configuration] {
        &self.configs_by_decreasing_priority
    }
}

/// `SortConfigsByDecreasingPriority`: a stable sort, highest priority first.
fn sort_configs_by_decreasing_priority(configs: &mut [Configuration]) {
    configs.sort_by(|a, b| {
        b.activation_conditions
            .priority
            .cmp(&a.activation_conditions.priority)
    });
}

/// `GetLexicographicallyGreatestRulesetFlavor`. Empty when there are no
/// configurations.
fn get_lexicographically_greatest_ruleset_flavor(configs: &[Configuration]) -> &str {
    let mut greatest = "";
    for config in configs {
        let flavor = config.general_settings.ruleset_flavor.as_str();
        if flavor > greatest {
            greatest = flavor;
        }
    }
    greatest
}

thread_local! {
    /// `GetActiveConfigurations()`: the parsed configurations, once parsed. The
    /// C++ cache is process-wide; this one is per thread.
    static ACTIVE_CONFIGURATIONS: RefCell<Option<Arc<ConfigurationList>>> =
        const { RefCell::new(None) };
}

/// `GetEnabledConfigurations`: the configurations of `features`. They are parsed
/// on first access in a thread, then the result is cached for that thread.
pub fn get_enabled_configurations(features: &FeatureList) -> Arc<ConfigurationList> {
    ACTIVE_CONFIGURATIONS.with(|cache| {
        let mut slot = cache.borrow_mut();
        if let Some(configs) = slot.as_ref() {
            return configs.clone();
        }
        let configs = Arc::new(ConfigurationList::new(parse_enabled_configurations(
            features,
        )));
        *slot = Some(configs.clone());
        configs
    })
}

/// `HasEnabledConfiguration`: whether `config` is one of the enabled
/// configurations of `features`.
pub fn has_enabled_configuration(config: &Configuration, features: &FeatureList) -> bool {
    get_enabled_configurations(features)
        .configs_by_decreasing_priority()
        .contains(config)
}

/// `testing::GetAndSetActivateConfigurations`.
pub mod testing {
    use super::*;

    /// Returns the cached list, if any, and replaces it with `new_configs`, which
    /// may be `None` to clear the cache.
    pub fn get_and_set_activate_configurations(
        new_configs: Option<Arc<ConfigurationList>>,
    ) -> Option<Arc<ConfigurationList>> {
        ACTIVE_CONFIGURATIONS.with(|cache| std::mem::replace(&mut *cache.borrow_mut(), new_configs))
    }
}

// Helpers --------------------------------------------------------------------

/// A comma-separated list of strings. Pieces are trimmed of whitespace, and
/// empty pieces are dropped.
struct CommaSeparatedStrings<'a> {
    pieces: Vec<&'a str>,
}

impl<'a> CommaSeparatedStrings<'a> {
    fn new(comma_separated_strings: &'a str) -> Self {
        Self {
            pieces: comma_separated_strings
                .split(',')
                .map(trim_ascii_whitespace)
                .filter(|piece| !piece.is_empty())
                .collect(),
        }
    }

    /// Whether a piece equals `lowercase_key`, ignoring ASCII case.
    fn case_insensitive_contains(&self, lowercase_key: &str) -> bool {
        self.pieces
            .iter()
            .any(|piece| piece.eq_ignore_ascii_case(lowercase_key))
    }
}

/// `TakeVariationParamOrReturnEmpty`: removes the parameter and returns its
/// value, or the empty string if it is not set.
fn take_variation_param_or_return_empty(
    params: &mut BTreeMap<String, String>,
    key: &str,
) -> String {
    params.remove(key).unwrap_or_default()
}

fn parse_activation_level(activation_level: &str) -> ActivationLevel {
    if activation_level.eq_ignore_ascii_case(ACTIVATION_LEVEL_ENABLED) {
        ActivationLevel::kEnabled
    } else if activation_level.eq_ignore_ascii_case(ACTIVATION_LEVEL_DRY_RUN) {
        ActivationLevel::kDryRun
    } else {
        ActivationLevel::kDisabled
    }
}

fn parse_activation_scope(activation_scope: &str) -> ActivationScope {
    if activation_scope.eq_ignore_ascii_case(ACTIVATION_SCOPE_ALL_SITES) {
        ActivationScope::AllSites
    } else if activation_scope.eq_ignore_ascii_case(ACTIVATION_SCOPE_ACTIVATION_LIST) {
        ActivationScope::ActivationList
    } else {
        ActivationScope::NoSites
    }
}

fn parse_activation_list(activation_lists_string: &str) -> ActivationList {
    let activation_lists = CommaSeparatedStrings::new(activation_lists_string);
    if activation_lists.case_insensitive_contains(ACTIVATION_LIST_PHISHING_INTERSTITIAL) {
        ActivationList::PhishingInterstitial
    } else if activation_lists.case_insensitive_contains(ACTIVATION_LIST_BETTER_ADS) {
        ActivationList::BetterAds
    } else {
        ActivationList::None
    }
}

/// Parses a rate in [0, 1]. A value that is not a decimal number, that is
/// negative, or that overflows gives 0. A value above 1 gives 1.
fn parse_performance_measurement_rate(rate: &str) -> f64 {
    let is_decimal = !rate.is_empty()
        && rate
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b'+' | b'-' | b'.' | b'e' | b'E'));
    let value = match is_decimal.then(|| rate.parse::<f64>()) {
        Some(Ok(value)) => value,
        _ => return 0.0,
    };
    // An overflowing number is not accepted, as `StringToDouble` gives false for
    // +/-HUGE_VAL.
    if value < 0.0 || value.is_infinite() {
        return 0.0;
    }
    if value < 1.0 {
        value
    } else {
        1.0
    }
}

/// `ParseInt`. Takes the longest integer at the start of `value`, after optional
/// whitespace and sign, as `base::StringToInt` does when it fails: "42garbage"
/// gives 42 and "2.9" gives 2. A value that is out of range saturates. Nothing
/// parsed gives 0.
fn parse_int(value: &str) -> i32 {
    let trimmed = value.trim_start_matches([' ', '\t', '\n', '\r', '\x0B', '\x0C']);
    let (negative, digits) = match trimmed.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, trimmed.strip_prefix('+').unwrap_or(trimmed)),
    };
    // Kept above the i32 range, so that the sum below cannot overflow.
    const LIMIT: i64 = 1 << 32;
    let mut magnitude: i64 = 0;
    for byte in digits.bytes() {
        if !byte.is_ascii_digit() {
            break;
        }
        magnitude = (magnitude * 10 + i64::from(byte - b'0')).min(LIMIT);
    }
    let signed = if negative { -magnitude } else { magnitude };
    i32::try_from(signed).unwrap_or(if signed < 0 { i32::MIN } else { i32::MAX })
}

/// The presets that are on by default or enabled by name, then not disabled by
/// name, in the order of the table.
fn fill_enabled_preset_configurations(
    params: &mut BTreeMap<String, String>,
    features: &FeatureList,
) -> Vec<Configuration> {
    // If ad tagging is enabled, turn on the dryrun automatically.
    let ad_tagging_enabled = features.is_enabled(&AD_TAGGING);
    type PresetFactory = fn() -> Configuration;
    let available_preset_configurations: [(&str, bool, PresetFactory); 3] = [
        (
            PRESET_LIVE_RUN_ON_PHISHING_SITES,
            true,
            Configuration::make_preset_for_live_run_on_phishing_sites,
        ),
        (
            PRESET_PERFORMANCE_TESTING_DRY_RUN_ON_ALL_SITES,
            ad_tagging_enabled,
            Configuration::make_preset_for_performance_testing_dry_run_on_all_sites,
        ),
        (
            PRESET_LIVE_RUN_FOR_BETTER_ADS,
            true,
            Configuration::make_preset_for_live_run_for_better_ads,
        ),
    ];
    let enabled_presets =
        take_variation_param_or_return_empty(params, ENABLE_PRESETS_PARAMETER_NAME);
    let disabled_presets =
        take_variation_param_or_return_empty(params, DISABLE_PRESETS_PARAMETER_NAME);
    let enabled_presets = CommaSeparatedStrings::new(&enabled_presets);
    let disabled_presets = CommaSeparatedStrings::new(&disabled_presets);
    available_preset_configurations
        .into_iter()
        .filter(|(name, enabled_by_default, _)| {
            (enabled_presets.case_insensitive_contains(name) || *enabled_by_default)
                && !disabled_presets.case_insensitive_contains(name)
        })
        .map(|(_, _, factory)| factory())
        .collect()
}

/// The experimental configuration, from the variation parameters.
fn parse_experimental_configuration(params: &mut BTreeMap<String, String>) -> Configuration {
    let mut configuration = Configuration::default();
    // ActivationConditions:
    configuration.activation_conditions.activation_scope = parse_activation_scope(
        &take_variation_param_or_return_empty(params, ACTIVATION_SCOPE_PARAMETER_NAME),
    );
    configuration.activation_conditions.activation_list = parse_activation_list(
        &take_variation_param_or_return_empty(params, ACTIVATION_LISTS_PARAMETER_NAME),
    );
    configuration.activation_conditions.priority = parse_int(
        &take_variation_param_or_return_empty(params, ACTIVATION_PRIORITY_PARAMETER_NAME),
    );
    // ActivationOptions:
    configuration.activation_options.activation_level = parse_activation_level(
        &take_variation_param_or_return_empty(params, ACTIVATION_LEVEL_PARAMETER_NAME),
    );
    configuration
        .activation_options
        .performance_measurement_rate = parse_performance_measurement_rate(
        &take_variation_param_or_return_empty(params, PERFORMANCE_MEASUREMENT_RATE_PARAMETER_NAME),
    );
    // GeneralSettings:
    configuration.general_settings.ruleset_flavor =
        take_variation_param_or_return_empty(params, RULESET_FLAVOR_PARAMETER_NAME);
    configuration
}

/// The parameters of the feature, for the names that are read. Empty when the
/// feature is not enabled, as `GetFieldTrialParamsByFeature` gives.
fn field_trial_params(features: &FeatureList) -> BTreeMap<String, String> {
    READ_PARAMETER_NAMES
        .iter()
        .filter_map(|name| {
            features
                .param(&SAFE_BROWSING_SUBRESOURCE_FILTER, name)
                .map(|value| ((*name).to_owned(), value.to_owned()))
        })
        .collect()
}

/// `ParseEnabledConfigurations`: the presets, if the feature is enabled, then the
/// experimental configuration.
fn parse_enabled_configurations(features: &FeatureList) -> Vec<Configuration> {
    let mut params = field_trial_params(features);
    let mut configs = Vec::new();
    if features.is_enabled(&SAFE_BROWSING_SUBRESOURCE_FILTER) {
        configs = fill_enabled_preset_configurations(&mut params, features);
    }
    configs.push(parse_experimental_configuration(&mut params));
    configs
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::token::TestRandom;

    /// Restores the cached configurations when dropped. It is
    /// `ScopedSubresourceFilterConfigurator` of the C++ test support.
    struct ScopedConfigurator {
        previous: Option<Arc<ConfigurationList>>,
    }

    impl ScopedConfigurator {
        fn new(configs: Option<Vec<Configuration>>) -> Self {
            let list = configs.map(|configs| Arc::new(ConfigurationList::new(configs)));
            Self {
                previous: testing::get_and_set_activate_configurations(list),
            }
        }
    }

    impl Drop for ScopedConfigurator {
        fn drop(&mut self) {
            testing::get_and_set_activate_configurations(self.previous.take());
        }
    }

    /// The feature list of a test. `enable` is `None` for the default state. The
    /// parameters are set even when the feature is off, as the C++ test does: a
    /// parameter of a disabled feature must not be read.
    fn feature_list(enable: Option<bool>, params: &[(&str, &str)]) -> FeatureList {
        let mut features = FeatureList::default();
        let enabled = enable.unwrap_or(SAFE_BROWSING_SUBRESOURCE_FILTER.enabled_by_default);
        features.set_enabled(&SAFE_BROWSING_SUBRESOURCE_FILTER, enabled);
        for (name, value) in params {
            features.set_param(&SAFE_BROWSING_SUBRESOURCE_FILTER, name, value);
        }
        features
    }

    /// Clears the cache, as the C++ `SetUp` does. The state of the feature list
    /// is then read on the next access.
    fn reset_cache() {
        testing::get_and_set_activate_configurations(None);
    }

    fn exactly_one_enabled_config(features: &FeatureList) -> Configuration {
        let configs = get_enabled_configurations(features);
        assert_eq!(1, configs.configs_by_decreasing_priority().len());
        configs.configs_by_decreasing_priority()[0].clone()
    }

    fn exactly_one_extra_enabled_config(features: &FeatureList) -> Configuration {
        let configs = get_enabled_configurations(features);
        assert_eq!(4, configs.configs_by_decreasing_priority().len());
        configs.configs_by_decreasing_priority()[3].clone()
    }

    /// Sets the feature state and its parameters, and clears the cache.
    fn toggle(enable: Option<bool>, params: &[(&str, &str)]) -> FeatureList {
        reset_cache();
        feature_list(enable, params)
    }

    #[test]
    fn activation_level() {
        // (feature enabled, activation level param, expected)
        let cases = [
            (false, "", ActivationLevel::kDisabled),
            (false, "disabled", ActivationLevel::kDisabled),
            (false, "dryrun", ActivationLevel::kDisabled),
            (false, "enabled", ActivationLevel::kDisabled),
            (false, "%$ garbage !%", ActivationLevel::kDisabled),
            (true, "", ActivationLevel::kDisabled),
            (true, "disable", ActivationLevel::kDisabled),
            (true, "Disable", ActivationLevel::kDisabled),
            (true, "disabled", ActivationLevel::kDisabled),
            (true, "%$ garbage !%", ActivationLevel::kDisabled),
            (true, ACTIVATION_LEVEL_DRY_RUN, ActivationLevel::kDryRun),
            (true, ACTIVATION_LEVEL_ENABLED, ActivationLevel::kEnabled),
            (true, "Enabled", ActivationLevel::kEnabled),
        ];
        for (enabled, level_param, expected) in cases {
            let features = toggle(
                Some(enabled),
                &[
                    (ACTIVATION_LEVEL_PARAMETER_NAME, level_param),
                    (ACTIVATION_SCOPE_PARAMETER_NAME, ACTIVATION_SCOPE_NO_SITES),
                ],
            );
            let config = if enabled {
                exactly_one_extra_enabled_config(&features)
            } else {
                exactly_one_enabled_config(&features)
            };
            assert_eq!(
                expected, config.activation_options.activation_level,
                "level param {level_param:?}"
            );
            assert_eq!(
                ActivationScope::NoSites,
                config.activation_conditions.activation_scope
            );
        }
    }

    #[test]
    fn activation_scope() {
        let cases = [
            (false, "", ActivationScope::NoSites),
            (false, "no_sites", ActivationScope::NoSites),
            (false, "allsites", ActivationScope::NoSites),
            (false, "enabled", ActivationScope::NoSites),
            (false, "%$ garbage !%", ActivationScope::NoSites),
            (true, "", ActivationScope::NoSites),
            (true, "nosites", ActivationScope::NoSites),
            (true, "No_sites", ActivationScope::NoSites),
            (true, "no_sites", ActivationScope::NoSites),
            (true, "%$ garbage !%", ActivationScope::NoSites),
            (true, ACTIVATION_SCOPE_ALL_SITES, ActivationScope::AllSites),
            (
                true,
                ACTIVATION_SCOPE_ACTIVATION_LIST,
                ActivationScope::ActivationList,
            ),
        ];
        for (enabled, scope_param, expected) in cases {
            let features = toggle(
                Some(enabled),
                &[
                    (ACTIVATION_LEVEL_PARAMETER_NAME, ACTIVATION_LEVEL_DISABLED),
                    (ACTIVATION_SCOPE_PARAMETER_NAME, scope_param),
                ],
            );
            let config = if enabled {
                exactly_one_extra_enabled_config(&features)
            } else {
                exactly_one_enabled_config(&features)
            };
            assert_eq!(
                ActivationLevel::kDisabled,
                config.activation_options.activation_level
            );
            assert_eq!(
                expected, config.activation_conditions.activation_scope,
                "scope param {scope_param:?}"
            );
        }
    }

    #[test]
    fn activation_level_and_scope() {
        // (feature enabled, level param, expected level, scope param, expected scope)
        let cases = [
            (
                false,
                ACTIVATION_LEVEL_DISABLED,
                ActivationLevel::kDisabled,
                ACTIVATION_SCOPE_NO_SITES,
                ActivationScope::NoSites,
            ),
            (
                true,
                ACTIVATION_LEVEL_DISABLED,
                ActivationLevel::kDisabled,
                ACTIVATION_SCOPE_NO_SITES,
                ActivationScope::NoSites,
            ),
            (
                true,
                ACTIVATION_LEVEL_DISABLED,
                ActivationLevel::kDisabled,
                ACTIVATION_SCOPE_ALL_SITES,
                ActivationScope::AllSites,
            ),
            (
                true,
                ACTIVATION_LEVEL_DISABLED,
                ActivationLevel::kDisabled,
                ACTIVATION_SCOPE_ACTIVATION_LIST,
                ActivationScope::ActivationList,
            ),
            (
                true,
                ACTIVATION_LEVEL_DISABLED,
                ActivationLevel::kDisabled,
                ACTIVATION_SCOPE_ALL_SITES,
                ActivationScope::AllSites,
            ),
            (
                true,
                ACTIVATION_LEVEL_DRY_RUN,
                ActivationLevel::kDryRun,
                ACTIVATION_SCOPE_NO_SITES,
                ActivationScope::NoSites,
            ),
            (
                true,
                ACTIVATION_LEVEL_DRY_RUN,
                ActivationLevel::kDryRun,
                ACTIVATION_SCOPE_ALL_SITES,
                ActivationScope::AllSites,
            ),
            (
                true,
                ACTIVATION_LEVEL_DRY_RUN,
                ActivationLevel::kDryRun,
                ACTIVATION_SCOPE_ACTIVATION_LIST,
                ActivationScope::ActivationList,
            ),
            (
                true,
                ACTIVATION_LEVEL_DRY_RUN,
                ActivationLevel::kDryRun,
                ACTIVATION_SCOPE_ALL_SITES,
                ActivationScope::AllSites,
            ),
            (
                true,
                ACTIVATION_LEVEL_ENABLED,
                ActivationLevel::kEnabled,
                ACTIVATION_SCOPE_NO_SITES,
                ActivationScope::NoSites,
            ),
            (
                true,
                ACTIVATION_LEVEL_ENABLED,
                ActivationLevel::kEnabled,
                ACTIVATION_SCOPE_ALL_SITES,
                ActivationScope::AllSites,
            ),
            (
                true,
                ACTIVATION_LEVEL_ENABLED,
                ActivationLevel::kEnabled,
                ACTIVATION_SCOPE_ACTIVATION_LIST,
                ActivationScope::ActivationList,
            ),
            (
                true,
                ACTIVATION_LEVEL_ENABLED,
                ActivationLevel::kEnabled,
                ACTIVATION_SCOPE_ALL_SITES,
                ActivationScope::AllSites,
            ),
            (
                false,
                ACTIVATION_LEVEL_ENABLED,
                ActivationLevel::kDisabled,
                ACTIVATION_SCOPE_ALL_SITES,
                ActivationScope::NoSites,
            ),
        ];
        for (enabled, level_param, expected_level, scope_param, expected_scope) in cases {
            let features = toggle(
                if enabled { None } else { Some(false) },
                &[
                    (ACTIVATION_LEVEL_PARAMETER_NAME, level_param),
                    (ACTIVATION_SCOPE_PARAMETER_NAME, scope_param),
                ],
            );
            let config = if enabled {
                exactly_one_extra_enabled_config(&features)
            } else {
                exactly_one_enabled_config(&features)
            };
            assert_eq!(expected_level, config.activation_options.activation_level);
            assert_eq!(
                expected_scope,
                config.activation_conditions.activation_scope
            );
        }
    }

    #[test]
    fn activation_list() {
        let better_ads = ACTIVATION_LIST_BETTER_ADS;
        let phishing = ACTIVATION_LIST_PHISHING_INTERSTITIAL;
        let better_ads_phishing = format!("{better_ads}{phishing}");
        let better_ads_comma_phishing = format!("{better_ads},{phishing}");
        let phishing_comma_better_ads = format!("{phishing},{better_ads}");
        let better_ads_comma_phishing_comma_garbage =
            format!("{better_ads_comma_phishing},Garbage");
        let cases: Vec<(bool, &str, ActivationList)> = vec![
            (false, "", ActivationList::None),
            (false, "social eng ads intertitial", ActivationList::None),
            (false, "phishing,interstitial", ActivationList::None),
            (false, "%$ garbage !%", ActivationList::None),
            (true, "", ActivationList::None),
            (true, "social eng ads intertitial", ActivationList::None),
            (true, "phishing interstitial", ActivationList::None),
            (true, "%$ garbage !%", ActivationList::None),
            (true, ACTIVATION_LIST_BETTER_ADS, ActivationList::BetterAds),
            (
                true,
                ACTIVATION_LIST_PHISHING_INTERSTITIAL,
                ActivationList::PhishingInterstitial,
            ),
            (true, &better_ads_phishing, ActivationList::None),
            (
                true,
                &better_ads_comma_phishing,
                ActivationList::PhishingInterstitial,
            ),
            (
                true,
                &phishing_comma_better_ads,
                ActivationList::PhishingInterstitial,
            ),
            (
                true,
                &better_ads_comma_phishing_comma_garbage,
                ActivationList::PhishingInterstitial,
            ),
            (true, "List1, List2", ActivationList::None),
        ];
        for (enabled, list_param, expected) in cases {
            let features = toggle(
                if enabled { None } else { Some(false) },
                &[
                    (ACTIVATION_LEVEL_PARAMETER_NAME, ACTIVATION_LEVEL_DISABLED),
                    (ACTIVATION_SCOPE_PARAMETER_NAME, ACTIVATION_SCOPE_NO_SITES),
                    (ACTIVATION_LISTS_PARAMETER_NAME, list_param),
                ],
            );
            let config = if enabled {
                exactly_one_extra_enabled_config(&features)
            } else {
                exactly_one_enabled_config(&features)
            };
            assert_eq!(
                expected, config.activation_conditions.activation_list,
                "list param {list_param:?}"
            );
        }
    }

    #[test]
    fn activation_priority() {
        let cases: [(bool, &str, i32); 15] = [
            (false, "", 0),
            (false, "not_an_integer", 0),
            (false, "100", 0),
            (true, "", 0),
            (true, "not_an_integer", 0),
            (true, "0.5not_an_integer", 0),
            (true, "garbage42", 0),
            (true, "42garbage", 42),
            (true, "0", 0),
            (true, "1", 1),
            (true, "-1", -1),
            (true, "2.9", 2),
            (true, "-2.9", -2),
            (true, "2e0", 2),
            (true, "100", 100),
        ];
        for (enabled, priority_param, expected) in cases {
            let features = toggle(
                if enabled { None } else { Some(false) },
                &[(ACTIVATION_PRIORITY_PARAMETER_NAME, priority_param)],
            );
            let config = if enabled {
                exactly_one_extra_enabled_config(&features)
            } else {
                exactly_one_enabled_config(&features)
            };
            assert_eq!(
                expected, config.activation_conditions.priority,
                "priority param {priority_param:?}"
            );
        }
    }

    #[test]
    fn perf_measurement_rate() {
        let cases: [(bool, &str, f64); 16] = [
            (false, "not_a_number", 0.0),
            (false, "0", 0.0),
            (false, "1", 0.0),
            (true, "not_a_number", 0.0),
            (true, "0.5not_a_number", 0.0),
            (true, "0", 0.0),
            (true, "0.000", 0.0),
            (true, "0.05", 0.05),
            (true, "0.5", 0.5),
            (true, "1", 1.0),
            (true, "1.0", 1.0),
            (true, "0.333", 0.333),
            (true, "1e0", 1.0),
            (true, "5", 1.0),
            // Overflow is not a number, as `StringToDouble` gives false for it.
            (true, "1e400", 0.0),
            (true, "-1", 0.0),
        ];
        for (enabled, rate_param, expected) in cases {
            let features = toggle(
                if enabled { None } else { Some(false) },
                &[(PERFORMANCE_MEASUREMENT_RATE_PARAMETER_NAME, rate_param)],
            );
            let config = if enabled {
                exactly_one_extra_enabled_config(&features)
            } else {
                exactly_one_enabled_config(&features)
            };
            assert_eq!(
                expected, config.activation_options.performance_measurement_rate,
                "rate param {rate_param:?}"
            );
        }
    }

    #[test]
    fn ruleset_flavor() {
        let cases = [
            (false, "", ""),
            (false, "a", ""),
            (false, "test value", ""),
            (true, "", ""),
            (true, "a", "a"),
            (true, "test value", "test value"),
        ];
        for (enabled, flavor_param, expected) in cases {
            let features = toggle(
                if enabled { None } else { Some(false) },
                &[(RULESET_FLAVOR_PARAMETER_NAME, flavor_param)],
            );
            let config = if enabled {
                exactly_one_extra_enabled_config(&features)
            } else {
                exactly_one_enabled_config(&features)
            };
            assert_eq!(expected, config.general_settings.ruleset_flavor);
        }
    }

    #[test]
    fn lexicographically_greatest_ruleset_flavor() {
        let cases: Vec<(&str, Vec<&str>)> = vec![
            ("", vec![]),
            ("", vec![""]),
            ("a", vec!["a"]),
            ("e", vec!["e"]),
            ("foo", vec!["foo"]),
            ("", vec!["", ""]),
            ("a", vec!["a", ""]),
            ("a", vec!["", "a"]),
            ("a", vec!["a", "a"]),
            ("c", vec!["b", "", "c"]),
            ("b", vec!["", "b", "a"]),
            ("aa", vec!["", "a", "aa"]),
            ("b", vec!["", "a", "aa", "b"]),
            ("foo", vec!["foo", "bar", "b", ""]),
            ("2.1", vec!["2", "2.1", "1.3", ""]),
            ("3", vec!["2", "2.1", "1.3", "3"]),
        ];
        for (expected, flavors) in cases {
            reset_cache();
            let configs = flavors
                .iter()
                .map(|flavor| {
                    let mut config = Configuration::default();
                    config.general_settings.ruleset_flavor = (*flavor).to_owned();
                    config
                })
                .collect();
            let _scoped = ScopedConfigurator::new(Some(configs));
            let features = FeatureList::default();
            assert_eq!(
                expected,
                get_enabled_configurations(&features).lexicographically_greatest_ruleset_flavor()
            );
        }
    }

    #[test]
    fn enabled_configurations_feature_disabled() {
        let features = toggle(Some(false), &[]);
        let configs = get_enabled_configurations(&features);
        assert_eq!(
            &[Configuration::default()][..],
            configs.configs_by_decreasing_priority()
        );
        assert_eq!("", configs.lexicographically_greatest_ruleset_flavor());
    }

    #[test]
    fn enabled_configurations_feature_enabled_with_no_parameters() {
        let features = toggle(Some(true), &[]);
        let configs = get_enabled_configurations(&features);
        assert_eq!(
            &[
                Configuration::make_preset_for_live_run_on_phishing_sites(),
                Configuration::make_preset_for_live_run_for_better_ads(),
                Configuration::make_preset_for_performance_testing_dry_run_on_all_sites(),
                Configuration::default(),
            ][..],
            configs.configs_by_decreasing_priority()
        );
        assert_eq!("", configs.lexicographically_greatest_ruleset_flavor());
    }

    /// Checks that enabling `name` with the given parameters gives the preset.
    fn expect_params_generate_preset(preset: Configuration, params: &[(&str, &str)]) {
        let features = toggle(Some(true), params);
        let configs = get_enabled_configurations(&features);
        assert!(configs.configs_by_decreasing_priority().contains(&preset));
    }

    fn expect_preset_can_be_enabled_by_name(preset: Configuration, name: &str) {
        let features = toggle(Some(true), &[(ENABLE_PRESETS_PARAMETER_NAME, name)]);
        let configs = get_enabled_configurations(&features);
        assert_eq!(
            &[
                Configuration::make_preset_for_live_run_on_phishing_sites(),
                Configuration::make_preset_for_live_run_for_better_ads(),
                preset,
                Configuration::default(),
            ][..],
            configs.configs_by_decreasing_priority()
        );
    }

    #[test]
    fn preset_for_performance_testing_dry_run_on_all_sites() {
        expect_preset_can_be_enabled_by_name(
            Configuration::make_preset_for_performance_testing_dry_run_on_all_sites(),
            PRESET_PERFORMANCE_TESTING_DRY_RUN_ON_ALL_SITES,
        );
        expect_params_generate_preset(
            Configuration::make_preset_for_performance_testing_dry_run_on_all_sites(),
            &[
                (ACTIVATION_LEVEL_PARAMETER_NAME, ACTIVATION_LEVEL_DRY_RUN),
                (ACTIVATION_SCOPE_PARAMETER_NAME, ACTIVATION_SCOPE_ALL_SITES),
                (ACTIVATION_PRIORITY_PARAMETER_NAME, "500"),
                (PERFORMANCE_MEASUREMENT_RATE_PARAMETER_NAME, "0.01"),
            ],
        );
    }

    #[test]
    fn preset_for_live_run_on_better_ads_sites() {
        let config = Configuration::make_preset_for_live_run_for_better_ads();
        assert_eq!(
            ActivationList::BetterAds,
            config.activation_conditions.activation_list
        );
        assert_eq!(
            ActivationScope::ActivationList,
            config.activation_conditions.activation_scope
        );
        assert_eq!(800, config.activation_conditions.priority);
        assert_eq!(
            ActivationLevel::kEnabled,
            config.activation_options.activation_level
        );
        assert_eq!(0.0, config.activation_options.performance_measurement_rate);
    }

    #[test]
    fn configuration_priorities() {
        let expected = vec![
            Configuration::make_preset_for_live_run_on_phishing_sites(),
            Configuration::make_preset_for_live_run_for_better_ads(),
            Configuration::make_preset_for_performance_testing_dry_run_on_all_sites(),
            Configuration::default(),
        ];
        let shuffled = vec![
            expected[2].clone(),
            expected[3].clone(),
            expected[0].clone(),
            expected[1].clone(),
        ];
        let _scoped = ScopedConfigurator::new(Some(shuffled));
        let features = FeatureList::default();
        assert_eq!(
            expected,
            get_enabled_configurations(&features).configs_by_decreasing_priority()
        );
    }

    #[test]
    fn enable_disable_multiple_presets() {
        let phishing = PRESET_LIVE_RUN_ON_PHISHING_SITES;
        let perf_test = PRESET_PERFORMANCE_TESTING_DRY_RUN_ON_ALL_SITES;
        let bas = PRESET_LIVE_RUN_FOR_BETTER_ADS;
        // The default config comes from the empty experimental configuration.
        let empty_config = vec![Configuration::default()];
        let small_config = vec![
            Configuration::make_preset_for_live_run_on_phishing_sites(),
            Configuration::make_preset_for_live_run_for_better_ads(),
            Configuration::default(),
        ];
        let default_config = vec![
            Configuration::make_preset_for_live_run_on_phishing_sites(),
            Configuration::make_preset_for_live_run_for_better_ads(),
            Configuration::make_preset_for_performance_testing_dry_run_on_all_sites(),
            Configuration::default(),
        ];
        let cases: Vec<(String, String, Vec<Configuration>)> = vec![
            (String::new(), String::new(), default_config.clone()),
            ("garbage1".into(), "garbage2".into(), default_config.clone()),
            (
                String::new(),
                format!("{phishing},{perf_test},{bas}"),
                empty_config.clone(),
            ),
            (phishing.into(), perf_test.into(), small_config.clone()),
            (perf_test.into(), "garbage".into(), default_config.clone()),
            (
                perf_test.into(),
                perf_test.to_ascii_uppercase(),
                small_config.clone(),
            ),
            (
                format!("{perf_test},{phishing},{bas}"),
                format!(",,garbage, ,{perf_test},{phishing},{bas}"),
                empty_config.clone(),
            ),
            (
                format!(
                    "{},{}",
                    phishing.to_ascii_uppercase(),
                    perf_test.to_ascii_uppercase()
                ),
                String::new(),
                default_config.clone(),
            ),
            (
                format!(",, ,{perf_test},,{phishing}"),
                String::new(),
                default_config.clone(),
            ),
            (
                format!("garbage,garbage2,{perf_test},{phishing}"),
                String::new(),
                default_config.clone(),
            ),
        ];
        for (enable_list, disable_list, expected) in cases {
            let features = toggle(
                Some(true),
                &[
                    (ENABLE_PRESETS_PARAMETER_NAME, &enable_list),
                    (DISABLE_PRESETS_PARAMETER_NAME, &disable_list),
                ],
            );
            let configs = get_enabled_configurations(&features);
            assert_eq!(
                expected.as_slice(),
                configs.configs_by_decreasing_priority(),
                "enable {enable_list:?} disable {disable_list:?}"
            );
            assert_eq!("", configs.lexicographically_greatest_ruleset_flavor());
        }
    }

    #[test]
    fn enable_multiple_presets_and_experimental_config() {
        let phishing = PRESET_LIVE_RUN_ON_PHISHING_SITES;
        let perf_test = PRESET_PERFORMANCE_TESTING_DRY_RUN_ON_ALL_SITES;
        let bas = PRESET_LIVE_RUN_FOR_BETTER_ADS;
        let test_ruleset_flavor = "foobar";
        let features = toggle(
            Some(true),
            &[
                (
                    ENABLE_PRESETS_PARAMETER_NAME,
                    &format!("{phishing},{perf_test},{bas}"),
                ),
                (ACTIVATION_LEVEL_PARAMETER_NAME, ACTIVATION_LEVEL_DRY_RUN),
                (
                    ACTIVATION_SCOPE_PARAMETER_NAME,
                    ACTIVATION_SCOPE_ACTIVATION_LIST,
                ),
                (ACTIVATION_LISTS_PARAMETER_NAME, ACTIVATION_LIST_BETTER_ADS),
                (ACTIVATION_PRIORITY_PARAMETER_NAME, "750"),
                (RULESET_FLAVOR_PARAMETER_NAME, test_ruleset_flavor),
            ],
        );
        let mut experimental = Configuration::new(
            ActivationLevel::kDryRun,
            ActivationScope::ActivationList,
            ActivationList::BetterAds,
        );
        experimental.activation_conditions.priority = 750;
        experimental.general_settings.ruleset_flavor = test_ruleset_flavor.to_owned();
        let configs = get_enabled_configurations(&features);
        assert_eq!(
            &[
                Configuration::make_preset_for_live_run_on_phishing_sites(),
                Configuration::make_preset_for_live_run_for_better_ads(),
                experimental,
                Configuration::make_preset_for_performance_testing_dry_run_on_all_sites(),
            ][..],
            configs.configs_by_decreasing_priority()
        );
        assert_eq!(
            test_ruleset_flavor,
            configs.lexicographically_greatest_ruleset_flavor()
        );
    }

    #[test]
    fn ad_tagging_enables_dry_run() {
        let dryrun = Configuration::make_preset_for_performance_testing_dry_run_on_all_sites();
        reset_cache();
        let mut features = FeatureList::default();
        features.set_enabled(&AD_TAGGING, true);
        assert!(has_enabled_configuration(&dryrun, &features));
    }

    #[test]
    fn ad_tagging_disabled_disables_dry_run() {
        let dryrun = Configuration::make_preset_for_performance_testing_dry_run_on_all_sites();
        reset_cache();
        let mut features = FeatureList::default();
        features.set_enabled(&AD_TAGGING, false);
        assert!(!has_enabled_configuration(&dryrun, &features));
    }

    #[test]
    fn activation_state_measures_only_when_drawn() {
        let mut config = Configuration::default();
        config.activation_options.performance_measurement_rate = 1.0;
        let random = TestRandom::default();
        let state = config.get_activation_state(
            ActivationLevel::kEnabled,
            SubresourceFilterDisabledReason::kUnknown,
            true,
            &random,
        );
        assert!(state.measure_performance);
        assert!(state.enable_logging);
        let state = config.get_activation_state(
            ActivationLevel::kEnabled,
            SubresourceFilterDisabledReason::kUnknown,
            false,
            &random,
        );
        assert!(!state.measure_performance);
    }

    #[test]
    fn configuration_display_is_json() {
        let config = Configuration::make_preset_for_live_run_for_better_ads();
        assert_eq!(
            r#"{"activation_conditions":{"activation_list":"BETTER_ADS","activation_scope":"ACTIVATION_LIST","priority":800},"activation_level":"2","performance_measurement_rate":0,"ruleset_flavor":""}"#,
            config.to_string()
        );
    }

    #[test]
    fn parse_int_is_best_effort() {
        assert_eq!(0, parse_int(""));
        assert_eq!(42, parse_int("42garbage"));
        assert_eq!(-7, parse_int("  -7"));
        assert_eq!(i32::MAX, parse_int("99999999999999"));
        assert_eq!(i32::MIN, parse_int("-99999999999999"));
    }
}
