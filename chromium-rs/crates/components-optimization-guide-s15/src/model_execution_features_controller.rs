// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/model_execution_features_controller.{h,cc}`.
//!
//! The C++ class reads `base::FeatureList::IsEnabled` and
//! `base::CommandLine::ForCurrentProcess()` globally. Here the feature list is
//! owned by the controller, and the command line is passed to the one call that
//! reads it. The C++ class observes `signin::IdentityManager` and the prefs.
//! Here [`AccountChangeObserver`] forwards the identity manager's events to the
//! `on_*` methods, once `start_observing_account_changes` has registered it. The
//! identity manager is read through [`IdentityManagerForModelExecution`].

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::marker::PhantomData;
use std::rc::{Rc, Weak};

use chromium_base::command_line::CommandLine;
use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use components_omnibox_s2::settings_enabled_observer::{
    OnChangeInFeatureCurrentlyEnabledState, SettingsEnabledObserver,
};
use components_optimization_guide_s1::feature_keys::prefs::{
    get_setting_enabled_pref_name, FeatureOptInState,
};
use components_optimization_guide_s1::feature_keys::{
    UserVisibleFeatureKey, ALL_USER_VISIBLE_FEATURE_KEYS,
};
use components_optimization_guide_s2::enterprise_policy_registry::{
    EnterprisePolicyPref, EnterprisePolicyValue,
};
use components_optimization_guide_s4::mqls_feature_registry::MqlsFeatureMetadata;
use components_optimization_guide_s5::feature_registry::settings_ui_registry::SettingsUiRegistry;
use components_optimization_guide_s6::optimization_guide_util::get_string_name_for_user_visible_model_execution_feature;
use components_optimization_guide_s7::model_execution_features::{
    get_allowed_features_for_unsigned_user, get_feature_to_use_to_check_settings_visibility,
    is_graduated_feature, MODEL_EXECUTION_CAPABILITY_DISABLE,
};
use components_policy_s2::management::management_service::ManagementService;
use components_prefs_s2::pref_change_registrar::{NamedChangeCallback, PrefChangeRegistrar};
use components_prefs_s2::pref_service::PrefService;
use components_signin_s1::tribool::Tribool;
use components_signin_s5::account_info::{AccountCapabilitiesApi, AccountInfo};
use components_signin_s6::identity_manager::{
    IdentityManager, IdentityManagerServices, Observer, PrimaryAccountChangeEvent,
};

/// `kEnableModelQualityDogfoodLoggingSwitch`: enables model quality logs
/// regardless of other client-side settings, as long as the client is a
/// dogfood client.
pub const ENABLE_MODEL_QUALITY_DOGFOOD_LOGGING_SWITCH: &str =
    "enable-model-quality-dogfood-logging";

/// The calls that the controller makes on `signin::IdentityManager`. The host
/// implements it for the identity manager of the profile.
pub trait IdentityManagerForModelExecution {
    /// `HasPrimaryAccount(ConsentLevel::kSignin)`.
    fn has_primary_account_for_signin(&self) -> bool;

    /// `GetPrimaryAccountId(ConsentLevel::kSignin)`: empty when there is none.
    fn primary_account_id_for_signin(&self) -> String;

    /// `FindExtendedAccountInfoByAccountId(account_id)` and then
    /// `GetAccountCapabilities().can_use_model_execution_features()`. Returns
    /// `Tribool::Unknown` when the account is not known, as the empty
    /// `AccountInfo` of the C++ does.
    fn can_use_model_execution_features_for_account(&self, account_id: &str) -> Tribool;
}

/// An observer of the feature settings: the C++ `SettingsEnabledObserver` with
/// its callback. The observer is held by the caller.
pub trait SettingsEnabledObserverHandle: OnChangeInFeatureCurrentlyEnabledState {
    /// The [`SettingsEnabledObserver`] part, which names the feature.
    fn settings_enabled_observer(&self) -> SettingsEnabledObserver;
}

/// Whether the client is a (likely) dogfood client.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DogfoodStatus {
    Dogfood,
    NonDogfood,
}

