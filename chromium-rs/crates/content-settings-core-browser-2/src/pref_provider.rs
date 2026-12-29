// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content_settings_pref_provider.{h,cc}`: [`PrefProvider`], the
//! content settings provider that keeps its settings in the preferences.
//!
//! The class has one [`ContentSettingsPref`] for each website setting type.
//! Each of them stores its rules in one pref of the profile. The pref service
//! is the trait [`PrefService`], and the in-memory rule maps are the trait
//! [`ValueMap`] of [`crate::pref`]. The registries, the feature list and the
//! histograms are passed to [`PrefProvider::new`], because the C++ code reads
//! them from singletons.
//!
//! The C++ `UserModifiableProvider` base class is not in this crate, since its
//! implementation depends on this crate. Its virtual methods are inherent
//! methods of [`PrefProvider`] with the same names. The C++
//! `ObservableProvider` observer list is [`PrefProvider::add_observer`].
//! The `PrefChangeRegistrar` is not used: the owner calls
//! [`PrefProvider::on_pref_changed`] when a pref changes.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::strings::trim_ascii_whitespace;
use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_base::value::{Dict, Value};
use chromium_mojom::components::content_settings::core::common::content_settings_enums::SessionModel as MojomSessionModel;
use chromium_mojom::components::content_settings::core::common::content_settings_types::ContentSettingsType;
use components_bookmarks_s1::content_settings_metadata::RuleMetaData;
use components_content_settings_s1::content_settings::{
    ContentSetting, GeolocationSetting, PermissionSetting,
};
use components_content_settings_s1::content_settings_pattern::{
    ContentSettingsPattern, CONTENT_SETTINGS_PATTERN_VERSION,
};
use components_content_settings_s1::content_settings_utils::{
    content_setting_to_value, to_content_setting, to_permission_option, value_to_content_setting,
};
use components_history_s1::content_settings_constraints::ContentSettingConstraints;
use components_history_s1::content_settings_features::{
    ACTIVE_CONTENT_SETTING_EXPIRY, APPROXIMATE_GEOLOCATION_PERMISSION,
    SAFETY_CHECK_UNUSED_SITE_PERMISSIONS_NO_DELAY, SAFETY_CHECK_UNUSED_SITE_PERMISSIONS_WITH_DELAY,
};
use services_network_s6::features::LOCAL_NETWORK_ACCESS_CHECKS;
use url_s2::gurl::GURL;

use crate::content_settings_registry::ContentSettingsRegistry;
use crate::permission_settings::PermissionSettingsInfo;
use crate::pref::{
    ContentSettingsPref, DefaultClock, NotifyCallback, PatternCodec, PrefSettings, PrefStore,
    RuleIter, RuleMetadata, SessionModel, StoredRule, ValueMap,
};
use crate::provider::{PatternMatch, Rule};
use crate::website_settings::WebsiteSettingsRegistry;

/// `prefs::kContentSettingsVersion`.
const CONTENT_SETTINGS_VERSION: &str = "profile.content_settings.pref_version";

/// `prefs::kInContextCookieControlsOpened`.
const IN_CONTEXT_COOKIE_CONTROLS_OPENED: &str =
    "profile.content_settings.in_content_cookies_controls_opened";

/// Migration flag for geolocation exceptions. Local to the C++ file.
const GEOLOCATION_MIGRATE_EXCEPTIONS_PREF: &str =
    "profile.content_settings.exceptions.migrate_geolocation";

/// Migration flag for local network access exceptions. Local to the C++ file.
const LOCAL_NETWORK_ACCESS_MIGRATE_EXCEPTIONS_PREF: &str =
    "profile.content_settings.exceptions.has_migrated_local_network_access";

// These settings are no longer used, and are deleted on profile startup.
const OBSOLETE_INSTALLED_WEB_APP_METADATA_EXCEPTIONS_PREF: &str =
    "profile.content_settings.exceptions.installed_web_app_metadata";
const OBSOLETE_PPAPI_BROKER_EXCEPTIONS_PREF: &str =
    "profile.content_settings.exceptions.ppapi_broker";
const OBSOLETE_GET_DISPLAY_MEDIA_SET_AUTO_SELECT_ALL_SCREENS_ALLOWED_FOR_URLS_EXCEPTIONS_PREF:
    &str = "profile.content_settings.exceptions.get_display_media_set_select_all_screens";
const OBSOLETE_FEDERATED_IDENTITY_ACTIVE_SESSION_EXCEPTIONS_PREF: &str =
    "profile.content_settings.exceptions.fedcm_active_session";
const OBSOLETE_PRIVATE_NETWORK_CHOOSER_DATA_PREF: &str =
    "profile.content_settings.exceptions.private_network_chooser_data";
const OBSOLETE_TPCD_HEURISTICS_GRANTS_PREF: &str =
    "profile.content_settings.exceptions.3pcd_heuristics_grants";
const OBSOLETE_TOP_LEVEL_STORAGE_ACCESS_EXCEPTIONS_PREF: &str =
    "profile.content_settings.exceptions.top_level_storage_access";
const OBSOLETE_TPCD_TRIAL_EXCEPTIONS_PREF: &str =
    "profile.content_settings.exceptions.3pcd_support";
const OBSOLETE_TOP_LEVEL_TPCD_TRIAL_EXCEPTIONS_PREF: &str =
    "profile.content_settings.exceptions.top_level_3pcd_support";
const OBSOLETE_TOP_LEVEL_TPCD_ORIGIN_TRIAL_EXCEPTIONS_PREF: &str =
    "profile.content_settings.exceptions.top_level_3pcd_origin_trial";
