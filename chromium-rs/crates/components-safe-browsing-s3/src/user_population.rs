// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/browser/user_population.{h,cc}`.

use chromium_base::feature::{Feature, FeatureList};
use chromium_proto::components::safe_browsing::core::common::proto::csd::{
    ChromeUserPopulation, ChromeUserPopulation_UserPopulation,
};
use components_feature_engagement_s1::version_info_with_user_agent::{
    get_product_name_and_version_for_user_agent, BaseVersionInfo,
};
use components_prefs_s2::pref_service::PrefService;
use components_safe_browsing_s2::utils::{get_profile_management_status, BrowserPolicyConnector};

use crate::safe_browsing_prefs::{
    is_enhanced_protection_enabled, is_extended_reporting_enabled, is_safe_browsing_enabled,
};

/// `unified_consent::prefs::kUrlKeyedAnonymizedDataCollectionEnabled`. The
/// `components/unified_consent/pref_names.h` header is not in the crates, so
/// its one name is written here.
pub const URL_KEYED_ANONYMIZED_DATA_COLLECTION_ENABLED: &str =
    "url_keyed_anonymized_data_collection.enabled";

/// The field trial that `base::FeatureList::GetFieldTrial` returns: the trial
/// name, and `FieldTrial::GetGroupNameWithoutActivation()`.
///
/// The field trial registry is not in the crates. A caller that has one
/// implements [`FieldTrialLookup`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldTrialGroup {
    pub trial_name: String,
    pub group_name_without_activation: String,
}

/// `base::FeatureList::GetFieldTrial(feature)`. `None` when the feature has
/// no field trial.
pub trait FieldTrialLookup {
    fn get_field_trial(&self, feature: &Feature) -> Option<FieldTrialGroup>;
}

/// `GetUserPopulationPref`. `prefs` may be null in C++, which is `None`.
#[must_use]
pub fn get_user_population_pref(
    prefs: Option<&PrefService>,
    features: &FeatureList,
) -> ChromeUserPopulation_UserPopulation {
    if let Some(prefs) = prefs {
        if is_enhanced_protection_enabled(prefs) {
            return ChromeUserPopulation_UserPopulation::ENHANCED_PROTECTION;
        } else if is_extended_reporting_enabled(prefs, features) {
            return ChromeUserPopulation_UserPopulation::EXTENDED_REPORTING;
        } else if is_safe_browsing_enabled(prefs) {
            return ChromeUserPopulation_UserPopulation::SAFE_BROWSING;
        }
    }
    ChromeUserPopulation_UserPopulation::UNKNOWN_USER_POPULATION
}

/// The arguments of `GetUserPopulation` that are not in the proto.
#[derive(Clone, Copy)]
pub struct UserPopulationInputs<'a> {
    /// `prefs`, which may be null.
    pub prefs: Option<&'a PrefService>,
    pub is_incognito: bool,
    pub is_history_sync_active: bool,
    pub is_signed_in: bool,
    pub is_under_advanced_protection: bool,
    /// Whether the build is ChromeOS, which picks the profile management
    /// branch of `GetProfileManagementStatus`.
    pub chromeos: bool,
    /// `browser_policy_connector`, which may be null.
    pub browser_policy_connector: Option<&'a dyn BrowserPolicyConnector>,
    /// `num_profiles`: the state is optional, as not every embedder has it.
    pub num_profiles: Option<usize>,
    /// `num_loaded_profiles`, as above.
    pub num_loaded_profiles: Option<usize>,
    /// The version of the build, for `version_info::GetProductNameAndVersionForUserAgent()`.
    pub version: &'a dyn BaseVersionInfo,
    /// `version_info::GetOSType()`, which the caller supplies.
    pub os_type: &'a str,
}