/// `ModelExecutionFeaturesController::SettingsVisibilityResult`. The values
/// match the `FeaturesSettingsVisibilityResult` enum in enums.xml.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsVisibilityResult {
    Unknown = 0,
    // Not visible because user is not signed-in.
    NotVisibleUnsignedUser = 1,
    // Visible because feature is already enabled.
    VisibleFeatureAlreadyEnabled = 2,
    // Not visible because field trial is disabled.
    NotVisibleFieldTrialDisabled = 3,
    // Visible because field trial is enabled.
    VisibleFieldTrialEnabled = 4,
    // Not visible because feature was disabled by enterprise policy.
    NotVisibleEnterprisePolicy = 5,
    // Not visible because model execution capability was disabled for the user
    // account.
    NotVisibleModelExecutionCapability = 6,
    // 7 is deprecated: it was "not visible because the feature is graduated".
    // Not visible because the device is unsupported by the feature.
    NotVisibleHardwareUnsupported = 8,
}

impl SettingsVisibilityResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::NotVisibleHardwareUnsupported;
}

/// `UserValidityResult`: the reasons a user is invalid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UserValidityResult {
    Valid,
    InvalidUnsignedUser,
    InvalidEnterprisePolicy,
    InvalidModelExecutionCapability,
}

/// `FeatureCurrentlyEnabledResult`: the reasons a feature might be enabled or
/// not. The values match the enum in enums.xml. The C++ `kUnknown = 0` is left
/// out: no result is ever that value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FeatureCurrentlyEnabledResult {
    NotEnabledUnsignedUser = 1,
    EnabledAtStartup = 2,
    NotEnabledAtStartup = 3,
    NotEnabledEnterprisePolicy = 4,
    NotEnabledModelExecutionCapability = 5,
    EnabledByGraduation = 6,
}

/// Whether an account may use model execution, from the capability of its
/// account info. Unless the capability check is disabled, the feature is
/// allowed unless the capability is known to be false.
fn can_use_model_execution_features_from_capability(
    feature_list: &FeatureList,
    capability: Tribool,
) -> bool {
    if feature_list.is_enabled(&MODEL_EXECUTION_CAPABILITY_DISABLE) {
        // Disable the capability check and allow all model execution features.
        return true;
    }
    capability != Tribool::False
}

/// `CanUseModelExecutionFeatures(identity_manager)`.
fn can_use_model_execution_features(
    feature_list: &FeatureList,
    identity_manager: Option<&dyn IdentityManagerForModelExecution>,
) -> bool {
    if feature_list.is_enabled(&MODEL_EXECUTION_CAPABILITY_DISABLE) {
        // Disable the capability check and allow all model execution features.
        return true;
    }
    let Some(identity_manager) = identity_manager else {
        return false;
    };
    let account_id = identity_manager.primary_account_id_for_signin();
    if account_id.is_empty() {
        return false;
    }
    can_use_model_execution_features_from_capability(
        feature_list,
        identity_manager.can_use_model_execution_features_for_account(&account_id),
    )
}

/// `ModelExecutionFeaturesController`: keeps track of user opt-in settings,
/// including the visibility of settings and the user's opt-in state.
///
/// Create it with [`ModelExecutionFeaturesController::new`], which returns an
/// `Rc` because the pref callbacks hold a `Weak` to it.
pub struct ModelExecutionFeaturesController {
    weak_self: Weak<Self>,
    browser_context_profile_service: Rc<PrefService>,
    identity_manager: RefCell<Option<Rc<dyn IdentityManagerForModelExecution>>>,
    pref_change_registrar: PrefChangeRegistrar,
    is_signed_in: Cell<bool>,
    // Obtained from the user account capability. Updated whenever sign-in
    // changes or account capability changes.
    account_allows_model_execution_features: Cell<bool>,
    observers: RefCell<Vec<Weak<dyn SettingsEnabledObserverHandle>>>,
    // Set of features that are visible to unsigned users.
    features_allowed_for_unsigned_user: RefCell<BTreeSet<UserVisibleFeatureKey>>,
    // To check if the user is enterprise or not.
    management_service: Option<Rc<ManagementService>>,
    // Whether this client is a (likely) dogfood client.
    dogfood_status: DogfoodStatus,
    // Whether this client is an official build.
    is_official_build: bool,
    feature_list: FeatureList,
    histograms: Histograms,
    // The account observer of `start_observing_account_changes`. The identity
    // manager holds it weakly, so this is what keeps it alive.
    account_observer: RefCell<Option<Rc<dyn Any>>>,
}