/// This setting was bound to a UI surface meant for another setting. It is
/// reset to its default value here.
const BUG_364820109_ALREADY_WORKED_AROUND_PREF: &str =
    "profile.did_work_around_bug_364820109_exceptions";
const OBSOLETE_TRACKING_PROTECTION_EXCEPTIONS_PREF: &str =
    "profile.content_settings.exceptions.tracking_protection";
const OBSOLETE_REDUCED_ACCEPT_LANGUAGE_EXCEPTIONS_PREF: &str =
    "profile.content_settings.exceptions.reduced_accept_language";

/// `GetTypesWithTemporaryGrantsInHcsm()` for Linux, in the C++ order.
const TYPES_WITH_TEMPORARY_GRANTS_IN_HCSM: [ContentSettingsType; 11] = [
    ContentSettingsType::CAMERA_PAN_TILT_ZOOM,
    ContentSettingsType::CAPTURED_SURFACE_CONTROL,
    ContentSettingsType::KEYBOARD_LOCK,
    ContentSettingsType::GEOLOCATION,
    ContentSettingsType::GEOLOCATION_WITH_OPTIONS,
    ContentSettingsType::MEDIASTREAM_MIC,
    ContentSettingsType::MEDIASTREAM_CAMERA,
    ContentSettingsType::SENSORS,
    ContentSettingsType::HAND_TRACKING,
    ContentSettingsType::AR,
    ContentSettingsType::VR,
];

/// `GetTypesWithTemporaryGrantsInHcsm`.
pub fn types_with_temporary_grants_in_hcsm() -> &'static [ContentSettingsType] {
    &TYPES_WITH_TEMPORARY_GRANTS_IN_HCSM
}

/// `ShouldTypeExpireActively`: the feature is on and the type is one of the
/// types with temporary grants.
pub fn should_type_expire_actively(
    features: &FeatureList,
    content_type: ContentSettingsType,
) -> bool {
    features.is_enabled(&ACTIVE_CONTENT_SETTING_EXPIRY)
        && types_with_temporary_grants_in_hcsm().contains(&content_type)
}

/// `base::TimeDelta::FloorToMultiple`.
fn floor_to_multiple(delta: TimeDelta, interval: TimeDelta) -> TimeDelta {
    if delta.is_infinite() || interval == TimeDelta::ZERO {
        return delta;
    }
    let micros = delta.in_micros();
    let step = interval.in_micros();
    let remainder = micros % step;
    if micros < 0 {
        if remainder == 0 {
            delta
        } else {
            TimeDelta::from_micros(micros.saturating_sub(remainder).saturating_sub(step.abs()))
        }
    } else {
        TimeDelta::from_micros(micros - remainder)
    }
}

/// The precision of the visit times: none when the Safety Check features are
/// on, otherwise seven days.
fn coarse_visited_time_precision(features: &FeatureList) -> TimeDelta {
    if SAFETY_CHECK_UNUSED_SITE_PERMISSIONS_NO_DELAY.get(features)
        || SAFETY_CHECK_UNUSED_SITE_PERMISSIONS_WITH_DELAY.get(features)
    {
        TimeDelta::from_days(0)
    } else {
        TimeDelta::from_days(7)
    }
}

/// `GetCoarseVisitedTime`: `time`, rounded down to the precision.
pub fn get_coarse_visited_time(features: &FeatureList, time: Time) -> Time {
    let precision = coarse_visited_time_precision(features);
    Time::from_origin(floor_to_multiple(time.since_origin(), precision))
}

/// The pattern keys of the pref: `"<primary>,<secondary>"`. This is
/// `ParsePatternString` and `CreatePatternString` of
/// `content_settings_utils.cc`.
#[derive(Clone, Copy, Debug, Default)]
pub struct PatternPairCodec;

/// The separator of the two patterns in a pref key.
const PATTERN_SEPARATOR: char = ',';

impl PatternCodec for PatternPairCodec {
    type Pattern = ContentSettingsPattern;

    fn parse(&self, text: &str) -> Option<(ContentSettingsPattern, ContentSettingsPattern)> {
        let mut parts: Vec<&str> = text
            .split(PATTERN_SEPARATOR)
            .map(trim_ascii_whitespace)
            .collect();
        // An empty key is invalid. A key with one pattern gets the wildcard
        // for the second pattern.
        if parts.len() == 1 {
            if parts.first().is_some_and(|part| part.is_empty()) {
                parts.clear();
            } else {
                parts.push("*");
            }
        }
        let (first, second) = match parts.as_slice() {
            [first, second] => (*first, *second),
            _ => return None,
        };
        let primary = ContentSettingsPattern::from_string(first);
        let secondary = ContentSettingsPattern::from_string(second);
        if !primary.is_valid() || !secondary.is_valid() {
            return None;
        }
        Some((primary, secondary))
    }

    fn canonical_string(
        &self,
        primary: &ContentSettingsPattern,
        secondary: &ContentSettingsPattern,
    ) -> String {
        format!("{primary}{PATTERN_SEPARATOR}{secondary}")
    }

    fn wildcard(&self) -> ContentSettingsPattern {
        ContentSettingsPattern::wildcard()
    }
}

impl PatternMatch<GURL> for ContentSettingsPattern {
    fn matches(&self, url: &GURL) -> bool {
        ContentSettingsPattern::matches(self, url)
    }
}

