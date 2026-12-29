// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `model_execution_features_controller_unittest.cc`.
//!
//! The C++ fixture uses `TestingPrefServiceSimple`, `IdentityTestEnvironment`
//! and `ScopedManagementServiceOverrideForTesting`. Here the prefs are a real
//! `PrefService`, the identity manager is a fake that the test drives, and the
//! management authority is set with `set_management_authorities_for_testing`.
//! `PrefRegistrySimple` cannot give out its `PrefRegistry`, so the fixture
//! registers the prefs itself, with the names and defaults that
//! `register_gen_ai_features` gives them.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::command_line::CommandLine;
use chromium_base::feature::{Feature, FeatureList};
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::value::Value;
use components_optimization_guide_s1::feature_keys::prefs::get_setting_enabled_pref_name;
use components_optimization_guide_s1::feature_keys::{
    UserVisibleFeatureKey, ALL_USER_VISIBLE_FEATURE_KEYS,
};
use components_optimization_guide_s2::enterprise_policy_registry::EnterprisePolicyValue;
use components_optimization_guide_s4::mqls_feature_registry::{FeatureCase, MqlsFeatureRegistry};
use components_optimization_guide_s5::feature_registry::feature_registration::register_gen_ai_features;
use components_optimization_guide_s5::feature_registry::settings_ui_registry::SettingsUiRegistry;
use components_optimization_guide_s7::model_execution_features::{
    COMPOSE_GRADUATED, COMPOSE_SETTINGS_VISIBILITY, FINDS_GRADUATED, FINDS_SETTINGS_VISIBILITY,
    MODEL_EXECUTION_CAPABILITY_DISABLE, WALLPAPER_SEARCH_GRADUATED,
    WALLPAPER_SEARCH_SETTINGS_VISIBILITY,
};
use components_policy_s2::management::management_service::{
    EnterpriseManagementAuthority, ManagementService,
};
use components_prefs_s1::pref_registry::{RegisteredPrefType, NO_REGISTRATION_FLAGS};
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_service::PrefService;
use components_signin_s1::tribool::Tribool;

use super::test_pref_store::make_service;
use super::{
    DogfoodStatus, IdentityManagerForModelExecution, ModelExecutionFeaturesController,
    SettingsVisibilityResult, ENABLE_MODEL_QUALITY_DOGFOOD_LOGGING_SWITCH,
};

// The proto case numbers of the feature registry (`feature_case` in
// `feature_registration.rs`).
const ACTOR_LOGIN: FeatureCase = FeatureCase(31);
const COMPOSE: FeatureCase = FeatureCase(3);

/// A signin::IdentityManager that the test drives.
struct FakeIdentityManager {
    signed_in: Cell<bool>,
    account_id: RefCell<String>,
    capability: Cell<Tribool>,
}

impl FakeIdentityManager {
    fn new() -> Rc<Self> {
        Rc::new(FakeIdentityManager {
            signed_in: Cell::new(false),
            account_id: RefCell::new(String::new()),
            capability: Cell::new(Tribool::Unknown),
        })
    }
}

impl IdentityManagerForModelExecution for FakeIdentityManager {
    fn has_primary_account_for_signin(&self) -> bool {
        self.signed_in.get()
    }

    fn primary_account_id_for_signin(&self) -> String {
        if self.signed_in.get() {
            self.account_id.borrow().clone()
        } else {
            String::new()
        }
    }

    fn can_use_model_execution_features_for_account(&self, _account_id: &str) -> Tribool {
        self.capability.get()
    }
}

/// The state that every test of the fixture shares.
struct Fixture {
    prefs: Rc<PrefService>,
    identity_manager: Rc<FakeIdentityManager>,
    management_service: Rc<ManagementService>,
    histograms: Histograms,
    controller: Option<Rc<ModelExecutionFeaturesController>>,
}

