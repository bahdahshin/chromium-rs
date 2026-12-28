// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/manifest_broker/asset_priorities.{h,cc}`.

use std::collections::{HashMap, HashSet};

use components_omnibox_s2::usage_tracker::{Priority as UsagePriority, UsageTracker};
use components_optimization_guide_s4::manifest::Manifest;

/// `AssetPriority`. The order of the variants is the order of the priorities,
/// so a higher priority compares greater.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AssetPriority {
    /// Unconditionally uninstalled when auto removal is disabled, because the
    /// user explicitly requested uninstall.
    Uninstall = 0,
    /// Evicted only when auto removal is enabled, otherwise retained on disk.
    Evictable = 1,
    Retain = 2,
    BestEffort = 3,
    UserBlocking = 4,
}

/// `ToAssetPriority(UsageTracker::Priority)`.
fn to_asset_priority(priority: UsagePriority) -> AssetPriority {
    match priority {
        UsagePriority::Evictable => AssetPriority::Evictable,
        UsagePriority::Retain => AssetPriority::Retain,
        UsagePriority::BestEffort => AssetPriority::BestEffort,
        UsagePriority::UserBlocking => AssetPriority::UserBlocking,
    }
}

/// `AssetPriorities`: the priority of each asset of a manifest.
#[derive(Clone, Debug, Default)]
pub struct AssetPriorities {
    priorities: HashMap<String, AssetPriority>,
}

impl AssetPriorities {
    /// `AssetPriorities()`: no asset has a priority.
    pub fn new() -> Self {
        Self::default()
    }

    /// `AssetPriorities(manifest, usage_tracker)`: computes the priorities of
    /// all use cases in `manifest` based on `usage_tracker`.
    pub fn from_manifest(manifest: &Manifest, usage_tracker: &UsageTracker<'_>) -> Self {
        let mut priorities = Self::new();
        for (use_case_name, use_case_config) in &manifest.get_device_category_config().use_cases {
            let required = manifest.get_required_assets(use_case_name);
            let empty = HashSet::new();
            let required = required.unwrap_or(&empty);
            if usage_tracker.is_uninstall_requested(use_case_name) {
                priorities.raise(AssetPriority::Uninstall, required);
            } else if usage_tracker.has_use_case_usage(use_case_name) {
                // Skip use cases that have never been used.
                // `get_priority()` returns `Evictable` for both expired (>45d)
                // and never-used use cases; raising `Evictable` for a never-used
                // use case would overwrite `Uninstall` on shared assets.
                let mut priority = to_asset_priority(usage_tracker.get_priority(use_case_name));
                if manifest.is_solution_quarantined(&use_case_config.solution_recipe_id) {
                    // Retain installed weights without triggering downloads when
                    // quarantined.
                    priority = priority.min(AssetPriority::Retain);
                }
                priorities.raise(priority, required);
            }
        }
        priorities
    }

    /// `Raise(priority, assets)`: raises each asset to at least `priority`.
    pub fn raise(&mut self, priority: AssetPriority, assets: &HashSet<String>) {
        for asset in assets {
            let entry = self.priorities.entry(asset.clone()).or_insert(priority);
            *entry = (*entry).max(priority);
        }
    }

    /// `Clear()`.
    pub fn clear(&mut self) {
        self.priorities.clear();
    }

