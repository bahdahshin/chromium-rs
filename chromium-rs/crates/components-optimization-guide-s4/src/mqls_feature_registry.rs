// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/feature_registry/mqls_feature_registry.h`
//! and `.cc`.
//!
//! Differences from the C++:
//! - `proto::LogAiDataRequest::FeatureCase` is the field number of the member of
//!   the `feature` oneof, in [`FeatureCase`]. The generated proto does not name
//!   the case.
//! - The C++ `base::FeatureList::IsEnabled` reads a process-wide list. Here the
//!   list is passed in.
//! - The registry is a per-thread singleton, read through
//!   [`MqlsFeatureRegistry::with_instance`], which replaces the `GetInstance`
//!   reference.

use chromium_base::feature::{Feature, FeatureList};
use chromium_proto::components::optimization_guide::proto::features::common_quality_data::UserFeedback;
use chromium_proto::components::optimization_guide::proto::model_quality_service::LogAiDataRequest;
use components_optimization_guide_s2::enterprise_policy_registry::EnterprisePolicyPref;
use std::cell::RefCell;
use std::rc::Rc;

/// `proto::LogAiDataRequest::FeatureCase`: the field number of the member of
/// the `feature` oneof, or 0 for none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FeatureCase(pub u32);

impl FeatureCase {
    /// `FEATURE_NOT_SET`.
    pub const NOT_SET: Self = Self(0);
}

/// `optimization_guide::UserFeedbackCallback`. The `RepeatingCallback` is an `Rc`.
pub type UserFeedbackCallback = Rc<dyn Fn(&mut LogAiDataRequest) -> UserFeedback>;

/// `optimization_guide::MqlsFeatureMetadata`.
pub struct MqlsFeatureMetadata {
    name: String,
    logging_feature_case: FeatureCase,
    enterprise_policy: Option<EnterprisePolicyPref>,
    field_trial_feature: &'static Feature,
    get_user_feedback_callback: UserFeedbackCallback,
}

impl MqlsFeatureMetadata {
    /// The constructor. The C++ `CHECK`s become panics:
    ///
    /// # Panics
    ///
    /// Panics if `name` is not ASCII, or if there is no enterprise policy and
    /// the name is not `ActorLogin`. The field-trial feature and the callback
    /// cannot be null in Rust, so their checks are not needed.
    pub fn new(
        name: String,
        logging_feature_case: FeatureCase,
        enterprise_policy: Option<EnterprisePolicyPref>,
        field_trial_feature: &'static Feature,
        get_user_feedback_callback: UserFeedbackCallback,
    ) -> Self {
        assert!(name.is_ascii());
        if enterprise_policy.is_none() {
            assert_eq!(name, "ActorLogin");
        }
        Self {
            name,
            logging_feature_case,
            enterprise_policy,
            field_trial_feature,
            get_user_feedback_callback,
        }
    }

    /// `LoggingEnabledViaFieldTrial`. `features` is the process-wide list.
    pub fn logging_enabled_via_field_trial(&self, features: &FeatureList) -> bool {
        features.is_enabled(self.field_trial_feature)
    }

    /// `name()`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// `enterprise_policy()`.
    pub fn enterprise_policy(&self) -> Option<EnterprisePolicyPref> {
        self.enterprise_policy
    }

    /// `logging_feature_case()`.
    pub fn logging_feature_case(&self) -> FeatureCase {
        self.logging_feature_case
    }

    /// `field_trial_feature()`.
    pub fn field_trial_feature(&self) -> &'static Feature {
        self.field_trial_feature
    }

    /// `get_user_feedback_callback()`.
    pub fn get_user_feedback_callback(&self) -> UserFeedbackCallback {
        Rc::clone(&self.get_user_feedback_callback)
    }
}

/// `optimization_guide::MqlsFeatureRegistry`.
#[derive(Default)]
pub struct MqlsFeatureRegistry {
    features: Vec<Rc<MqlsFeatureMetadata>>,
}

thread_local! {
    static INSTANCE: RefCell<MqlsFeatureRegistry> = RefCell::new(MqlsFeatureRegistry::default());
}

impl MqlsFeatureRegistry {
    /// `GetInstance`, for this thread. The registry is borrowed for the call.
    pub fn with_instance<T>(f: impl FnOnce(&mut MqlsFeatureRegistry) -> T) -> T {
        INSTANCE.with(|registry| f(&mut registry.borrow_mut()))
    }

    /// `Register`.
    ///
    /// # Panics
    ///
    /// Panics if a feature with the same logging case or the same name is
    /// already registered, as the C++ `CHECK`s do.
    pub fn register(&mut self, new_metadata: Box<MqlsFeatureMetadata>) {
        for metadata in &self.features {
            assert!(metadata.logging_feature_case() != new_metadata.logging_feature_case());
            assert!(metadata.name() != new_metadata.name());
        }
        self.features.push(Rc::from(new_metadata));
    }