/// `ModelExecutionFeaturesControllerTest::SetUp`: fills the global registries
/// and registers the prefs.
fn setup() -> Fixture {
    // Populates the process-wide registries, as `RegisterGenAiFeatures` does.
    // The prefs are registered below on the registry of the service.
    register_gen_ai_features(&PrefRegistrySimple::new());

    let (prefs, _store) = make_service(|pref_registry| {
        for key in ALL_USER_VISIBLE_FEATURE_KEYS {
            pref_registry.register_preference(
                get_setting_enabled_pref_name(key),
                Value::Int(0),
                NO_REGISTRATION_FLAGS,
                RegisteredPrefType::Other,
            );
            let policy = SettingsUiRegistry::with_instance(|registry| {
                registry
                    .get_feature(key)
                    .map(|metadata| metadata.enterprise_policy().name())
            });
            if let Some(name) = policy {
                pref_registry.register_preference(
                    name,
                    Value::Int(EnterprisePolicyValue::Allow as i32),
                    NO_REGISTRATION_FLAGS,
                    RegisteredPrefType::Other,
                );
            }
        }
    });

    Fixture {
        prefs,
        identity_manager: FakeIdentityManager::new(),
        management_service: ManagementService::new(vec![], TaskQueue::default()),
        histograms: Histograms::default(),
        controller: None,
    }
}

/// A feature list where `enabled` is on and `disabled` is off.
fn features(enabled: &[&Feature], disabled: &[&Feature]) -> FeatureList {
    let mut feature_list = FeatureList::default();
    for feature in enabled {
        feature_list.set_enabled(feature, true);
    }
    for feature in disabled {
        feature_list.set_enabled(feature, false);
    }
    feature_list
}

impl Fixture {
    /// `CreateController`.
    fn create_controller(
        &mut self,
        feature_list: FeatureList,
        dogfood_status: DogfoodStatus,
        is_official_build: bool,
    ) -> Rc<ModelExecutionFeaturesController> {
        let identity_manager: Rc<dyn IdentityManagerForModelExecution> =
            self.identity_manager.clone();
        let controller = ModelExecutionFeaturesController::new(
            self.prefs.clone(),
            Some(identity_manager),
            Some(self.management_service.clone()),
            dogfood_status,
            is_official_build,
            feature_list,
            self.histograms.clone(),
        );
        self.controller = Some(controller.clone());
        controller
    }

    fn controller(&self) -> Rc<ModelExecutionFeaturesController> {
        match &self.controller {
            Some(controller) => controller.clone(),
            None => panic!("CreateController was not called"),
        }
    }

    /// `EnableSignIn`: a primary account that may use model execution.
    fn enable_sign_in(&self) {
        self.sign_in(Tribool::True);
    }

    /// `EnableSignInWithoutCapability`.
    fn enable_sign_in_without_capability(&self) {
        self.sign_in(Tribool::False);
    }

    /// Signs in with the given capability. The identity manager sends the
    /// primary account change, then the account info update, as in C++.
    fn sign_in(&self, capability: Tribool) {
        self.identity_manager.signed_in.set(true);
        *self.identity_manager.account_id.borrow_mut() = "test_email".to_string();
        self.identity_manager.capability.set(capability);
        let controller = self.controller();
        controller.on_primary_account_changed();
        controller.on_extended_account_info_updated(capability);
    }

    /// `SetEnterprisePolicy`.
    fn set_enterprise_policy(&self, feature: UserVisibleFeatureKey, value: EnterprisePolicyValue) {
        let key = SettingsUiRegistry::with_instance(|registry| {
            registry
                .get_feature(feature)
                .map(|metadata| metadata.enterprise_policy().name())
        });
        let key = key.unwrap_or("");
        assert!(!key.is_empty());
        self.prefs.set_integer(key, value as i32);
    }

    /// `ExpectUniqueSample`: `name` has `count` samples, all of `sample`.
    fn expect_unique_sample(&self, name: &str, sample: i64, count: usize) {
        assert_eq!(self.histograms.samples(name), vec![sample; count], "{name}");
    }
}

fn metadata_for(
    case: FeatureCase,
) -> Rc<components_optimization_guide_s4::mqls_feature_registry::MqlsFeatureMetadata> {
    match MqlsFeatureRegistry::with_instance(|registry| registry.get_feature(case)) {
        Some(metadata) => metadata,
        None => panic!("no MQLS metadata for {case:?}"),
    }
}