impl RuleMetadata for RuleMetaData {
    fn from_stored<P>(stored: &StoredRule<P>) -> Self {
        let mut metadata = RuleMetaData::default();
        metadata.set_last_modified(stored.last_modified);
        metadata.set_last_used(stored.last_used);
        metadata.set_last_visited(stored.last_visited);
        metadata.set_session_model(stored.session_model);
        metadata.set_autorevocation_bypassed_by_user(stored.autorevocation_bypassed_by_user);
        metadata.set_expiration_and_lifetime(stored.expiration, stored.lifetime);
        metadata
    }

    fn last_modified(&self) -> Time {
        RuleMetaData::last_modified(self)
    }

    fn expiration(&self) -> Time {
        RuleMetaData::expiration(self)
    }

    fn session_model(&self) -> SessionModel {
        RuleMetaData::session_model(self)
    }

    fn last_used(&self) -> Time {
        RuleMetaData::last_used(self)
    }

    fn last_visited(&self) -> Time {
        RuleMetaData::last_visited(self)
    }

    fn lifetime(&self) -> TimeDelta {
        RuleMetaData::lifetime(self)
    }

    fn autorevocation_bypassed_by_user(&self) -> bool {
        RuleMetaData::autorevocation_bypassed_by_user(self)
    }
}

/// The pref service, as the provider uses it. It is the `PrefService` of
/// `components/prefs`, which is not a trait there. The tests use a fake.
pub trait PrefService {
    /// `PrefService::HasPrefPath`.
    fn has_pref_path(&self, path: &str) -> bool;
    /// `PrefService::GetInteger`.
    fn get_integer(&self, path: &str) -> i32;
    /// `PrefService::SetInteger`.
    fn set_integer(&mut self, path: &str, value: i32);
    /// `PrefService::GetBoolean`.
    fn get_boolean(&self, path: &str) -> bool;
    /// `PrefService::SetBoolean`.
    fn set_boolean(&mut self, path: &str, value: bool);
    /// `PrefService::ClearPref`.
    fn clear_pref(&mut self, path: &str);
    /// `PrefService::GetDict`: a copy of the dictionary.
    fn get_dict(&self, path: &str) -> Dict;
    /// `ScopedDictionaryPrefUpdate`: applies `edit` to the dictionary.
    fn update_dict(&mut self, path: &str, edit: &mut dyn FnMut(&mut Dict));
}

/// One dictionary pref of a [`PrefService`]. It is the [`PrefStore`] of one
/// [`ContentSettingsPref`]. The service is shared with the provider.
pub struct PrefHandle<S> {
    service: Rc<RefCell<S>>,
    path: String,
}

impl<S: PrefService> PrefStore for PrefHandle<S> {
    fn get_dict(&self) -> Dict {
        self.service.borrow().get_dict(&self.path)
    }

    fn update(&mut self, edit: &mut dyn FnMut(&mut Dict)) {
        self.service.borrow_mut().update_dict(&self.path, edit);
    }
}

/// The registration of the prefs of a profile: `PrefRegistrySyncable`.
pub trait ProfilePrefRegistry {
    /// `RegisterIntegerPref`.
    fn register_integer_pref(&mut self, path: &str, default: i32);
    /// `RegisterBooleanPref`.
    fn register_boolean_pref(&mut self, path: &str, default: bool);
    /// `RegisterDictionaryPref` with the registration flags.
    fn register_dictionary_pref(&mut self, path: &str, flags: u32);
    /// `RegisterListPref` with the registration flags.
    fn register_list_pref(&mut self, path: &str, flags: u32);
}

/// `PrefProvider::RegisterProfilePrefs`. The C++ method is static, and it is
/// a function here, because [`PrefProvider`] has two type parameters.
pub fn register_profile_prefs(
    registry: &mut dyn ProfilePrefRegistry,
    website_settings: &WebsiteSettingsRegistry,
) {
    registry.register_integer_pref(CONTENT_SETTINGS_VERSION, CONTENT_SETTINGS_PATTERN_VERSION);
    registry.register_boolean_pref(IN_CONTEXT_COOKIE_CONTROLS_OPENED, false);
    registry.register_boolean_pref(GEOLOCATION_MIGRATE_EXCEPTIONS_PREF, false);

    for info in website_settings.iter() {
        registry.register_dictionary_pref(info.pref_name(), info.get_pref_registration_flags());
        registry.register_dictionary_pref(
            info.partitioned_pref_name(),
            info.get_pref_registration_flags(),
        );
    }

    // Obsolete prefs. They have been removed, but they are registered so that
    // they can be deleted on startup.
    registry.register_dictionary_pref(OBSOLETE_INSTALLED_WEB_APP_METADATA_EXCEPTIONS_PREF, 0);
    registry.register_dictionary_pref(OBSOLETE_PPAPI_BROKER_EXCEPTIONS_PREF, 0);
    registry.register_list_pref(
        OBSOLETE_GET_DISPLAY_MEDIA_SET_AUTO_SELECT_ALL_SCREENS_ALLOWED_FOR_URLS_EXCEPTIONS_PREF,
        0,
    );
    registry.register_list_pref(
        OBSOLETE_FEDERATED_IDENTITY_ACTIVE_SESSION_EXCEPTIONS_PREF,
        0,
    );
    registry.register_dictionary_pref(OBSOLETE_PRIVATE_NETWORK_CHOOSER_DATA_PREF, 0);
    registry.register_dictionary_pref(OBSOLETE_TPCD_HEURISTICS_GRANTS_PREF, 0);
    registry.register_dictionary_pref(OBSOLETE_TOP_LEVEL_STORAGE_ACCESS_EXCEPTIONS_PREF, 0);
    registry.register_dictionary_pref(OBSOLETE_TPCD_TRIAL_EXCEPTIONS_PREF, 0);
    registry.register_dictionary_pref(OBSOLETE_TOP_LEVEL_TPCD_TRIAL_EXCEPTIONS_PREF, 0);
    registry.register_dictionary_pref(OBSOLETE_TOP_LEVEL_TPCD_ORIGIN_TRIAL_EXCEPTIONS_PREF, 0);
    registry.register_dictionary_pref(OBSOLETE_TRACKING_PROTECTION_EXCEPTIONS_PREF, 0);
    registry.register_dictionary_pref(OBSOLETE_REDUCED_ACCEPT_LANGUAGE_EXCEPTIONS_PREF, 0);
    registry.register_boolean_pref(BUG_364820109_ALREADY_WORKED_AROUND_PREF, false);
    registry.register_boolean_pref(LOCAL_NETWORK_ACCESS_MIGRATE_EXCEPTIONS_PREF, false);
}