    /// `IsAtLeast(priority, asset_id)`. An unknown asset has `Evictable`.
    pub fn is_at_least(&self, priority: AssetPriority, asset_id: &str) -> bool {
        let asset_priority = self
            .priorities
            .get(asset_id)
            .copied()
            .unwrap_or(AssetPriority::Evictable);
        asset_priority >= priority
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model_execution_features_controller::test_pref_store::make_service;
    use chromium_base::feature::FeatureList;
    use chromium_base::metrics::Histograms;
    use chromium_base::time::{TestClock, TimeDelta};
    use chromium_base::value::{Dict, Value};
    use chromium_proto::components::optimization_guide::proto::manifest::{
        BaseModelRecipe_BackendType, BaseModelRecipe_PerformanceHint, SolutionRecipe_ServingPolicy,
    };
    use components_omnibox_s2::features;
    use components_omnibox_s2::usage_tracker::{Priority as UsagePriority, RETENTION_PERIOD};
    use components_optimization_guide_s1::on_device_prefs::localstate::{
        LAST_USAGE_BY_FEATURE, ON_DEVICE_AI_AUTO_REMOVE_UNUSED_MODELS_ENABLED,
    };
    use components_optimization_guide_s10::manifest_builder::{
        adaptation_recipe, base_model_recipe, file_reference, on_demand_component, solution_recipe,
        solution_recipe_with_policy, BaseModelRecipeArgs, DeviceUseCase, ManifestBuilder,
    };
    use components_optimization_guide_s4::manifest::{
        DeviceCategory, Manifest, K_MANIFEST_ASSET_NAME, ON_DEVICE_MODEL_QUARANTINE,
    };
    use components_prefs_s1::pref_registry::{
        PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS,
    };
    use components_update_client_s1::version::Version;
    use std::path::Path;
    use std::rc::Rc;

    fn set(names: &[&str]) -> HashSet<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    fn generic_recipe_args() -> BaseModelRecipeArgs {
        BaseModelRecipeArgs::new(
            BaseModelRecipe_BackendType::BACKEND_TYPE_CPU,
            BaseModelRecipe_PerformanceHint::PERFORMANCE_HINT_FASTEST_INFERENCE,
            vec![1],
            1024,
        )
    }

    /// The prefs that `register_local_state_prefs` registers and the usage
    /// tracker reads. The `PrefRegistrySimple` of the port does not give out its
    /// `PrefRegistry`, so the two registrations are made directly.
    fn register_usage_prefs(registry: &PrefRegistry) {
        registry.register_preference(
            LAST_USAGE_BY_FEATURE,
            Value::Dict(Dict::new()),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
        registry.register_preference(
            ON_DEVICE_AI_AUTO_REMOVE_UNUSED_MODELS_ENABLED,
            Value::Bool(true),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
    }

    fn cpu_use_case(name: &str) -> DeviceUseCase {
        DeviceUseCase {
            device: DeviceCategory::Cpu,
            use_case: name.to_string(),
        }
    }

    #[test]
    fn raise_and_is_at_least() {
        let mut priorities = AssetPriorities::new();
        priorities.raise(AssetPriority::Uninstall, &set(&["uninstall_asset"]));
        priorities.raise(AssetPriority::Evictable, &set(&["evictable_asset"]));
        priorities.raise(AssetPriority::Retain, &set(&["retain_asset"]));
        priorities.raise(AssetPriority::BestEffort, &set(&["best_effort_asset"]));
        priorities.raise(AssetPriority::UserBlocking, &set(&["user_blocking_asset"]));

        assert!(priorities.is_at_least(AssetPriority::Uninstall, "uninstall_asset"));
        assert!(!priorities.is_at_least(AssetPriority::Evictable, "uninstall_asset"));
        assert!(priorities.is_at_least(AssetPriority::Evictable, "evictable_asset"));
        assert!(!priorities.is_at_least(AssetPriority::Retain, "evictable_asset"));
        assert!(priorities.is_at_least(AssetPriority::Evictable, "retain_asset"));
        assert!(priorities.is_at_least(AssetPriority::Retain, "retain_asset"));
        assert!(!priorities.is_at_least(AssetPriority::BestEffort, "retain_asset"));
        assert!(!priorities.is_at_least(AssetPriority::UserBlocking, "retain_asset"));
        assert!(priorities.is_at_least(AssetPriority::Evictable, "best_effort_asset"));
        assert!(priorities.is_at_least(AssetPriority::Retain, "best_effort_asset"));
        assert!(priorities.is_at_least(AssetPriority::BestEffort, "best_effort_asset"));
        assert!(!priorities.is_at_least(AssetPriority::UserBlocking, "best_effort_asset"));
        assert!(priorities.is_at_least(AssetPriority::Evictable, "user_blocking_asset"));
        assert!(priorities.is_at_least(AssetPriority::Retain, "user_blocking_asset"));
        assert!(priorities.is_at_least(AssetPriority::BestEffort, "user_blocking_asset"));
        assert!(priorities.is_at_least(AssetPriority::UserBlocking, "user_blocking_asset"));

        // Unknown assets default to Evictable.
        assert!(priorities.is_at_least(AssetPriority::Evictable, "unknown_asset"));
        assert!(!priorities.is_at_least(AssetPriority::Retain, "unknown_asset"));
        assert!(!priorities.is_at_least(AssetPriority::BestEffort, "unknown_asset"));

        // Raising to a lower priority does not decrease existing priority.
        priorities.raise(AssetPriority::BestEffort, &set(&["user_blocking_asset"]));
        assert!(priorities.is_at_least(AssetPriority::UserBlocking, "user_blocking_asset"));

        // Raising from Uninstall to a higher priority increases priority.
        priorities.raise(AssetPriority::Evictable, &set(&["uninstall_asset"]));
        assert!(priorities.is_at_least(AssetPriority::Evictable, "uninstall_asset"));

        // Raising to a higher priority increases priority.
        priorities.raise(AssetPriority::UserBlocking, &set(&["best_effort_asset"]));
        assert!(priorities.is_at_least(AssetPriority::UserBlocking, "best_effort_asset"));

        priorities.clear();
        assert!(priorities.is_at_least(AssetPriority::Evictable, "retain_asset"));
        assert!(!priorities.is_at_least(AssetPriority::Retain, "retain_asset"));
        assert!(!priorities.is_at_least(AssetPriority::BestEffort, "best_effort_asset"));
        assert!(!priorities.is_at_least(AssetPriority::BestEffort, "user_blocking_asset"));
    }

    #[test]
    fn compute_from_manifest_and_usage_tracker() {
        let clock = Rc::new(TestClock::default());
        let (local_state, _store) = make_service(register_usage_prefs);
        let usage_tracker = UsageTracker::new(&local_state, clock.clone());

        let manifest_for = |features: &FeatureList| {
            let mut builder = ManifestBuilder::new();
            builder
                .add_on_demand_component("asset_a", on_demand_component("key_a", "1.0"))
                .add_on_demand_component("asset_b", on_demand_component("key_b", "1.0"))
                .add_on_demand_component("shared_asset", on_demand_component("key_shared", "1.0"))
                .add_base_model_recipe(
                    "shared_base",
                    base_model_recipe(
                        file_reference("shared_asset", "shared.bin"),
                        generic_recipe_args(),
                    ),
                )
                .add_adaptation_recipe(
                    "adapt_a",
                    adaptation_recipe("shared_base", file_reference("asset_a", "a.bin")),
                )
                .add_adaptation_recipe(
                    "adapt_b",
                    adaptation_recipe("shared_base", file_reference("asset_b", "b.bin")),
                )
                .add_device_use_case_solution(
                    &cpu_use_case("used_feature"),
                    solution_recipe(
                        "adapt_a",
                        file_reference(K_MANIFEST_ASSET_NAME, "config_a.pb"),
                    ),
                )
                .add_device_use_case_solution(
                    &cpu_use_case("unused_feature"),
                    solution_recipe(
                        "adapt_b",
                        file_reference(K_MANIFEST_ASSET_NAME, "config_b.pb"),
                    ),
                );
            Manifest::create(
                Path::new(""),
                builder.build(),
                DeviceCategory::Cpu,
                &Version::parse("160.0.0.0"),
                features,
                &Histograms::default(),
            )
        };
        let manifest = manifest_for(&FeatureList::default());
        assert!(manifest.is_ok());
        let manifest = manifest.unwrap_or_else(|_| panic!("manifest"));

        // Record usage for "used_feature", while "unused_feature" is never used.
        usage_tracker.raise_priority("used_feature", UsagePriority::UserBlocking);
        {
            let priorities = AssetPriorities::from_manifest(&manifest, &usage_tracker);
            assert!(priorities.is_at_least(AssetPriority::UserBlocking, "asset_a"));
            assert!(priorities.is_at_least(AssetPriority::UserBlocking, "shared_asset"));
            // "asset_b" is only required by never-used "unused_feature", so it
            // defaults to Evictable.
            assert!(priorities.is_at_least(AssetPriority::Evictable, "asset_b"));
            assert!(!priorities.is_at_least(AssetPriority::Retain, "asset_b"));
        }

        // Requesting uninstall for "used_feature" lowers both "asset_a" and
        // "shared_asset" to Uninstall, without never-used "unused_feature"
        // raising "shared_asset" back to Evictable.
        usage_tracker.request_uninstall("used_feature");
        {
            let priorities = AssetPriorities::from_manifest(&manifest, &usage_tracker);
            assert!(priorities.is_at_least(AssetPriority::Uninstall, "asset_a"));
            assert!(!priorities.is_at_least(AssetPriority::Evictable, "asset_a"));
            assert!(priorities.is_at_least(AssetPriority::Uninstall, "shared_asset"));
            assert!(!priorities.is_at_least(AssetPriority::Evictable, "shared_asset"));
        }
    }

    #[test]
    fn quarantined_solution_caps_priority_to_retain() {
        let clock = Rc::new(TestClock::default());
        let (local_state, _store) = make_service(register_usage_prefs);
        let usage_tracker = UsageTracker::new(&local_state, clock.clone());

        let create_manifest = |features: &FeatureList| {
            let mut builder = ManifestBuilder::new();
            builder
                .add_on_demand_component("asset_q", on_demand_component("key_q", "1.0"))
                .add_on_demand_component("asset_ok", on_demand_component("key_ok", "1.0"))
                .add_on_demand_component("shared_asset", on_demand_component("key_shared", "1.0"))
                .add_base_model_recipe(
                    "shared_base",
                    base_model_recipe(
                        file_reference("shared_asset", "shared.bin"),
                        generic_recipe_args(),
                    ),
                )
                .add_adaptation_recipe(
                    "adapt_q",
                    adaptation_recipe("shared_base", file_reference("asset_q", "q.bin")),
                )
                .add_adaptation_recipe(
                    "adapt_ok",
                    adaptation_recipe("shared_base", file_reference("asset_ok", "ok.bin")),
                )
                .add_device_use_case_solution(
                    &cpu_use_case("manifest_quarantined"),
                    solution_recipe_with_policy(
                        "adapt_q",
                        file_reference(K_MANIFEST_ASSET_NAME, "config_q.pb"),
                        SolutionRecipe_ServingPolicy::SERVING_POLICY_QUARANTINED,
                    ),
                )
                .add_device_use_case_solution(
                    &cpu_use_case("healthy_feature"),
                    solution_recipe(
                        "adapt_ok",
                        file_reference(K_MANIFEST_ASSET_NAME, "config_ok.pb"),
                    ),
                );
            Manifest::create(
                Path::new(""),
                builder.build(),
                DeviceCategory::Cpu,
                &Version::parse("160.0.0.0"),
                features,
                &Histograms::default(),
            )
        };
        let manifest = create_manifest(&FeatureList::default());
        assert!(manifest.is_ok());
        let manifest = manifest.unwrap_or_else(|_| panic!("manifest"));

        // Usage is user-blocking for the manifest-quarantined feature, but the
        // priority is capped at Retain, so installed weights stay on disk
        // without downloading.
        usage_tracker.raise_priority("manifest_quarantined", UsagePriority::UserBlocking);
        {
            let priorities = AssetPriorities::from_manifest(&manifest, &usage_tracker);
            assert!(priorities.is_at_least(AssetPriority::Retain, "asset_q"));
            assert!(!priorities.is_at_least(AssetPriority::BestEffort, "asset_q"));
            assert!(priorities.is_at_least(AssetPriority::Retain, "shared_asset"));
            assert!(!priorities.is_at_least(AssetPriority::BestEffort, "shared_asset"));
        }

        // A healthy feature that uses the shared asset raises shared_asset to
        // UserBlocking, while asset_q remains capped at Retain.
        usage_tracker.raise_priority("healthy_feature", UsagePriority::UserBlocking);
        {
            let priorities = AssetPriorities::from_manifest(&manifest, &usage_tracker);
            assert!(priorities.is_at_least(AssetPriority::Retain, "asset_q"));
            assert!(!priorities.is_at_least(AssetPriority::BestEffort, "asset_q"));
            assert!(priorities.is_at_least(AssetPriority::UserBlocking, "asset_ok"));
            assert!(priorities.is_at_least(AssetPriority::UserBlocking, "shared_asset"));
        }

        // Quarantining the remaining feature through the feature parameters also
        // caps asset_ok at Retain.
        let mut finch_features = FeatureList::default();
        finch_features.set_enabled(&ON_DEVICE_MODEL_QUARANTINE, true);
        finch_features.set_param(
            &ON_DEVICE_MODEL_QUARANTINE,
            "solution_recipe_ids",
            "cpu_healthy_feature_solution",
        );
        let finch_manifest = create_manifest(&finch_features);
        assert!(finch_manifest.is_ok());
        let finch_manifest = finch_manifest.unwrap_or_else(|_| panic!("manifest"));
        {
            let priorities = AssetPriorities::from_manifest(&finch_manifest, &usage_tracker);
            assert!(priorities.is_at_least(AssetPriority::Retain, "asset_ok"));
            assert!(!priorities.is_at_least(AssetPriority::BestEffort, "asset_ok"));
        }

        // Expired usage on a quarantined feature stays Evictable rather than
        // being promoted to Retain.
        let expired = RETENTION_PERIOD.get(&features::current()) + TimeDelta::from_days(1);
        clock.advance(expired);
        {
            let priorities = AssetPriorities::from_manifest(&finch_manifest, &usage_tracker);
            assert!(priorities.is_at_least(AssetPriority::Evictable, "asset_q"));
            assert!(!priorities.is_at_least(AssetPriority::Retain, "asset_q"));
            assert!(priorities.is_at_least(AssetPriority::Evictable, "asset_ok"));
            assert!(!priorities.is_at_least(AssetPriority::Retain, "asset_ok"));
        }

        // An explicit uninstall still lowers the priority to Uninstall.
        usage_tracker.request_uninstall("manifest_quarantined");
        {
            let priorities = AssetPriorities::from_manifest(&finch_manifest, &usage_tracker);
            assert!(priorities.is_at_least(AssetPriority::Uninstall, "asset_q"));
            assert!(!priorities.is_at_least(AssetPriority::Evictable, "asset_q"));
        }
    }
}