    /// `GetFeature`. Returns the first registered feature with this case.
    pub fn get_feature(&self, feature_case: FeatureCase) -> Option<Rc<MqlsFeatureMetadata>> {
        self.features
            .iter()
            .find(|metadata| metadata.logging_feature_case() == feature_case)
            .map(Rc::clone)
    }

    /// `ClearForTesting`.
    pub fn clear_for_testing(&mut self) {
        self.features.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::components::optimization_guide::proto::features::common_quality_data::UserFeedback;

    static LOGGING_ENABLED_FEATURE: Feature = Feature {
        name: "LoggingEnabledFeature",
        enabled_by_default: true,
    };

    /// `FeatureCase::kCompose`, `kWallpaperSearch`: the field numbers of the
    /// oneof members, used only as distinct cases here.
    const COMPOSE: FeatureCase = FeatureCase(1);
    const WALLPAPER_SEARCH: FeatureCase = FeatureCase(2);

    fn feedback_callback() -> UserFeedbackCallback {
        Rc::new(|_request: &mut LogAiDataRequest| UserFeedback(0))
    }

    #[test]
    fn register_feature() {
        let mut registry = MqlsFeatureRegistry::default();
        let enterprise_policy = EnterprisePolicyPref::new("policy_name");
        let logging_callback = feedback_callback();
        let metadata = Box::new(MqlsFeatureMetadata::new(
            "Test".to_string(),
            COMPOSE,
            Some(enterprise_policy),
            &LOGGING_ENABLED_FEATURE,
            Rc::clone(&logging_callback),
        ));
        registry.register(metadata);
        let from_registry = registry.get_feature(COMPOSE);
        let from_registry = from_registry.expect("registered feature");
        assert_eq!("Test", from_registry.name());
        assert_eq!(
            "policy_name",
            from_registry.enterprise_policy().expect("policy").name()
        );
        assert!(Rc::ptr_eq(
            &logging_callback,
            &from_registry.get_user_feedback_callback()
        ));
        assert!(std::ptr::eq(
            &LOGGING_ENABLED_FEATURE,
            from_registry.field_trial_feature()
        ));
        assert!(registry.get_feature(WALLPAPER_SEARCH).is_none());
    }

    #[test]
    fn registry_instance_is_per_thread() {
        MqlsFeatureRegistry::with_instance(|registry| {
            registry.register(Box::new(MqlsFeatureMetadata::new(
                "Test".to_string(),
                COMPOSE,
                Some(EnterprisePolicyPref::new("policy_name")),
                &LOGGING_ENABLED_FEATURE,
                feedback_callback(),
            )));
        });
        let found =
            MqlsFeatureRegistry::with_instance(|registry| registry.get_feature(COMPOSE).is_some());
        assert!(found);
        MqlsFeatureRegistry::with_instance(|registry| registry.clear_for_testing());
        let found =
            MqlsFeatureRegistry::with_instance(|registry| registry.get_feature(COMPOSE).is_some());
        assert!(!found);
    }

    #[test]
    fn logging_enabled_via_field_trial() {
        let mut features = FeatureList::default();
        features.set_enabled(&LOGGING_ENABLED_FEATURE, true);
        let metadata = MqlsFeatureMetadata::new(
            "Test".to_string(),
            COMPOSE,
            Some(EnterprisePolicyPref::new("policy_name")),
            &LOGGING_ENABLED_FEATURE,
            feedback_callback(),
        );
        assert!(metadata.logging_enabled_via_field_trial(&features));
    }

    #[test]
    fn logging_disabled_via_field_trial() {
        let mut features = FeatureList::default();
        features.set_enabled(&LOGGING_ENABLED_FEATURE, false);
        let metadata = MqlsFeatureMetadata::new(
            "Test".to_string(),
            COMPOSE,
            Some(EnterprisePolicyPref::new("policy_name")),
            &LOGGING_ENABLED_FEATURE,
            feedback_callback(),
        );
        assert!(!metadata.logging_enabled_via_field_trial(&features));
    }

    #[test]
    fn actor_login_allows_empty_enterprise_policy() {
        let metadata = MqlsFeatureMetadata::new(
            "ActorLogin".to_string(),
            COMPOSE,
            None,
            &LOGGING_ENABLED_FEATURE,
            feedback_callback(),
        );
        assert_eq!("ActorLogin", metadata.name());
        assert!(metadata.enterprise_policy().is_none());
    }

    #[test]
    #[should_panic]
    fn actor_login_does_not_allow_empty_enterprise_policy() {
        // The name is not "ActorLogin" and the policy is empty: the C++ CHECK fails.
        let _ = MqlsFeatureMetadata::new(
            "SomeOtherFeature".to_string(),
            COMPOSE,
            None,
            &LOGGING_ENABLED_FEATURE,
            feedback_callback(),
        );
    }
}