#[test]
fn one_feature_setting_visible() {
    let mut fixture = setup();
    let controller = fixture.create_controller(
        features(
            &[&COMPOSE_SETTINGS_VISIBILITY],
            &[&WALLPAPER_SEARCH_GRADUATED, &FINDS_GRADUATED],
        ),
        DogfoodStatus::NonDogfood,
        true,
    );

    fixture.enable_sign_in();
    assert_eq!(
        controller.get_settings_visibility(UserVisibleFeatureKey::Compose),
        SettingsVisibilityResult::VisibleFeatureAlreadyEnabled
    );
    assert_eq!(
        controller.get_settings_visibility(UserVisibleFeatureKey::WallpaperSearch),
        SettingsVisibilityResult::NotVisibleFieldTrialDisabled
    );
    assert_eq!(
        controller.get_settings_visibility(UserVisibleFeatureKey::Finds),
        SettingsVisibilityResult::NotVisibleFieldTrialDisabled
    );
    fixture.expect_unique_sample(
        "OptimizationGuide.ModelExecution.FeatureEnabledAtStartup.Compose",
        0,
        1,
    );
    fixture.expect_unique_sample(
        "OptimizationGuide.ModelExecution.FeatureEnabledAtStartup.WallpaperSearch",
        0,
        1,
    );
    fixture.expect_unique_sample(
        "OptimizationGuide.ModelExecution.FeatureEnabledAtStartup.Finds",
        0,
        1,
    );
}

#[test]
fn default_feature_setting_for_unsigned_user() {
    let mut fixture = setup();
    let controller = fixture.create_controller(
        features(
            &[&COMPOSE_SETTINGS_VISIBILITY],
            &[&WALLPAPER_SEARCH_GRADUATED, &FINDS_GRADUATED],
        ),
        DogfoodStatus::NonDogfood,
        true,
    );
    assert_eq!(
        controller.get_settings_visibility(UserVisibleFeatureKey::Compose),
        SettingsVisibilityResult::NotVisibleUnsignedUser
    );
    assert_eq!(
        controller.get_settings_visibility(UserVisibleFeatureKey::WallpaperSearch),
        SettingsVisibilityResult::NotVisibleUnsignedUser
    );
    assert_eq!(
        controller.get_settings_visibility(UserVisibleFeatureKey::Finds),
        SettingsVisibilityResult::NotVisibleUnsignedUser
    );

    fixture.enable_sign_in();
    assert_eq!(
        controller.get_settings_visibility(UserVisibleFeatureKey::Compose),
        SettingsVisibilityResult::VisibleFeatureAlreadyEnabled
    );
    assert_eq!(
        controller.get_settings_visibility(UserVisibleFeatureKey::WallpaperSearch),
        SettingsVisibilityResult::NotVisibleFieldTrialDisabled
    );
    assert_eq!(
        controller.get_settings_visibility(UserVisibleFeatureKey::Finds),
        SettingsVisibilityResult::NotVisibleFieldTrialDisabled
    );
}

#[test]
fn feature_setting_changed_for_unsigned_user() {
    let mut fixture = setup();
    let mut feature_list = features(
        &[&COMPOSE_SETTINGS_VISIBILITY],
        &[&WALLPAPER_SEARCH_GRADUATED, &FINDS_GRADUATED],
    );
    feature_list.set_param(&COMPOSE_SETTINGS_VISIBILITY, "allow_unsigned_user", "true");
    let controller = fixture.create_controller(feature_list, DogfoodStatus::NonDogfood, true);
    assert_eq!(
        controller.get_settings_visibility(UserVisibleFeatureKey::Compose),
        SettingsVisibilityResult::VisibleFeatureAlreadyEnabled
    );
    assert_eq!(
        controller.get_settings_visibility(UserVisibleFeatureKey::WallpaperSearch),
        SettingsVisibilityResult::NotVisibleUnsignedUser
    );
    assert_eq!(
        controller.get_settings_visibility(UserVisibleFeatureKey::Finds),
        SettingsVisibilityResult::NotVisibleUnsignedUser
    );

    fixture.enable_sign_in();
    assert_eq!(
        controller.get_settings_visibility(UserVisibleFeatureKey::Compose),
        SettingsVisibilityResult::VisibleFeatureAlreadyEnabled
    );
    assert_eq!(
        controller.get_settings_visibility(UserVisibleFeatureKey::WallpaperSearch),
        SettingsVisibilityResult::NotVisibleFieldTrialDisabled
    );
    assert_eq!(
        controller.get_settings_visibility(UserVisibleFeatureKey::Finds),
        SettingsVisibilityResult::NotVisibleFieldTrialDisabled
    );
}