/// `GetUserPopulation`.
#[must_use]
pub fn get_user_population(
    features: &FeatureList,
    inputs: &UserPopulationInputs<'_>,
) -> ChromeUserPopulation {
    let mut population = ChromeUserPopulation {
        user_population: Some(get_user_population_pref(inputs.prefs, features)),
        ..ChromeUserPopulation::default()
    };
    if let Some(prefs) = inputs.prefs {
        population.is_mbb_enabled =
            Some(prefs.get_boolean(URL_KEYED_ANONYMIZED_DATA_COLLECTION_ENABLED));
    }
    population.is_incognito = Some(inputs.is_incognito);
    population.is_history_sync_enabled = Some(inputs.is_history_sync_active);
    population.is_under_advanced_protection = Some(inputs.is_under_advanced_protection);
    population.profile_management_status = Some(get_profile_management_status(
        inputs.chromeos,
        inputs.browser_policy_connector,
    ));
    population.user_agent = Some(format!(
        "{}/{}",
        get_product_name_and_version_for_user_agent(inputs.version),
        inputs.os_type
    ));
    if let Some(num_profiles) = inputs.num_profiles {
        // The proto field is int32. The C++ implicit conversion truncates.
        population.number_of_profiles = Some(num_profiles as i32);
    }
    if let Some(num_loaded_profiles) = inputs.num_loaded_profiles {
        population.number_of_loaded_profiles = Some(num_loaded_profiles as i32);
    }
    population.is_signed_in = Some(inputs.is_signed_in);
    population
}