/// The rule maps that a [`PrefProvider`] needs: the rules of one pref, keyed
/// by the content type of the pref.
pub trait ProviderValueMap:
    ValueMap<
        Url = GURL,
        ContentType = ContentSettingsType,
        Pattern = ContentSettingsPattern,
        Metadata = RuleMetaData,
    > + Default
{
}

impl<T> ProviderValueMap for T where
    T: ValueMap<
            Url = GURL,
            ContentType = ContentSettingsType,
            Pattern = ContentSettingsPattern,
            Metadata = RuleMetaData,
        > + Default
{
}

/// A [`ContentSettingsPref`] of a provider.
pub type PrefOf<S, V> = ContentSettingsPref<PatternPairCodec, PrefHandle<S>, V>;

/// The observers of a provider: called with the two patterns and the type.
pub type Observer =
    Box<dyn FnMut(&ContentSettingsPattern, &ContentSettingsPattern, ContentSettingsType)>;

/// The rules that a provider returns from [`PrefProvider::get_rule`].
pub type ProviderRule = Rule<ContentSettingsPattern, RuleMetaData>;

/// `PrefProvider`: the content settings provider that takes its settings out
/// of the pref service.
pub struct PrefProvider<S: PrefService, V: ProviderValueMap> {
    /// `prefs_`. `None` after [`PrefProvider::shutdown_on_ui_thread`].
    prefs: Option<Rc<RefCell<S>>>,
    off_the_record: bool,
    store_last_modified: bool,
    content_settings_prefs: BTreeMap<ContentSettingsType, PrefOf<S, V>>,
    observers: Rc<RefCell<Vec<Observer>>>,
    registry: Rc<ContentSettingsRegistry>,
    features: Rc<FeatureList>,
    histograms: Histograms,
    /// `clock_`.
    clock: Rc<dyn Clock>,
}

impl<S: PrefService, V: ProviderValueMap> PrefProvider<S, V> {
    /// `PrefProvider::PrefProvider`. The pattern version of the pref is
    /// checked first. A pref of a newer version is not read, and the provider
    /// has no settings then. The `restore_session` flag and the value maps are
    /// those of [`PrefSettings`].
    pub fn new(
        prefs: Rc<RefCell<S>>,
        off_the_record: bool,
        store_last_modified: bool,
        restore_session: bool,
        registry: Rc<ContentSettingsRegistry>,
        features: Rc<FeatureList>,
        histograms: Histograms,
    ) -> Self {
        let mut provider = Self {
            prefs: Some(prefs.clone()),
            off_the_record,
            store_last_modified,
            content_settings_prefs: BTreeMap::new(),
            observers: Rc::new(RefCell::new(Vec::new())),
            registry,
            features,
            histograms,
            clock: Rc::new(DefaultClock),
        };

        // Verify the preferences version.
        {
            let mut service = prefs.borrow_mut();
            if !service.has_pref_path(CONTENT_SETTINGS_VERSION) {
                service.set_integer(CONTENT_SETTINGS_VERSION, CONTENT_SETTINGS_PATTERN_VERSION);
            }
            if service.get_integer(CONTENT_SETTINGS_VERSION) > CONTENT_SETTINGS_PATTERN_VERSION {
                return provider;
            }
        }

        provider.discard_or_migrate_obsolete_preferences();

        let registry = provider.registry.clone();
        let features = provider.features.clone();
        for info in registry.website_settings_registry().iter() {
            let content_type = info.type_();
            let features = features.clone();
            let type_expires_actively: Rc<dyn Fn(ContentSettingsType) -> bool> =
                Rc::new(move |t| should_type_expire_actively(&features, t));
            let observers = provider.observers.clone();
            let callback: NotifyCallback<ContentSettingsPattern, ContentSettingsType> = Box::new(
                move |primary: &ContentSettingsPattern,
                      secondary: &ContentSettingsPattern,
                      t: ContentSettingsType| {
                    notify(&observers, primary, secondary, t);
                },
            );
            let pref = ContentSettingsPref::new(
                PrefSettings {
                    content_type,
                    off_the_record,
                    restore_session,
                    type_expires_actively,
                },
                PatternPairCodec,
                PrefHandle {
                    service: prefs.clone(),
                    path: info.pref_name().to_string(),
                },
                V::default(),
                V::default(),
                callback,
            );
            // `std::map::insert` keeps the first entry for a key.
            provider
                .content_settings_prefs
                .entry(content_type)
                .or_insert(pref);
        }

        provider.migrate_geolocation_exceptions();
        provider.migrate_local_network_access_exceptions();

        if !off_the_record {
            let num_exceptions: usize = provider
                .content_settings_prefs
                .values()
                .map(|pref| pref.get_num_exceptions())
                .sum();
            provider.histograms.record(
                "ContentSettings.NumberOfExceptions",
                i64::try_from(num_exceptions).unwrap_or(i64::MAX),
            );
        }

        provider
    }