#[test]
fn feature_allowed_for_signed_user_without_capability_when_unsigned_user_allowed() {
    let mut fixture = setup();
    let mut feature_list = features(
        &[&COMPOSE_SETTINGS_VISIBILITY],
        &[&WALLPAPER_SEARCH_GRADUATED, &FINDS_GRADUATED],
    );
    feature_list.set_param(&COMPOSE_SETTINGS_VISIBILITY, "allow_unsigned_user", "true");
    let controller = fixture.create_controller(feature_list, DogfoodStatus::NonDogfood, true);
    assert_eq!(
        controller.get_settings_visibility(UserVisibleFeatureKey::Compose),
        SettingsVisibilityResult::VisibleFeatureAlreadyEnabled
    );
    assert_eq!(
        controller.get_settings_visibility(UserVisibleFeatureKey::WallpaperSearch),
        SettingsVisibilityResult::NotVisibleUnsignedUser
    );
    assert_eq!(
        controller.get_settings_visibility(UserVisibleFeatureKey::Finds),
        SettingsVisibilityResult::NotVisibleUnsignedUser
    );

    fixture.enable_sign_in_without_capability();
    assert_eq!(
        controller.get_settings_visibility(UserVisibleFeatureKey::Compose),
        SettingsVisibilityResult::VisibleFeatureAlreadyEnabled
    );
    assert_eq!(
        controller.get_settings_visibility(UserVisibleFeatureKey::WallpaperSearch),
        SettingsVisibilityResult::NotVisibleModelExecutionCapability
    );
    assert_eq!(
        controller.get_settings_visibility(UserVisibleFeatureKey::Finds),
        SettingsVisibilityResult::NotVisibleModelExecutionCapability
    );
}

#[test]
fn feature_setting_disabled_when_capability_disabled() {
    let mut fixture = setup();
    let controller = fixture.create_controller(
        features(
            &[&COMPOSE_SETTINGS_VISIBILITY],
            &[&WALLPAPER_SEARCH_GRADUATED, &FINDS_GRADUATED],
        ),
        DogfoodStatus::NonDogfood,
        true,
    );
    fixture.enable_sign_in_without_capability();
    assert_eq!(
        controller.get_settings_visibility(UserVisibleFeatureKey::Compose),
        SettingsVisibilityResult::NotVisibleModelExecutionCapability
    );
    assert_eq!(
        controller.get_settings_visibility(UserVisibleFeatureKey::WallpaperSearch),
        SettingsVisibilityResult::NotVisibleModelExecutionCapability
    );
    assert_eq!(
        controller.get_settings_visibility(UserVisibleFeatureKey::Finds),
        SettingsVisibilityResult::NotVisibleModelExecutionCapability
    );
}

#[test]
fn feature_setting_allowed_when_capability_check_disabled() {
    let mut fixture = setup();
    let controller = fixture.create_controller(
        features(
            &[
                &COMPOSE_SETTINGS_VISIBILITY,
                &MODEL_EXECUTION_CAPABILITY_DISABLE,
            ],
            &[&FINDS_GRADUATED],
        ),
        DogfoodStatus::NonDogfood,
        true,
    );
    fixture.enable_sign_in_without_capability();

    assert_eq!(
        controller.get_settings_visibility(UserVisibleFeatureKey::Compose),
        SettingsVisibilityResult::VisibleFeatureAlreadyEnabled
    );
    assert_eq!(
        controller.get_settings_visibility(UserVisibleFeatureKey::Finds),
        SettingsVisibilityResult::NotVisibleFieldTrialDisabled
    );
}