/// `GetExperimentStatus`. Adds `trial.group` to `finch_active_groups` for each
/// feature whose group is an experiment (its name has `Enabled` or `Control`)
/// and is not a preperiod group.
pub fn get_experiment_status(
    experiments: &[&Feature],
    field_trials: &dyn FieldTrialLookup,
    population: &mut ChromeUserPopulation,
) {
    for feature in experiments {
        let Some(field_trial) = field_trials.get_field_trial(feature) else {
            continue;
        };
        let trial = &field_trial.trial_name;
        let group = &field_trial.group_name_without_activation;
        let is_experimental = group.contains("Enabled") || group.contains("Control");
        let is_preperiod = group.contains("Preperiod");
        if is_experimental && !is_preperiod {
            population
                .finch_active_groups
                .push(format!("{trial}.{group}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::SimplePrefRegistry;
    use crate::safe_browsing_prefs::{
        register_profile_prefs, set_extended_reporting_pref_for_tests, set_safe_browsing_state,
        SafeBrowsingState,
    };
    use crate::test_support::make_service;
    use chromium_base::time::TestClock;
    use components_prefs_s2::pref_service::PrefService;
    use std::collections::BTreeMap;
    use std::rc::Rc;

    static TEST_COOKIE_THEFT_FEATURE: Feature = Feature {
        name: "TestCookieTheftFeature",
        enabled_by_default: false,
    };

    /// A field trial registry for tests.
    #[derive(Default)]
    struct Trials(BTreeMap<&'static str, FieldTrialGroup>);

    impl FieldTrialLookup for Trials {
        fn get_field_trial(&self, feature: &Feature) -> Option<FieldTrialGroup> {
            self.0.get(feature.name).cloned()
        }
    }

    fn trial(name: &str, group: &str) -> FieldTrialGroup {
        FieldTrialGroup {
            trial_name: name.to_owned(),
            group_name_without_activation: group.to_owned(),
        }
    }

    /// `CreatePrefService`: the profile prefs, and the unified consent pref.
    fn create_pref_service() -> (Rc<PrefService>, Rc<crate::test_support::MemoryPrefStore>) {
        make_service(|registry| {
            register_profile_prefs(registry, &FeatureList::default());
            registry.register_boolean_pref(URL_KEYED_ANONYMIZED_DATA_COLLECTION_ENABLED, false, 0);
        })
    }

    /// The version that the tests run with, as `version_info` reports it.
    struct FixedVersion;

    impl BaseVersionInfo for FixedVersion {
        fn version_number(&self) -> String {
            "120.0.6099.1".to_owned()
        }
        fn major_version_number(&self) -> String {
            "120".to_owned()
        }
    }

    static FIXED_VERSION: FixedVersion = FixedVersion;

    /// The inputs of `GetUserPopulation` that a test does not change.
    fn inputs(prefs: &PrefService) -> UserPopulationInputs<'_> {
        UserPopulationInputs {
            prefs: Some(prefs),
            is_incognito: false,
            is_history_sync_active: false,
            is_signed_in: false,
            is_under_advanced_protection: false,
            chromeos: false,
            browser_policy_connector: None,
            num_profiles: None,
            num_loaded_profiles: None,
            version: &FIXED_VERSION,
            os_type: "Linux",
        }
    }

    fn population_of(features: &FeatureList, prefs: &PrefService) -> ChromeUserPopulation {
        get_user_population(features, &inputs(prefs))
    }

    fn user_population_of(
        population: &ChromeUserPopulation,
    ) -> ChromeUserPopulation_UserPopulation {
        population
            .user_population
            .unwrap_or(ChromeUserPopulation_UserPopulation::UNKNOWN_USER_POPULATION)
    }

    fn set_state(prefs: &PrefService, features: &FeatureList, state: SafeBrowsingState) {
        set_safe_browsing_state(prefs, features, &TestClock::default(), state, false, false);
    }

    #[test]
    fn populates_population_without_sber_deprecation() {
        let mut features = FeatureList::default();
        features.set_enabled(
            &components_safe_browsing_s2::features::EXTENDED_REPORTING_REMOVE_PREF_DEPENDENCY,
            false,
        );
        let (prefs, _store) = create_pref_service();
        set_state(&prefs, &features, SafeBrowsingState::StandardProtection);
        let population = population_of(&features, &prefs);
        assert_eq!(
            user_population_of(&population),
            ChromeUserPopulation_UserPopulation::SAFE_BROWSING
        );

        set_state(&prefs, &features, SafeBrowsingState::EnhancedProtection);
        let population = population_of(&features, &prefs);
        assert_eq!(
            user_population_of(&population),
            ChromeUserPopulation_UserPopulation::ENHANCED_PROTECTION
        );

        set_state(&prefs, &features, SafeBrowsingState::StandardProtection);
        set_extended_reporting_pref_for_tests(&prefs, true);
        let population = population_of(&features, &prefs);
        assert_eq!(
            user_population_of(&population),
            ChromeUserPopulation_UserPopulation::EXTENDED_REPORTING
        );
    }

    #[test]
    fn populates_population() {
        let mut features = FeatureList::default();
        features.set_enabled(
            &components_safe_browsing_s2::features::EXTENDED_REPORTING_REMOVE_PREF_DEPENDENCY,
            true,
        );
        let (prefs, _store) = create_pref_service();
        set_state(&prefs, &features, SafeBrowsingState::StandardProtection);
        let population = population_of(&features, &prefs);
        assert_eq!(
            user_population_of(&population),
            ChromeUserPopulation_UserPopulation::SAFE_BROWSING
        );

        set_state(&prefs, &features, SafeBrowsingState::EnhancedProtection);
        let population = population_of(&features, &prefs);
        assert_eq!(
            user_population_of(&population),
            ChromeUserPopulation_UserPopulation::ENHANCED_PROTECTION
        );
    }

    #[test]
    fn populates_population_esb_ignores_sber_pref() {
        let mut features = FeatureList::default();
        features.set_enabled(
            &components_safe_browsing_s2::features::EXTENDED_REPORTING_REMOVE_PREF_DEPENDENCY,
            true,
        );
        let (prefs, _store) = create_pref_service();
        set_state(&prefs, &features, SafeBrowsingState::StandardProtection);
        set_extended_reporting_pref_for_tests(&prefs, true);
        let population = population_of(&features, &prefs);
        assert_eq!(
            user_population_of(&population),
            ChromeUserPopulation_UserPopulation::SAFE_BROWSING
        );
    }

    #[test]
    fn populates_mbb() {
        let features = FeatureList::default();
        let (prefs, _store) = create_pref_service();
        prefs.set_boolean(URL_KEYED_ANONYMIZED_DATA_COLLECTION_ENABLED, false);
        let population = population_of(&features, &prefs);
        assert_eq!(population.is_mbb_enabled, Some(false));

        prefs.set_boolean(URL_KEYED_ANONYMIZED_DATA_COLLECTION_ENABLED, true);
        let population = population_of(&features, &prefs);
        assert_eq!(population.is_mbb_enabled, Some(true));
    }

    #[test]
    fn populates_incognito() {
        let features = FeatureList::default();
        let (prefs, _store) = create_pref_service();
        let population = population_of(&features, &prefs);
        assert_eq!(population.is_incognito, Some(false));

        let population = get_user_population(
            &features,
            &UserPopulationInputs {
                is_incognito: true,
                ..inputs(&prefs)
            },
        );
        assert_eq!(population.is_incognito, Some(true));
    }

    #[test]
    fn populates_sync() {
        let features = FeatureList::default();
        let (prefs, _store) = create_pref_service();
        let population = get_user_population(
            &features,
            &UserPopulationInputs {
                is_history_sync_active: true,
                ..inputs(&prefs)
            },
        );
        assert!(population.is_history_sync_enabled());

        let population = population_of(&features, &prefs);
        assert!(!population.is_history_sync_enabled());
    }

    #[test]
    fn populates_signed_in() {
        let features = FeatureList::default();
        let (prefs, _store) = create_pref_service();
        let population = get_user_population(
            &features,
            &UserPopulationInputs {
                is_signed_in: true,
                ..inputs(&prefs)
            },
        );
        assert_eq!(population.is_signed_in, Some(true));

        let population = population_of(&features, &prefs);
        assert_eq!(population.is_signed_in, Some(false));
    }

    #[test]
    fn populates_advanced_protection() {
        let features = FeatureList::default();
        let (prefs, _store) = create_pref_service();
        let population = get_user_population(
            &features,
            &UserPopulationInputs {
                is_under_advanced_protection: true,
                ..inputs(&prefs)
            },
        );
        assert!(population.is_under_advanced_protection());

        let population = population_of(&features, &prefs);
        assert!(!population.is_under_advanced_protection());
    }

    #[test]
    fn populates_user_agent() {
        let features = FeatureList::default();
        let (prefs, _store) = create_pref_service();
        // The C++ test builds the same string from version_info and GetOSType.
        let population = population_of(&features, &prefs);
        assert_eq!(
            population.user_agent.as_deref(),
            Some("Chrome/120.0.6099.1/Linux")
        );
    }

    #[test]
    fn populates_profile_related_fields() {
        let features = FeatureList::default();
        let (prefs, _store) = create_pref_service();
        let population = population_of(&features, &prefs);
        assert_eq!(population.number_of_profiles.unwrap_or(0), 0);
        assert_eq!(population.number_of_loaded_profiles.unwrap_or(0), 0);

        let population = get_user_population(
            &features,
            &UserPopulationInputs {
                num_profiles: Some(3),
                num_loaded_profiles: Some(2),
                ..inputs(&prefs)
            },
        );
        assert_eq!(population.number_of_profiles, Some(3));
        assert_eq!(population.number_of_loaded_profiles, Some(2));
    }

    #[test]
    fn experiment_status_has_enabled() {
        let mut trials = Trials::default();
        trials.0.insert(
            TEST_COOKIE_THEFT_FEATURE.name,
            trial("TestCookieTheftFeature", "Enabled"),
        );
        let mut population = ChromeUserPopulation::default();
        get_experiment_status(&[&TEST_COOKIE_THEFT_FEATURE], &trials, &mut population);
        assert_eq!(
            population.finch_active_groups,
            vec!["TestCookieTheftFeature.Enabled"]
        );
    }

    #[test]
    fn experiment_status_has_control() {
        let mut trials = Trials::default();
        trials.0.insert(
            TEST_COOKIE_THEFT_FEATURE.name,
            trial("TestCookieTheftFeature", "Control"),
        );
        let mut population = ChromeUserPopulation::default();
        get_experiment_status(&[&TEST_COOKIE_THEFT_FEATURE], &trials, &mut population);
        assert_eq!(
            population.finch_active_groups,
            vec!["TestCookieTheftFeature.Control"]
        );
    }

    #[test]
    fn experiment_status_omits_default_and_preperiod() {
        let mut trials = Trials::default();
        trials.0.insert(
            TEST_COOKIE_THEFT_FEATURE.name,
            trial("TestCookieTheftFeature", "Default"),
        );
        let mut population = ChromeUserPopulation::default();
        get_experiment_status(&[&TEST_COOKIE_THEFT_FEATURE], &trials, &mut population);
        assert!(population.finch_active_groups.is_empty());

        trials.0.insert(
            TEST_COOKIE_THEFT_FEATURE.name,
            trial("TestCookieTheftFeature", "PreperiodEnabled"),
        );
        get_experiment_status(&[&TEST_COOKIE_THEFT_FEATURE], &trials, &mut population);
        assert!(population.finch_active_groups.is_empty());
    }
}
