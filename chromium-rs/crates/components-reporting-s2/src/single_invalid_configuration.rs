// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feature_engagement/internal/single_invalid_configuration.h`
//! and `.cc`.

use std::collections::BTreeMap;

use chromium_base::feature::Feature;
use components_send_tab_to_self_s1::configuration::{
    ChromeOsConfiguration, ConfigMap, Configuration, ConfigurationProvider, EventConfig,
    EventPrefixSet, FeatureConfig, GroupConfig, GroupConfigMap,
};

/// `SingleInvalidConfiguration`: a configuration that always returns the same
/// single invalid configuration, regardless of which feature or group. It also
/// holds an empty `ConfigMap`.
#[derive(Debug)]
pub struct SingleInvalidConfiguration {
    /// The invalid configuration to always return.
    invalid_feature_config: FeatureConfig,
    /// The invalid group configuration to always return.
    invalid_group_config: GroupConfig,
    /// An empty map.
    configs: ConfigMap,
    /// An empty map.
    group_configs: GroupConfigMap,
    /// An empty set. Used by the ChromeOS part of the interface.
    event_prefixes: EventPrefixSet,
}

impl Default for SingleInvalidConfiguration {
    fn default() -> Self {
        Self::new()
    }
}

impl SingleInvalidConfiguration {
    /// Creates the configuration that always returns the invalid configuration.
    pub fn new() -> Self {
        let invalid_feature_config = FeatureConfig {
            valid: false,
            used: EventConfig {
                name: "nothing_to_see_here".to_string(),
                ..Default::default()
            },
            ..Default::default()
        };
        let invalid_group_config = GroupConfig {
            valid: false,
            ..Default::default()
        };
        Self {
            invalid_feature_config,
            invalid_group_config,
            configs: BTreeMap::new(),
            group_configs: BTreeMap::new(),
            event_prefixes: EventPrefixSet::new(),
        }
    }
}

impl Configuration for SingleInvalidConfiguration {
    fn has_feature_config(&self, _feature: &Feature) -> bool {
        true
    }

    fn get_feature_config(&self, _feature: &Feature) -> &FeatureConfig {
        &self.invalid_feature_config
    }

    fn get_feature_config_by_name(&self, _feature_name: &str) -> &FeatureConfig {
        &self.invalid_feature_config
    }

    fn get_registered_feature_configs(&self) -> &ConfigMap {
        &self.configs
    }

    fn get_registered_features(&self) -> Vec<String> {
        Vec::new()
    }

    fn get_group_config(&self, _group: &Feature) -> &GroupConfig {
        &self.invalid_group_config
    }

    fn get_group_config_by_name(&self, _group_name: &str) -> &GroupConfig {
        &self.invalid_group_config
    }

    fn get_registered_group_configs(&self) -> &GroupConfigMap {
        &self.group_configs
    }

    fn get_registered_groups(&self) -> Vec<String> {
        Vec::new()
    }
}

impl ChromeOsConfiguration for SingleInvalidConfiguration {
    /// Does nothing: the configuration never changes.
    fn update_config(&mut self, _feature: &Feature, _provider: &dyn ConfigurationProvider) {}

    fn get_registered_allowed_event_prefixes(&self) -> &EventPrefixSet {
        &self.event_prefixes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static SINGLE_TEST_FEATURE_FOO: Feature = Feature {
        name: "test_foo",
        enabled_by_default: false,
    };
    static SINGLE_TEST_FEATURE_BAR: Feature = Feature {
        name: "test_bar",
        enabled_by_default: false,
    };
    static SINGLE_TEST_GROUP_BAZ: Feature = Feature {
        name: "test_group_baz",
        enabled_by_default: false,
    };
    static SINGLE_TEST_GROUP_QUX: Feature = Feature {
        name: "test_group_qux",
        enabled_by_default: false,
    };

    #[test]
    fn all_configurations_are_invalid() {
        let configuration = SingleInvalidConfiguration::new();
        let foo_config = configuration.get_feature_config(&SINGLE_TEST_FEATURE_FOO);
        assert!(!foo_config.valid);
        let bar_config = configuration.get_feature_config(&SINGLE_TEST_FEATURE_BAR);
        assert!(!bar_config.valid);
        let baz_group_config = configuration.get_group_config(&SINGLE_TEST_GROUP_BAZ);
        assert!(!baz_group_config.valid);
        let qux_group_config = configuration.get_group_config(&SINGLE_TEST_GROUP_QUX);
        assert!(!qux_group_config.valid);
    }
}