/// The adapter that forwards the events of `signin::IdentityManager` to a
/// [`ModelExecutionFeaturesController`], in place of the C++
/// `ScopedObservation`. It holds the controller weakly, so it does nothing
/// once the controller is dropped.
///
/// `capability` reads `can_use_model_execution_features` from an account info.
/// The account capabilities API has no accessor for it, so the caller gives the
/// accessor.
pub struct AccountChangeObserver<C, F> {
    controller: Weak<ModelExecutionFeaturesController>,
    capability: F,
    _capabilities: PhantomData<fn() -> C>,
}

impl<C, F> Observer<C> for AccountChangeObserver<C, F>
where
    C: AccountCapabilitiesApi,
    F: Fn(&AccountInfo<C>) -> Tribool,
{
    fn on_primary_account_changed(&self, _event_details: &dyn PrimaryAccountChangeEvent) {
        if let Some(controller) = self.controller.upgrade() {
            controller.on_primary_account_changed();
        }
    }

    fn on_extended_account_info_updated(&self, info: &AccountInfo<C>) {
        if let Some(controller) = self.controller.upgrade() {
            controller.on_extended_account_info_updated((self.capability)(info));
        }
    }

    fn on_identity_manager_shutdown(&self) {
        if let Some(controller) = self.controller.upgrade() {
            controller.on_identity_manager_shutdown();
        }
    }
}

impl ModelExecutionFeaturesController {
    /// The C++ constructor. It must be created only for non-incognito browser
    /// contexts. Its `identity_manager` and `management_service` may be absent.
    ///
    /// The identity manager's events reach [`Self::on_primary_account_changed`],
    /// [`Self::on_extended_account_info_updated`] and
    /// [`Self::on_identity_manager_shutdown`] through the [`AccountChangeObserver`]
    /// that `start_observing_account_changes` registers.
    pub fn new(
        browser_context_profile_service: Rc<PrefService>,
        identity_manager: Option<Rc<dyn IdentityManagerForModelExecution>>,
        management_service: Option<Rc<ManagementService>>,
        dogfood_status: DogfoodStatus,
        is_official_build: bool,
        feature_list: FeatureList,
        histograms: Histograms,
    ) -> Rc<Self> {
        let features_allowed = get_allowed_features_for_unsigned_user(&feature_list);
        let this = Rc::new_cyclic(|weak| ModelExecutionFeaturesController {
            weak_self: weak.clone(),
            browser_context_profile_service,
            identity_manager: RefCell::new(identity_manager),
            pref_change_registrar: PrefChangeRegistrar::default(),
            is_signed_in: Cell::new(false),
            account_allows_model_execution_features: Cell::new(false),
            observers: RefCell::new(Vec::new()),
            features_allowed_for_unsigned_user: RefCell::new(features_allowed),
            management_service,
            dogfood_status,
            is_official_build,
            feature_list,
            histograms,
            account_observer: RefCell::new(None),
        });
        this.pref_change_registrar
            .init(&this.browser_context_profile_service);

        // As in C++, the sign-in state is set only after the feature settings
        // are initialized, so the startup histograms see "not signed in".
        this.initialize_feature_settings();
        this.initialize_pref_listener();

        let identity_manager = this.identity_manager();
        let signed_in = identity_manager
            .as_deref()
            .is_some_and(|im| im.has_primary_account_for_signin());
        this.is_signed_in.set(signed_in);
        if signed_in {
            this.account_allows_model_execution_features
                .set(can_use_model_execution_features(
                    &this.feature_list,
                    identity_manager.as_deref(),
                ));
        }
        this
    }