    /// `PrefProvider::supports_type`.
    fn supports_type(&self, content_type: ContentSettingsType) -> bool {
        self.content_settings_prefs.contains_key(&content_type)
    }

    /// `PrefProvider::GetPref`.
    ///
    /// # Panics
    ///
    /// Panics when there is no pref for `content_type`, as the C++ `CHECK`
    /// does.
    pub fn get_pref(&self, content_type: ContentSettingsType) -> &PrefOf<S, V> {
        match self.content_settings_prefs.get(&content_type) {
            Some(pref) => pref,
            None => panic!("no content settings pref for {content_type:?}"),
        }
    }

    /// `PrefProvider::GetPref` for changes.
    ///
    /// # Panics
    ///
    /// Panics when there is no pref for `content_type`, as [`Self::get_pref`].
    fn get_pref_mut(&mut self, content_type: ContentSettingsType) -> &mut PrefOf<S, V> {
        match self.content_settings_prefs.get_mut(&content_type) {
            Some(pref) => pref,
            None => panic!("no content settings pref for {content_type:?}"),
        }
    }

    /// `GetRuleIterator`. `None` when the type is not supported or has no
    /// rules.
    pub fn get_rule_iterator(
        &self,
        content_type: ContentSettingsType,
        off_the_record: bool,
    ) -> Option<RuleIter<'_, ContentSettingsPattern, RuleMetaData>> {
        if !self.supports_type(content_type) {
            return None;
        }
        self.get_pref(content_type)
            .get_rule_iterator(off_the_record)
    }

    /// `GetRule`: the first rule that matches both URLs, or `None`.
    pub fn get_rule(
        &self,
        primary_url: &GURL,
        secondary_url: &GURL,
        content_type: ContentSettingsType,
        off_the_record: bool,
    ) -> Option<ProviderRule> {
        if !self.supports_type(content_type) {
            return None;
        }
        self.get_pref(content_type)
            .get_rule(primary_url, secondary_url, off_the_record)
    }

    /// `SetWebsiteSetting`. Returns true when the provider stores the setting.
    /// The default settings, which use the wildcard for both patterns, are
    /// not stored here.
    pub fn set_website_setting(
        &mut self,
        primary_pattern: &ContentSettingsPattern,
        secondary_pattern: &ContentSettingsPattern,
        content_type: ContentSettingsType,
        in_value: &Value,
        constraints: &ContentSettingConstraints,
    ) -> bool {
        if !self.supports_type(content_type) {
            return false;
        }

        // Default settings are set with a wildcard for both patterns. The
        // default provider handles them.
        let wildcard = ContentSettingsPattern::wildcard();
        if *primary_pattern == wildcard && *secondary_pattern == wildcard {
            return false;
        }

        let modified_time = if self.store_last_modified {
            self.clock.now()
        } else {
            Time::default()
        };

        debug_assert!(
            !constraints.track_last_visit_for_autoexpiration()
                || self.can_track_last_visit(content_type),
        );
        // Last visit timestamps can only be tracked for host-specific patterns.
        debug_assert!(
            !constraints.track_last_visit_for_autoexpiration()
                || !primary_pattern.get_host().is_empty(),
        );

        let last_visited = if constraints.track_last_visit_for_autoexpiration() {
            get_coarse_visited_time(&self.features, self.clock.now())
        } else {
            Time::default()
        };

        let mut metadata = RuleMetaData::default();
        metadata.set_last_modified(modified_time);
        metadata.set_last_visited(last_visited);
        metadata.set_from_constraints(constraints);

        // A ONE_TIME setting is set by the one time provider, so it is the
        // ephemeral grant that the persistent setting must handle.
        if constraints.session_model() == MojomSessionModel::ONE_TIME {
            debug_assert!(types_with_temporary_grants_in_hcsm().contains(&content_type));

            let mut session_model = None;
            let new_value = self.value_for_handling_ephemeral_grant(
                primary_pattern,
                secondary_pattern,
                content_type,
                in_value,
                constraints,
                &mut session_model,
            );
            if let Some(new_value) = new_value {
                if let Some(session_model) = session_model {
                    metadata.set_session_model(session_model);
                }
                self.get_pref_mut(content_type).set_website_setting(
                    primary_pattern.clone(),
                    secondary_pattern.clone(),
                    new_value,
                    metadata,
                );
            }
            return true;
        }

        self.get_pref_mut(content_type).set_website_setting(
            primary_pattern.clone(),
            secondary_pattern.clone(),
            in_value.clone(),
            metadata,
        );
        true
    }

    /// `ValueForHandlingEphemeralGrant`. Returns the value to store, where
    /// `Some(Value::Null)` deletes the setting, or `None` when nothing changes.
    /// `session_model` is set when the current rule is read.
    ///
    /// # Panics
    ///
    /// Panics when the permission registry has no entry for `content_type`,
    /// or when the current rule does not match the patterns, as the C++
    /// `CHECK`s do.
    fn value_for_handling_ephemeral_grant(
        &self,
        primary_pattern: &ContentSettingsPattern,
        secondary_pattern: &ContentSettingsPattern,
        content_type: ContentSettingsType,
        in_value: &Value,
        constraints: &ContentSettingConstraints,
        session_model: &mut Option<SessionModel>,
    ) -> Option<Value> {
        // If the persistent grant should be cleared, clear it.
        if constraints.ephemeral_clears_persistent_grant() {
            return Some(Value::Null);
        }

        // Otherwise, reset the states that may be BLOCKED to ASK.
        let registry = self.registry.clone();
        let info = permission_info(&registry, content_type);

        let setting = info.delegate().from_value(in_value)?;
        let current_rule = self.get_pref(content_type).get_rule(
            &primary_pattern.to_representative_url(),
            &secondary_pattern.to_representative_url(),
            self.off_the_record,
        )?;
        assert!(
            current_rule.primary_pattern == *primary_pattern
                && current_rule.secondary_pattern == *secondary_pattern,
            "the current rule has other patterns"
        );
        let current_setting = info.delegate().from_value(&current_rule.value);
        *session_model = Some(current_rule.metadata.session_model());
        let Some(current_setting) = current_setting else {
            // An invalid setting is cleaned up.
            return Some(Value::Null);
        };

        let new_setting = info
            .delegate()
            .remove_blocked_permissions_for_ephemeral_grant(&current_setting, &setting);
        if new_setting != current_setting {
            if info.delegate().is_undecided(&new_setting) {
                Some(Value::Null)
            } else {
                Some(info.delegate().to_value(&new_setting))
            }
        } else {
            None
        }
    }

    /// `CanTrackLastVisit`: the permission has a delegate that tracks visits.
    fn can_track_last_visit(&self, content_type: ContentSettingsType) -> bool {
        self.registry
            .permission_settings_registry()
            .get(content_type)
            .is_some_and(|info| info.delegate().can_track_last_visit())
    }

    /// `PrefProvider::UpdateSetting`. Finds the first rule that `is_match`
    /// accepts, and updates it with `perform_update`. The pref is written
    /// with the updated rule. Returns whether a setting was updated.
    fn update_setting(
        &mut self,
        content_type: ContentSettingsType,
        is_match: impl Fn(&ProviderRule) -> bool,
        perform_update: impl FnOnce(&mut ProviderRule) -> bool,
    ) -> bool {
        if !self.supports_type(content_type) {
            return false;
        }

        let off_the_record = self.off_the_record;
        let found = {
            let pref = self.get_pref(content_type);
            let Some(mut rules) = pref.get_rule_iterator(off_the_record) else {
                return false;
            };
            rules.find(|rule| is_match(rule))
        };
        let Some(mut rule) = found else {
            return false;
        };
        if !perform_update(&mut rule) {
            return false;
        }

        let Rule {
            primary_pattern,
            secondary_pattern,
            value,
            metadata,
        } = rule;
        self.get_pref_mut(content_type).set_website_setting(
            primary_pattern,
            secondary_pattern,
            value,
            metadata,
        );
        true
    }

    /// `UpdateLastUsedTime`.
    pub fn update_last_used_time(
        &mut self,
        primary_url: &GURL,
        secondary_url: &GURL,
        content_type: ContentSettingsType,
        time: Time,
    ) -> bool {
        self.update_setting(
            content_type,
            |rule| {
                rule.primary_pattern.matches(primary_url)
                    && rule.secondary_pattern.matches(secondary_url)
            },
            |rule| {
                rule.metadata.set_last_used(time);
                true
            },
        )
    }

    /// `UpdateLastVisitTime`.
    pub fn update_last_visit_time(
        &mut self,
        primary_pattern: &ContentSettingsPattern,
        secondary_pattern: &ContentSettingsPattern,
        content_type: ContentSettingsType,
    ) -> bool {
        let clock = self.clock.clone();
        let features = self.features.clone();
        self.update_setting(
            content_type,
            |rule| {
                rule.primary_pattern == *primary_pattern
                    && rule.secondary_pattern == *secondary_pattern
            },
            |rule| {
                rule.metadata
                    .set_last_visited(get_coarse_visited_time(&features, clock.now()));
                true
            },
        )
    }

    /// `SetAutorevocationBypassedByUser`.
    pub fn set_autorevocation_bypassed_by_user(
        &mut self,
        primary_pattern: &ContentSettingsPattern,
        secondary_pattern: &ContentSettingsPattern,
        content_type: ContentSettingsType,
    ) -> bool {
        self.update_setting(
            content_type,
            |rule| {
                rule.primary_pattern == *primary_pattern
                    && rule.secondary_pattern == *secondary_pattern
            },
            |rule| {
                rule.metadata.set_autorevocation_bypassed_by_user(true);
                true
            },
        )
    }

    /// `RenewContentSetting`. Only settings that have a lifetime can be
    /// renewed. Returns the time left before the old expiration, if a setting
    /// was renewed.
    pub fn renew_content_setting(
        &mut self,
        primary_url: &GURL,
        secondary_url: &GURL,
        content_type: ContentSettingsType,
        setting_to_match: Option<ContentSetting>,
    ) -> Option<TimeDelta> {
        let clock = self.clock.clone();
        let mut delta_to_expiration = None;
        self.update_setting(
            content_type,
            |rule| {
                rule.primary_pattern.matches(primary_url)
                    && rule.secondary_pattern.matches(secondary_url)
                    && setting_to_match
                        .is_none_or(|setting| setting == value_to_content_setting(&rule.value))
            },
            |rule| {
                // Only settings whose lifetimes are non-zero can be renewed.
                if rule.metadata.lifetime() == TimeDelta::ZERO {
                    return false;
                }
                // The C++ reads the clock at each use, so this does too.
                if rule.metadata.expiration() < clock.now() {
                    return false;
                }
                let lifetime = rule.metadata.lifetime();
                delta_to_expiration = Some(rule.metadata.expiration() - clock.now());
                rule.metadata
                    .set_expiration_and_lifetime(clock.now() + lifetime, lifetime);
                true
            },
        );
        delta_to_expiration
    }

    /// `SetWebsiteSetting` of the observers: adds an observer that is called
    /// with the patterns and the type of each change.
    pub fn add_observer(&mut self, observer: Observer) {
        self.observers.borrow_mut().push(observer);
    }

    /// `RemoveAllObservers`.
    pub fn remove_all_observers(&mut self) {
        self.observers.borrow_mut().clear();
    }

    /// `PrefProvider::ClearAllContentSettingsRules`.
    pub fn clear_all_content_settings_rules(&mut self, content_type: ContentSettingsType) {
        if self.supports_type(content_type) {
            self.get_pref_mut(content_type)
                .clear_all_content_settings_rules();
        }
    }

    /// `PrefProvider::ShutdownOnUIThread`. The prefs are forgotten. Reads then
    /// see no settings, and writes do nothing.
    pub fn shutdown_on_ui_thread(&mut self) {
        self.remove_all_observers();
        for pref in self.content_settings_prefs.values_mut() {
            pref.on_shutdown();
        }
        self.prefs = None;
    }

    /// `PrefProvider::SetClockForTesting`.
    pub fn set_clock_for_testing(&mut self, clock: Rc<dyn Clock>) {
        self.clock = clock.clone();
        for pref in self.content_settings_prefs.values_mut() {
            pref.set_clock_for_testing(clock.clone());
        }
    }

    /// The owner calls this when the pref of `content_type` changed outside
    /// this provider. It stands in for the `PrefChangeRegistrar` observer.
    pub fn on_pref_changed(&mut self, content_type: ContentSettingsType) {
        if self.supports_type(content_type) {
            self.get_pref_mut(content_type).on_pref_changed();
        }
    }

    /// `PrefProvider::DiscardOrMigrateObsoletePreferences`: clears the obsolete
    /// prefs of the profile. The off-the-record profile does not clear them.
    fn discard_or_migrate_obsolete_preferences(&mut self) {
        if self.off_the_record {
            return;
        }
        for path in [
            OBSOLETE_INSTALLED_WEB_APP_METADATA_EXCEPTIONS_PREF,
            OBSOLETE_PPAPI_BROKER_EXCEPTIONS_PREF,
            OBSOLETE_GET_DISPLAY_MEDIA_SET_AUTO_SELECT_ALL_SCREENS_ALLOWED_FOR_URLS_EXCEPTIONS_PREF,
            OBSOLETE_FEDERATED_IDENTITY_ACTIVE_SESSION_EXCEPTIONS_PREF,
            OBSOLETE_PRIVATE_NETWORK_CHOOSER_DATA_PREF,
            OBSOLETE_TPCD_HEURISTICS_GRANTS_PREF,
            OBSOLETE_TOP_LEVEL_STORAGE_ACCESS_EXCEPTIONS_PREF,
            OBSOLETE_TPCD_TRIAL_EXCEPTIONS_PREF,
            OBSOLETE_TOP_LEVEL_TPCD_TRIAL_EXCEPTIONS_PREF,
            OBSOLETE_TOP_LEVEL_TPCD_ORIGIN_TRIAL_EXCEPTIONS_PREF,
            OBSOLETE_TRACKING_PROTECTION_EXCEPTIONS_PREF,
            OBSOLETE_REDUCED_ACCEPT_LANGUAGE_EXCEPTIONS_PREF,
            BUG_364820109_ALREADY_WORKED_AROUND_PREF,
        ] {
            self.with_service_mut(|service| service.clear_pref(path));
        }
    }

    /// `PrefProvider::MigrateGeolocationExceptions`. Moves the exceptions
    /// between `GEOLOCATION` and `GEOLOCATION_WITH_OPTIONS` when the
    /// approximate geolocation feature changes.
    ///
    /// # Panics
    ///
    /// Panics when the permission registry has no `GEOLOCATION_WITH_OPTIONS`
    /// entry while a rule is migrated, or when a rule of that type does not
    /// hold a geolocation setting.
    fn migrate_geolocation_exceptions(&mut self) {
        if self.off_the_record {
            return;
        }
        let registry = self.registry.clone();
        let features = self.features.clone();

        // Migrate when the feature gets enabled the first time.
        if features.is_enabled(&APPROXIMATE_GEOLOCATION_PERMISSION)
            && !self.get_boolean(GEOLOCATION_MIGRATE_EXCEPTIONS_PREF)
        {
            let info = permission_info(&registry, ContentSettingsType::GEOLOCATION_WITH_OPTIONS);
            let rules = self.collect_rules(ContentSettingsType::GEOLOCATION);
            for rule in rules {
                let content_setting = value_to_content_setting(&rule.value);
                let geolocation_setting = GeolocationSetting {
                    approximate: to_permission_option(content_setting),
                    precise: to_permission_option(content_setting),
                };
                let value = info
                    .delegate()
                    .to_value(&PermissionSetting::Geolocation(geolocation_setting));
                self.get_pref_mut(ContentSettingsType::GEOLOCATION_WITH_OPTIONS)
                    .set_website_setting(
                        rule.primary_pattern,
                        rule.secondary_pattern,
                        value,
                        rule.metadata,
                    );
            }
            self.get_pref_mut(ContentSettingsType::GEOLOCATION)
                .clear_all_content_settings_rules();
            self.set_boolean(GEOLOCATION_MIGRATE_EXCEPTIONS_PREF, true);
        }

        // Migrate back when the feature is disabled the first time.
        if !features.is_enabled(&APPROXIMATE_GEOLOCATION_PERMISSION)
            && self.get_boolean(GEOLOCATION_MIGRATE_EXCEPTIONS_PREF)
        {
            let info = permission_info(&registry, ContentSettingsType::GEOLOCATION_WITH_OPTIONS);
            let rules = self.collect_rules(ContentSettingsType::GEOLOCATION_WITH_OPTIONS);
            for rule in rules {
                let setting = value_to_permission_setting(&info, &rule.value);
                let PermissionSetting::Geolocation(geolocation_setting) = setting else {
                    panic!("a geolocation rule does not hold a geolocation setting");
                };
                self.get_pref_mut(ContentSettingsType::GEOLOCATION)
                    .set_website_setting(
                        rule.primary_pattern,
                        rule.secondary_pattern,
                        content_setting_to_value(to_content_setting(geolocation_setting.precise)),
                        rule.metadata,
                    );
            }
            self.get_pref_mut(ContentSettingsType::GEOLOCATION_WITH_OPTIONS)
                .clear_all_content_settings_rules();
            self.set_boolean(GEOLOCATION_MIGRATE_EXCEPTIONS_PREF, false);
        }
    }

    /// `PrefProvider::MigrateLocalNetworkAccessExceptions`. Moves the
    /// exceptions of `LOCAL_NETWORK_ACCESS` to `LOCAL_NETWORK` and
    /// `LOOPBACK_NETWORK`, once, when the feature is on.
    ///
    /// # Panics
    ///
    /// Panics when a pref of the three types is missing.
    fn migrate_local_network_access_exceptions(&mut self) {
        if self.off_the_record {
            return;
        }
        // If the feature is off, nothing is migrated.
        if !self.features.is_enabled(&LOCAL_NETWORK_ACCESS_CHECKS) {
            return;
        }

        // Migrate only once. All exceptions go to LOCAL_NETWORK, but only the
        // ALLOW exceptions go to LOOPBACK_NETWORK.
        if !self.get_boolean(LOCAL_NETWORK_ACCESS_MIGRATE_EXCEPTIONS_PREF) {
            let rules = self.collect_rules(ContentSettingsType::LOCAL_NETWORK_ACCESS);
            for rule in rules {
                let content_setting = value_to_content_setting(&rule.value);
                self.get_pref_mut(ContentSettingsType::LOCAL_NETWORK)
                    .set_website_setting(
                        rule.primary_pattern.clone(),
                        rule.secondary_pattern.clone(),
                        content_setting_to_value(content_setting),
                        rule.metadata.clone(),
                    );
                if content_setting != ContentSetting::Block {
                    self.get_pref_mut(ContentSettingsType::LOOPBACK_NETWORK)
                        .set_website_setting(
                            rule.primary_pattern,
                            rule.secondary_pattern,
                            content_setting_to_value(content_setting),
                            rule.metadata,
                        );
                }
            }
            self.get_pref_mut(ContentSettingsType::LOCAL_NETWORK_ACCESS)
                .clear_all_content_settings_rules();
            self.set_boolean(LOCAL_NETWORK_ACCESS_MIGRATE_EXCEPTIONS_PREF, true);
        }
    }

    /// The rules of one pref, collected before the other prefs change. The
    /// C++ iterator is over a different pref, so the result is the same.
    fn collect_rules(&self, content_type: ContentSettingsType) -> Vec<ProviderRule> {
        match self.get_pref(content_type).get_rule_iterator(false) {
            Some(rules) => rules.collect(),
            None => Vec::new(),
        }
    }

    /// Runs `f` on the pref service. After shutdown there is none, and `f` is
    /// not run.
    fn with_service_mut(&self, f: impl FnOnce(&mut S)) {
        if let Some(prefs) = &self.prefs {
            f(&mut prefs.borrow_mut());
        }
    }

    /// `PrefService::GetBoolean`. After shutdown the value is `false`.
    fn get_boolean(&self, path: &str) -> bool {
        match &self.prefs {
            Some(prefs) => prefs.borrow().get_boolean(path),
            None => false,
        }
    }

    /// `PrefService::SetBoolean`.
    fn set_boolean(&self, path: &str, value: bool) {
        self.with_service_mut(|service| service.set_boolean(path, value));
    }
}