#[test]
fn graduated_feature_is_visible() {
    let mut fixture = setup();
    let controller = fixture.create_controller(
        features(
            &[
                &COMPOSE_GRADUATED,
                &WALLPAPER_SEARCH_GRADUATED,
                &FINDS_GRADUATED,
            ],
            &[
                &COMPOSE_SETTINGS_VISIBILITY,
                &WALLPAPER_SEARCH_SETTINGS_VISIBILITY,
                &FINDS_SETTINGS_VISIBILITY,
            ],
        ),
        DogfoodStatus::NonDogfood,
        true,
    );

    fixture.enable_sign_in();
    // GetSettingsVisibility
    assert_eq!(
        controller.get_settings_visibility(UserVisibleFeatureKey::Compose),
        SettingsVisibilityResult::VisibleFeatureAlreadyEnabled
    );
    assert_eq!(
        controller.get_settings_visibility(UserVisibleFeatureKey::WallpaperSearch),
        SettingsVisibilityResult::VisibleFeatureAlreadyEnabled
    );
    assert_eq!(
        controller.get_settings_visibility(UserVisibleFeatureKey::Finds),
        SettingsVisibilityResult::VisibleFeatureAlreadyEnabled
    );
    // ShouldFeatureBeCurrentlyEnabledForUser
    assert!(controller.should_feature_be_currently_enabled_for_user(UserVisibleFeatureKey::Compose));
    assert!(controller
        .should_feature_be_currently_enabled_for_user(UserVisibleFeatureKey::WallpaperSearch));
    assert!(controller.should_feature_be_currently_enabled_for_user(UserVisibleFeatureKey::Finds));
    fixture.expect_unique_sample(
        "OptimizationGuide.ModelExecution.FeatureEnabledAtStartup.Compose",
        0,
        1,
    );
    fixture.expect_unique_sample(
        "OptimizationGuide.ModelExecution.FeatureEnabledAtStartup.WallpaperSearch",
        0,
        1,
    );
    fixture.expect_unique_sample(
        "OptimizationGuide.ModelExecution.FeatureEnabledAtStartup.Finds",
        0,
        1,
    );
}

#[test]
fn enterprise_policy_unset_logging_disabled_for_enterprise_user() {
    let mut fixture = setup();
    fixture
        .management_service
        .set_management_authorities_for_testing(EnterpriseManagementAuthority::CLOUD_DOMAIN.0);
    let controller =
        fixture.create_controller(FeatureList::default(), DogfoodStatus::NonDogfood, true);
    fixture.enable_sign_in();
    let metadata = metadata_for(ACTOR_LOGIN);
    let command_line = CommandLine::default();
    assert!(!controller.should_feature_be_currently_allowed_for_logging(&metadata, &command_line));
}

#[test]
fn enterprise_policy_unset_logging_enabled_for_non_enterprise_user() {
    let mut fixture = setup();
    let controller =
        fixture.create_controller(FeatureList::default(), DogfoodStatus::NonDogfood, true);
    fixture.enable_sign_in();
    let metadata = metadata_for(ACTOR_LOGIN);
    let command_line = CommandLine::default();
    assert!(controller.should_feature_be_currently_allowed_for_logging(&metadata, &command_line));
}

#[test]
fn logging_disabled_by_enterprise_policy() {
    let mut fixture = setup();
    let controller = fixture.create_controller(
        features(&[&COMPOSE_SETTINGS_VISIBILITY], &[&COMPOSE_GRADUATED]),
        DogfoodStatus::NonDogfood,
        true,
    );
    fixture.enable_sign_in();
    fixture.set_enterprise_policy(
        UserVisibleFeatureKey::Compose,
        EnterprisePolicyValue::AllowWithoutLogging,
    );
    let metadata = metadata_for(COMPOSE);
    let command_line = CommandLine::default();
    assert!(!controller.should_feature_be_currently_allowed_for_logging(&metadata, &command_line));
}

#[test]
fn logging_disabled_by_enterprise_policy_not_overridden_by_dogfood_status_alone() {
    let mut fixture = setup();
    let controller = fixture.create_controller(
        features(&[&COMPOSE_SETTINGS_VISIBILITY], &[&COMPOSE_GRADUATED]),
        DogfoodStatus::Dogfood,
        true,
    );
    fixture.enable_sign_in();
    fixture.set_enterprise_policy(
        UserVisibleFeatureKey::Compose,
        EnterprisePolicyValue::AllowWithoutLogging,
    );
    let metadata = metadata_for(COMPOSE);
    let command_line = CommandLine::default();
    assert!(!controller.should_feature_be_currently_allowed_for_logging(&metadata, &command_line));
}