    /// `GetWeakPtr()`.
    pub fn get_weak_ptr(&self) -> Weak<Self> {
        self.weak_self.clone()
    }

    fn identity_manager(&self) -> Option<Rc<dyn IdentityManagerForModelExecution>> {
        self.identity_manager.borrow().clone()
    }

    /// Returns the visibility state of the opt-in setting for this profile for
    /// the given `feature`. This should only be called by settings UX.
    pub fn get_settings_visibility(
        &self,
        feature: UserVisibleFeatureKey,
    ) -> SettingsVisibilityResult {
        match self.get_current_user_validity_result(feature, true) {
            UserValidityResult::InvalidUnsignedUser => {
                return SettingsVisibilityResult::NotVisibleUnsignedUser;
            }
            UserValidityResult::InvalidEnterprisePolicy => {
                return SettingsVisibilityResult::NotVisibleEnterprisePolicy;
            }
            UserValidityResult::InvalidModelExecutionCapability => {
                return SettingsVisibilityResult::NotVisibleModelExecutionCapability;
            }
            UserValidityResult::Valid => {}
        }

        // If the setting is currently enabled by user, then we should show the
        // setting to the user regardless of any other checks.
        if self.should_feature_be_currently_enabled_for_user(feature) {
            return SettingsVisibilityResult::VisibleFeatureAlreadyEnabled;
        }

        let result = self
            .feature_list
            .is_enabled(get_feature_to_use_to_check_settings_visibility(feature));
        if result {
            SettingsVisibilityResult::VisibleFieldTrialEnabled
        } else {
            SettingsVisibilityResult::NotVisibleFieldTrialDisabled
        }
    }

    /// Returns true if the `feature` should be currently enabled for this user.
    /// The return value may not match the feature enable state on the settings
    /// page, since the latter takes effect on browser restart.
    pub fn should_feature_be_currently_enabled_for_user(
        &self,
        feature: UserVisibleFeatureKey,
    ) -> bool {
        let result = self.get_feature_enabled_state(feature);
        self.histograms.record(
            &format!(
                "OptimizationGuide.ModelExecution.FeatureCurrentlyEnabledResult.{}",
                get_string_name_for_user_visible_model_execution_feature(Some(feature))
            ),
            result as i64,
        );
        result == FeatureCurrentlyEnabledResult::EnabledByGraduation
            || result == FeatureCurrentlyEnabledResult::EnabledAtStartup
    }

    /// Returns true if signed-in user is allowed to execute models, disregarding
    /// the `allow_unsigned_user` switch.
    pub fn should_feature_allow_model_execution_for_signed_in_user(
        &self,
        feature: UserVisibleFeatureKey,
    ) -> bool {
        // Check common things like enterprise policy, etc. first. The basic
        // feature with `allow_unsigned_user` true is more permissive. This check
        // adds the additional requirement that user is signed in and allowed
        // execution.
        self.should_feature_be_currently_enabled_for_user(feature)
            && self.should_model_execution_be_allowed_for_user()
    }

    /// Returns whether the `feature` should be currently allowed for logging
    /// model quality logs. `command_line` is read at the time of the call.
    pub fn should_feature_be_currently_allowed_for_logging(
        &self,
        metadata: &MqlsFeatureMetadata,
        command_line: &CommandLine,
    ) -> bool {
        // For dogfood users and developer builds only, allow the relevant
        // chrome://flags option to override the default enterprise policy.
        let is_eligible_for_override =
            self.dogfood_status == DogfoodStatus::Dogfood || !self.is_official_build;
        let has_logging_force_enabled =
            command_line.has_switch(ENABLE_MODEL_QUALITY_DOGFOOD_LOGGING_SWITCH);
        if is_eligible_for_override && has_logging_force_enabled {
            return true;
        }

        let Some(enterprise_policy) = metadata.enterprise_policy() else {
            let Some(management_service) = &self.management_service else {
                return false;
            };
            // If the user is managed, logging is disabled by default.
            return !management_service.is_managed();
        };

        enterprise_policy.get_value(&self.browser_context_profile_service)
            == Some(EnterprisePolicyValue::Allow)
    }