/// `PrefProvider::Notify`: calls every observer, in the order they were added.
fn notify(
    observers: &RefCell<Vec<Observer>>,
    primary_pattern: &ContentSettingsPattern,
    secondary_pattern: &ContentSettingsPattern,
    content_type: ContentSettingsType,
) {
    for observer in observers.borrow_mut().iter_mut() {
        observer(primary_pattern, secondary_pattern, content_type);
    }
}

impl<S: PrefService, V: ProviderValueMap> Drop for PrefProvider<S, V> {
    /// `~PrefProvider`: the provider must be shut down first.
    fn drop(&mut self) {
        debug_assert!(self.prefs.is_none(), "the provider was not shut down");
    }
}

/// The permission settings info of `content_type`.
///
/// # Panics
///
/// Panics when there is no entry, as the C++ `CHECK` does.
fn permission_info(
    registry: &ContentSettingsRegistry,
    content_type: ContentSettingsType,
) -> Rc<PermissionSettingsInfo> {
    match registry.permission_settings_registry().get(content_type) {
        Some(info) => info.clone(),
        None => panic!("no permission settings info for {content_type:?}"),
    }
}

/// `ValueToPermissionSetting`: the setting of `value`, or the initial default
/// setting when `value` is not a setting.
fn value_to_permission_setting(info: &PermissionSettingsInfo, value: &Value) -> PermissionSetting {
    info.delegate()
        .from_value(value)
        .unwrap_or_else(|| info.get_initial_default_setting())
}