#[test]
fn logging_disabled_by_enterprise_policy_not_overridden_by_developer_build_alone() {
    let mut fixture = setup();
    let controller = fixture.create_controller(
        features(&[&COMPOSE_SETTINGS_VISIBILITY], &[&COMPOSE_GRADUATED]),
        DogfoodStatus::NonDogfood,
        false,
    );
    fixture.enable_sign_in();
    fixture.set_enterprise_policy(
        UserVisibleFeatureKey::Compose,
        EnterprisePolicyValue::AllowWithoutLogging,
    );
    let metadata = metadata_for(COMPOSE);
    let command_line = CommandLine::default();
    assert!(!controller.should_feature_be_currently_allowed_for_logging(&metadata, &command_line));
}

#[test]
fn logging_disabled_by_enterprise_policy_not_overridden_by_switch_alone() {
    let mut fixture = setup();
    let controller = fixture.create_controller(
        features(&[&COMPOSE_SETTINGS_VISIBILITY], &[&COMPOSE_GRADUATED]),
        DogfoodStatus::NonDogfood,
        true,
    );
    let mut command_line = CommandLine::default();
    command_line.append_switch(ENABLE_MODEL_QUALITY_DOGFOOD_LOGGING_SWITCH, "");
    fixture.enable_sign_in();
    fixture.set_enterprise_policy(
        UserVisibleFeatureKey::Compose,
        EnterprisePolicyValue::AllowWithoutLogging,
    );
    let metadata = metadata_for(COMPOSE);
    assert!(!controller.should_feature_be_currently_allowed_for_logging(&metadata, &command_line));
}

#[test]
fn logging_disabled_by_enterprise_policy_overridden_by_switch_when_dogfood() {
    let mut fixture = setup();
    let controller = fixture.create_controller(
        features(&[&COMPOSE_SETTINGS_VISIBILITY], &[&COMPOSE_GRADUATED]),
        DogfoodStatus::Dogfood,
        true,
    );
    let mut command_line = CommandLine::default();
    command_line.append_switch(ENABLE_MODEL_QUALITY_DOGFOOD_LOGGING_SWITCH, "");
    fixture.enable_sign_in();
    fixture.set_enterprise_policy(
        UserVisibleFeatureKey::Compose,
        EnterprisePolicyValue::AllowWithoutLogging,
    );
    let metadata = metadata_for(COMPOSE);
    assert!(controller.should_feature_be_currently_allowed_for_logging(&metadata, &command_line));
}

#[test]
fn logging_disabled_by_enterprise_policy_overridden_by_switch_when_developer_build() {
    let mut fixture = setup();
    let controller = fixture.create_controller(
        features(&[&COMPOSE_SETTINGS_VISIBILITY], &[&COMPOSE_GRADUATED]),
        DogfoodStatus::NonDogfood,
        false,
    );
    let mut command_line = CommandLine::default();
    command_line.append_switch(ENABLE_MODEL_QUALITY_DOGFOOD_LOGGING_SWITCH, "");
    fixture.enable_sign_in();
    fixture.set_enterprise_policy(
        UserVisibleFeatureKey::Compose,
        EnterprisePolicyValue::AllowWithoutLogging,
    );
    let metadata = metadata_for(COMPOSE);
    assert!(controller.should_feature_be_currently_allowed_for_logging(&metadata, &command_line));
}

/// Tests of the adapter that forwards identity manager events to the
/// controller (`StartObservingAccountChanges`). The C++ `ScopedObservation` is
/// not in the Rust, so these call the adapter's methods directly.
mod account_observer_tests {
    use std::cell::Cell;
    use std::marker::PhantomData;
    use std::rc::{Rc, Weak};