    /// Returns true if the user passes all sign-in checks and is allowed to use
    /// model execution. This does not perform any feature related checks such as
    /// allowed by enterprise policy.
    pub fn should_model_execution_be_allowed_for_user(&self) -> bool {
        self.perform_signin_checks() == UserValidityResult::Valid
    }

    /// Adds `observer`, which observes the change in feature settings.
    /// Adding the same observer twice has no effect.
    pub fn add_observer(&self, observer: &Rc<dyn SettingsEnabledObserverHandle>) {
        let mut observers = self.observers.borrow_mut();
        observers.retain(|weak| weak.strong_count() > 0);
        let weak = Rc::downgrade(observer);
        if !observers.iter().any(|known| Weak::ptr_eq(known, &weak)) {
            observers.push(weak);
        }
    }

    /// Removes `observer`.
    pub fn remove_observer(&self, observer: &Rc<dyn SettingsEnabledObserverHandle>) {
        let weak = Rc::downgrade(observer);
        self.observers
            .borrow_mut()
            .retain(|known| known.strong_count() > 0 && !Weak::ptr_eq(known, &weak));
    }

    /// `StartObservingAccountChanges`: registers an [`AccountChangeObserver`]
    /// with `identity_manager`, so that its primary account changes and account
    /// info updates reach this controller. `capability` reads
    /// `can_use_model_execution_features` from an account info.
    ///
    /// The C++ constructor calls this method. The Rust constructor cannot,
    /// because it takes the identity manager through the
    /// [`IdentityManagerForModelExecution`] trait, so the host calls this method
    /// after [`Self::new`]. The controller keeps the observer, and the identity
    /// manager holds it weakly. Calling this method again replaces the observer.
    pub fn start_observing_account_changes<S, F>(
        &self,
        identity_manager: &IdentityManager<S>,
        capability: F,
    ) where
        S: IdentityManagerServices,
        S::Capabilities: 'static,
        F: Fn(&AccountInfo<S::Capabilities>) -> Tribool + 'static,
    {
        let observer = Rc::new(AccountChangeObserver {
            controller: self.get_weak_ptr(),
            capability,
            _capabilities: PhantomData,
        });
        let registered: Rc<dyn Observer<S::Capabilities>> = observer.clone();
        identity_manager.add_observer(&registered);
        let kept: Rc<dyn Any> = observer;
        *self.account_observer.borrow_mut() = Some(kept);
    }

    /// `OnIdentityManagerShutdown`: the identity manager is gone, so the
    /// controller stops reading it.
    pub fn on_identity_manager_shutdown(&self) {
        *self.identity_manager.borrow_mut() = None;
    }

    /// `OnPrimaryAccountChanged`. The host calls it after the identity manager
    /// has changed its primary account.
    pub fn on_primary_account_changed(&self) {
        let was_signed_in = self.is_signed_in.get();
        let identity_manager = self.identity_manager();
        let is_signed_in = identity_manager
            .as_deref()
            .is_some_and(|im| im.has_primary_account_for_signin());
        self.is_signed_in.set(is_signed_in);

        if was_signed_in == is_signed_in {
            return;
        }

        if !is_signed_in {
            self.account_allows_model_execution_features.set(false);
            self.reset_invalid_feature_prefs();
            return;
        }
        self.account_allows_model_execution_features
            .set(can_use_model_execution_features(
                &self.feature_list,
                identity_manager.as_deref(),
            ));
        self.reset_invalid_feature_prefs();
    }

    /// `OnExtendedAccountInfoUpdated`. `can_use_model_execution_features` is the
    /// capability of the updated account info, which the C++ reads from the
    /// `AccountInfo` argument.
    pub fn on_extended_account_info_updated(&self, can_use_model_execution_features: Tribool) {
        if !self.is_signed_in.get() {
            self.account_allows_model_execution_features.set(false);
            self.reset_invalid_feature_prefs();
            return;
        }
        self.account_allows_model_execution_features.set(
            can_use_model_execution_features_from_capability(
                &self.feature_list,
                can_use_model_execution_features,
            ),
        );
        self.reset_invalid_feature_prefs();
    }

