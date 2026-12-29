// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/feature_registry/settings_ui_registry`.

use std::cell::RefCell;

use components_optimization_guide_s1::feature_keys::UserVisibleFeatureKey;
use components_optimization_guide_s2::enterprise_policy_registry::EnterprisePolicyPref;

/// Metadata of a feature that is shown on the chrome://settings/ai page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsUiMetadata {
    // Name of the feature for histograms. This should only contain ASCII
    // characters.
    name: String,
    // The enum representing the feature.
    user_visible_feature_key: UserVisibleFeatureKey,
    // The pref to control the enterprise policy setting of the feature.
    enterprise_policy: EnterprisePolicyPref,
}

impl SettingsUiMetadata {
    /// # Panics
    ///
    /// Panics if `name` is not ASCII (the C++ `CHECK(base::IsStringASCII(name))`).
    pub fn new(
        name: String,
        user_visible_feature_key: UserVisibleFeatureKey,
        enterprise_policy: EnterprisePolicyPref,
    ) -> Self {
        assert!(name.is_ascii(), "SettingsUiMetadata name must be ASCII");
        Self {
            name,
            user_visible_feature_key,
            enterprise_policy,
        }
    }

    /// `name()`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// `enterprise_policy()`.
    pub fn enterprise_policy(&self) -> EnterprisePolicyPref {
        self.enterprise_policy
    }

    /// `user_visible_feature_key()`.
    pub fn user_visible_feature_key(&self) -> UserVisibleFeatureKey {
        self.user_visible_feature_key
    }
}

/// The registry of settings UI features.
///
/// The C++ `SettingsUiRegistry::GetInstance()` is a process-wide singleton.
/// Here the instance is per thread, see [`SettingsUiRegistry::with_instance`].
#[derive(Debug, Default)]
pub struct SettingsUiRegistry {
    features: Vec<SettingsUiMetadata>,
}

thread_local! {
    static INSTANCE: RefCell<SettingsUiRegistry> = RefCell::new(SettingsUiRegistry::new());
}

impl SettingsUiRegistry {
    /// Creates an empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Runs `f` with this thread's registry, the equivalent of
    /// `SettingsUiRegistry::GetInstance()`.
    ///
    /// # Panics
    ///
    /// Panics if `f` re-enters `with_instance` on the same thread.
    pub fn with_instance<R>(f: impl FnOnce(&mut SettingsUiRegistry) -> R) -> R {
        INSTANCE.with(|registry| f(&mut registry.borrow_mut()))
    }

    /// Registers a feature to use the chrome://settings/ai page.
    ///
    /// # Panics
    ///
    /// Panics if a feature with the same key or the same name is already registered
    /// (the C++ `CHECK`s).
    pub fn register(&mut self, new_metadata: SettingsUiMetadata) {
        for metadata in &self.features {
            assert!(
                metadata.user_visible_feature_key() != new_metadata.user_visible_feature_key(),
                "feature key already registered"
            );
            assert!(
                metadata.name() != new_metadata.name(),
                "feature name already registered"
            );
        }
        self.features.push(new_metadata);
    }

    /// Returns the metadata for `feature`, or `None` if no registered feature
    /// has that key.
    pub fn get_feature(&self, feature: UserVisibleFeatureKey) -> Option<&SettingsUiMetadata> {
        self.features
            .iter()
            .find(|metadata| metadata.user_visible_feature_key() == feature)
    }

    /// Removes all registered features.
    pub fn clear_for_testing(&mut self) {
        self.features.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register() {
        let mut registry = SettingsUiRegistry::new();
        let enterprise_policy = EnterprisePolicyPref::new("policy_name");
        let metadata = SettingsUiMetadata::new(
            "Test".to_string(),
            UserVisibleFeatureKey::Compose,
            enterprise_policy,
        );
        registry.register(metadata);

        let metadata_from_registry = registry.get_feature(UserVisibleFeatureKey::Compose);
        assert!(metadata_from_registry.is_some());
        let metadata_from_registry = metadata_from_registry.unwrap_or_else(|| unreachable!());
        assert_eq!(metadata_from_registry.name(), "Test");
        assert_eq!(
            metadata_from_registry.enterprise_policy().name(),
            "policy_name"
        );
        assert!(registry
            .get_feature(UserVisibleFeatureKey::WallpaperSearch)
            .is_none());
        registry.clear_for_testing();
        assert!(registry
            .get_feature(UserVisibleFeatureKey::Compose)
            .is_none());
    }
}