    use components_signin_s1::consent_level::ConsentLevel;
    use components_signin_s1::tribool::Tribool;
    use components_signin_s2::signin_metrics::ProfileSignout;
    use components_signin_s5::account_info::{
        AccountCapabilitiesApi, AccountInfo, CoreAccountInfo,
    };
    use components_signin_s6::identity_manager::{Observer, PrimaryAccountChangeEvent};
    use components_signin_s6::primary_account_change_event::{
        EventSource, PrimaryAccountChangeEvent as ChangeEvent, State,
    };
    use google_apis_gaia_s1::core_account_id::CoreAccountId;

    use super::{features, setup};
    use crate::model_execution_features_controller::{AccountChangeObserver, DogfoodStatus};

    /// The account capabilities that the test identity manager uses. None is
    /// known, and the capability is read through the observer's accessor.
    #[derive(Clone, Debug, Default, PartialEq)]
    struct TestCapabilities;

    impl AccountCapabilitiesApi for TestCapabilities {
        fn update_with(&mut self, _other: &Self) -> bool {
            false
        }
        fn is_subject_to_enterprise_features(&self) -> Tribool {
            Tribool::Unknown
        }
        fn can_use_edu_features(&self) -> Tribool {
            Tribool::Unknown
        }
        fn can_have_email_address_displayed(&self) -> Tribool {
            Tribool::Unknown
        }
    }

    /// A primary account change with no primary account before or after, as
    /// the identity manager sends it when the sign-in is cleared.
    struct FakeEvent;

    impl FakeEvent {
        fn event(&self) -> ChangeEvent {
            let before = State::new(CoreAccountInfo::default(), ConsentLevel::Signin);
            let after = State::new(CoreAccountInfo::default(), ConsentLevel::Signin);
            ChangeEvent::new(
                before,
                after,
                EventSource::ProfileSignout(ProfileSignout::PrefChanged),
            )
        }
    }

    impl PrimaryAccountChangeEvent for FakeEvent {
        fn current_primary_account_id(&self) -> CoreAccountId {
            self.event()
                .get_current_state()
                .primary_account
                .account_id
                .clone()
        }
        fn current_consent_level(&self) -> ConsentLevel {
            self.event().get_current_state().consent_level
        }
        fn to_event(&self) -> ChangeEvent {
            self.event()
        }
    }

    #[test]
    fn account_observer_forwards_events_to_the_controller() {
        let mut fixture = setup();
        let controller =
            fixture.create_controller(features(&[], &[]), DogfoodStatus::NonDogfood, false);
        let capability = Rc::new(Cell::new(Tribool::True));
        let reader = capability.clone();
        let observer: AccountChangeObserver<TestCapabilities, _> = AccountChangeObserver {
            controller: controller.get_weak_ptr(),
            capability: move |_info: &AccountInfo<TestCapabilities>| reader.get(),
            _capabilities: PhantomData,
        };
        let info = AccountInfo::<TestCapabilities>::default();

        // The account signs in. The primary account change alone sets the
        // sign-in state and reads the capability of the identity manager.
        fixture.identity_manager.signed_in.set(true);
        *fixture.identity_manager.account_id.borrow_mut() = "test_email".to_string();
        fixture.identity_manager.capability.set(Tribool::True);
        observer.on_primary_account_changed(&FakeEvent);
        assert!(controller.is_signed_in.get());
        assert!(controller.account_allows_model_execution_features.get());

        // An account info update reads the capability from the observer's
        // accessor, not from the identity manager.
        capability.set(Tribool::False);
        observer.on_extended_account_info_updated(&info);
        assert!(!controller.account_allows_model_execution_features.get());

        capability.set(Tribool::True);
        observer.on_extended_account_info_updated(&info);
        assert!(controller.account_allows_model_execution_features.get());

        observer.on_identity_manager_shutdown();
        assert!(controller.identity_manager.borrow().is_none());
    }

    #[test]
    fn account_observer_does_nothing_once_the_controller_is_dropped() {
        let observer: AccountChangeObserver<TestCapabilities, _> = AccountChangeObserver {
            controller: Weak::new(),
            capability: |_info: &AccountInfo<TestCapabilities>| Tribool::True,
            _capabilities: PhantomData,
        };
        observer.on_primary_account_changed(&FakeEvent);
        observer.on_extended_account_info_updated(&AccountInfo::default());
        observer.on_identity_manager_shutdown();
    }
}