    /// `AllowUnsignedUserForTesting`.
    pub fn allow_unsigned_user_for_testing(&self, feature: UserVisibleFeatureKey) {
        self.features_allowed_for_unsigned_user
            .borrow_mut()
            .insert(feature);
    }

    /// The raw value of the setting pref of `feature`, as an
    /// [`FeatureOptInState`] value. Other values are kept as they are.
    fn pref_state(&self, feature: UserVisibleFeatureKey) -> i32 {
        self.browser_context_profile_service
            .get_integer(get_setting_enabled_pref_name(feature))
    }

    fn get_feature_enabled_state(
        &self,
        feature: UserVisibleFeatureKey,
    ) -> FeatureCurrentlyEnabledResult {
        if is_graduated_feature(&self.feature_list, feature) {
            return match self.get_current_user_validity_result(feature, false) {
                UserValidityResult::Valid => FeatureCurrentlyEnabledResult::EnabledByGraduation,
                UserValidityResult::InvalidUnsignedUser => {
                    FeatureCurrentlyEnabledResult::NotEnabledUnsignedUser
                }
                UserValidityResult::InvalidEnterprisePolicy => {
                    FeatureCurrentlyEnabledResult::NotEnabledEnterprisePolicy
                }
                UserValidityResult::InvalidModelExecutionCapability => {
                    FeatureCurrentlyEnabledResult::NotEnabledModelExecutionCapability
                }
            };
        }

        if self.pref_state(feature) == FeatureOptInState::Enabled as i32 {
            FeatureCurrentlyEnabledResult::EnabledAtStartup
        } else {
            FeatureCurrentlyEnabledResult::NotEnabledAtStartup
        }
    }

    /// Returns the current validity result for whether the user is eligible to
    /// be shown settings for `feature`.
    fn get_current_user_validity_result(
        &self,
        feature: UserVisibleFeatureKey,
        skip_enterprise_check: bool,
    ) -> UserValidityResult {
        let require_account = !self
            .features_allowed_for_unsigned_user
            .borrow()
            .contains(&feature);

        if require_account {
            let signin_checks_result = self.perform_signin_checks();
            if signin_checks_result != UserValidityResult::Valid {
                return signin_checks_result;
            }
        }

        let enterprise_policy = SettingsUiRegistry::with_instance(|registry| {
            registry
                .get_feature(feature)
                .map(|metadata| metadata.enterprise_policy())
        });
        // CHECK(metadata): every user visible feature is registered.
        let enterprise_policy = match enterprise_policy {
            Some(policy) => policy,
            None => panic!("CHECK(metadata) failed: no settings UI metadata for the feature"),
        };
        if !skip_enterprise_check
            && enterprise_policy.get_value(&self.browser_context_profile_service)
                == Some(EnterprisePolicyValue::Disable)
        {
            return UserValidityResult::InvalidEnterprisePolicy;
        }

        UserValidityResult::Valid
    }

    /// Returns a validity result for accounts requiring sign-in: `Valid` when the
    /// sign-in checks pass, or the invalid result that gives the reason.
    fn perform_signin_checks(&self) -> UserValidityResult {
        // Sign-in check.
        if !self.is_signed_in.get() {
            return UserValidityResult::InvalidUnsignedUser;
        }

        // Check user account is allowed to use model execution, when signed-in.
        if !self.account_allows_model_execution_features.get() {
            return UserValidityResult::InvalidModelExecutionCapability;
        }

        UserValidityResult::Valid
    }

    /// Called when the feature-specific toggle pref is changed.
    fn on_feature_setting_pref_changed(&self, feature: UserVisibleFeatureKey) {
        let pref_value = self.pref_state(feature);
        let is_enabled = self.should_feature_be_currently_enabled_for_user(feature);

        // When the feature is enabled, check the user is valid to enable the
        // feature.
        assert!(
            !is_enabled
                || self.get_current_user_validity_result(feature, false)
                    == UserValidityResult::Valid,
            "CHECK failed: an enabled feature needs a valid user"
        );

        if pref_value != FeatureOptInState::NotInitialized as i32 {
            self.histograms.record(
                &format!(
                    "OptimizationGuide.ModelExecution.FeatureEnabledAtSettingsChange.{}",
                    get_string_name_for_user_visible_model_execution_feature(Some(feature))
                ),
                is_enabled as i64,
            );
        }

        // The observers are copied first, so that an observer may add or remove
        // observers in its callback.
        let observers: Vec<Rc<dyn SettingsEnabledObserverHandle>> = self
            .observers
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .collect();
        for observer in observers {
            if observer.settings_enabled_observer().feature() != feature {
                continue;
            }
            observer.on_change_in_feature_currently_enabled_state(is_enabled);
        }
    }

    /// Called when the feature-specific enterprise policy pref is changed.
    fn on_feature_enterprise_policy_pref_changed(&self, _feature: UserVisibleFeatureKey) {
        // When enterprise policy changes from allowed to disallowed, the feature
        // settings prefs need to be cleared. This in turn triggers
        // `on_feature_setting_pref_changed` to notify the observers of the
        // settings change, when the pref is reset.
        self.reset_invalid_feature_prefs();
    }

    /// Initializes the state of the different features at startup.
    fn initialize_feature_settings(&self) {
        for key in ALL_USER_VISIBLE_FEATURE_KEYS {
            self.histograms.record(
                &format!(
                    "OptimizationGuide.ModelExecution.FeatureEnabledAtStartup.{}",
                    get_string_name_for_user_visible_model_execution_feature(Some(key))
                ),
                self.should_feature_be_currently_enabled_for_user(key) as i64,
            );
        }
    }

    /// Resets the prefs for features that were enabled back to the invalid state,
    /// when the conditions disallow the features.
    fn reset_invalid_feature_prefs(&self) {
        for feature in ALL_USER_VISIBLE_FEATURE_KEYS {
            let pref_state = self.pref_state(feature);

            // Reset prefs that were enabled to `NotInitialized` when the conditions
            // disallow the feature.
            if pref_state == FeatureOptInState::Enabled as i32
                && self.get_current_user_validity_result(feature, false)
                    != UserValidityResult::Valid
            {
                self.browser_context_profile_service.set_integer(
                    get_setting_enabled_pref_name(feature),
                    FeatureOptInState::NotInitialized as i32,
                );
            }
        }
    }

    /// Listens to the changes of the relevant prefs and sets up the callbacks.
    fn initialize_pref_listener(&self) {
        for feature in ALL_USER_VISIBLE_FEATURE_KEYS {
            let weak = self.weak_self.clone();
            let setting_callback: NamedChangeCallback = Rc::new(move |_pref: &str| {
                if let Some(this) = weak.upgrade() {
                    this.on_feature_setting_pref_changed(feature);
                }
            });
            self.pref_change_registrar
                .add(get_setting_enabled_pref_name(feature), setting_callback);

            let enterprise_policy: Option<EnterprisePolicyPref> =
                SettingsUiRegistry::with_instance(|registry| {
                    registry
                        .get_feature(feature)
                        .map(|metadata| metadata.enterprise_policy())
                });
            // CHECK(metadata): every user visible feature is registered.
            let enterprise_policy = match enterprise_policy {
                Some(policy) => policy,
                None => panic!("CHECK(metadata) failed: no settings UI metadata for the feature"),
            };
            let weak = self.weak_self.clone();
            let policy_callback: NamedChangeCallback = Rc::new(move |_pref: &str| {
                if let Some(this) = weak.upgrade() {
                    this.on_feature_enterprise_policy_pref_changed(feature);
                }
            });
            self.pref_change_registrar
                .add(enterprise_policy.name(), policy_callback);
        }
    }
}

#[cfg(test)]
pub(crate) mod test_pref_store;
#[cfg(test)]
mod tests;
