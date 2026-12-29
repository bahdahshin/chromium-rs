// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content_settings_pref_provider_unittest.cc`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::Clock;
use chromium_base::value::Value;
use chromium_mojom::components::content_settings::core::common::content_settings_enums::SessionModel;
use chromium_mojom::components::content_settings::core::common::content_settings_types::ContentSettingsType;
use components_content_settings_s1::content_settings::{ContentSetting, PermissionSetting};
use components_content_settings_s1::content_settings_pattern::ContentSettingsPattern;
use components_history_s1::content_settings_constraints::ContentSettingConstraints;

use crate::content_settings_registry::ContentSettingsRegistry;
use crate::pref::DefaultClock;
use crate::pref_provider::{register_profile_prefs, PrefProvider, ProfilePrefRegistry};
use crate::test_support::{FakePrefService, OriginValueMap};

type Provider = PrefProvider<FakePrefService, OriginValueMap>;

/// The registration of the defaults. The fake service needs none, so the
/// registrations are dropped.
struct NoRegistry;

impl ProfilePrefRegistry for NoRegistry {
    fn register_integer_pref(&mut self, _path: &str, _default: i32) {}
    fn register_boolean_pref(&mut self, _path: &str, _default: bool) {}
    fn register_dictionary_pref(&mut self, _path: &str, _flags: u32) {}
    fn register_list_pref(&mut self, _path: &str, _flags: u32) {}
}

struct Fixture {
    registry: Rc<ContentSettingsRegistry>,
    provider: Provider,
}

impl Drop for Fixture {
    /// `TearDown`: shuts the provider down.
    fn drop(&mut self) {
        self.provider.shutdown_on_ui_thread();
    }
}

impl Fixture {
    fn new() -> Self {
        // `ContentSettingsRegistry::GetInstance()`.
        let registry = ContentSettingsRegistry::get_instance();
        register_profile_prefs(&mut NoRegistry, registry.website_settings_registry());
        let prefs = Rc::new(RefCell::new(FakePrefService::default()));
        let provider = PrefProvider::new(
            prefs,
            false,
            true,
            false,
            registry.clone(),
            Rc::new(FeatureList::default()),
            Histograms::default(),
        );
        Self { registry, provider }
    }

    fn info_value(&self, setting: ContentSetting) -> Value {
        let info = self
            .registry
            .permission_settings_registry()
            .get(ContentSettingsType::MEDIASTREAM_CAMERA)
            .expect("the camera permission has info");
        info.delegate()
            .to_value(&PermissionSetting::Content(setting))
    }

    fn rule_value(
        &self,
        primary: &ContentSettingsPattern,
        secondary: &ContentSettingsPattern,
    ) -> Option<Value> {
        self.provider
            .get_rule(
                &primary.to_representative_url(),
                &secondary.to_representative_url(),
                ContentSettingsType::MEDIASTREAM_CAMERA,
                false,
            )
            .map(|rule| rule.value)
    }
}

#[test]
fn ephemeral_grant_clears_persistent_grant() {
    let mut fixture = Fixture::new();
    let info_value_allowed = fixture.info_value(ContentSetting::Allow);

    let primary_pattern = ContentSettingsPattern::from_string("https://example.com");
    let secondary_pattern = ContentSettingsPattern::wildcard();

    let allowed_value = info_value_allowed.clone();
    fixture.provider.set_website_setting(
        &primary_pattern,
        &secondary_pattern,
        ContentSettingsType::MEDIASTREAM_CAMERA,
        &allowed_value,
        &ContentSettingConstraints::new(DefaultClock.now()),
    );

    assert_eq!(
        fixture.rule_value(&primary_pattern, &secondary_pattern),
        Some(allowed_value.clone())
    );

    let mut constraints = ContentSettingConstraints::new(DefaultClock.now());
    constraints.set_session_model(SessionModel::ONE_TIME);
    constraints.set_ephemeral_clears_persistent_grant(true);

    fixture.provider.set_website_setting(
        &primary_pattern,
        &secondary_pattern,
        ContentSettingsType::MEDIASTREAM_CAMERA,
        &allowed_value,
        &constraints,
    );

    assert_eq!(
        fixture.rule_value(&primary_pattern, &secondary_pattern),
        None
    );
}

#[test]
fn ephemeral_grant_sets_blocked_to_ask() {
    let mut fixture = Fixture::new();
    let blocked_value = fixture.info_value(ContentSetting::Block);

    let primary_pattern = ContentSettingsPattern::from_string("https://example.com");
    let secondary_pattern = ContentSettingsPattern::wildcard();

    assert_eq!(
        fixture.rule_value(&primary_pattern, &secondary_pattern),
        None
    );

    fixture.provider.set_website_setting(
        &primary_pattern,
        &secondary_pattern,
        ContentSettingsType::MEDIASTREAM_CAMERA,
        &blocked_value,
        &ContentSettingConstraints::new(DefaultClock.now()),
    );

    assert_eq!(
        fixture.rule_value(&primary_pattern, &secondary_pattern),
        Some(blocked_value.clone())
    );

    let mut constraints = ContentSettingConstraints::new(DefaultClock.now());
    constraints.set_session_model(SessionModel::ONE_TIME);

    let allowed_value = fixture.info_value(ContentSetting::Allow);
    fixture.provider.set_website_setting(
        &primary_pattern,
        &secondary_pattern,
        ContentSettingsType::MEDIASTREAM_CAMERA,
        &allowed_value,
        &constraints,
    );

    // The blocked state became ASK, which is not stored, so no rule is left.
    let _ask_value = fixture.info_value(ContentSetting::Ask);
    assert_eq!(
        fixture.rule_value(&primary_pattern, &secondary_pattern),
        None
    );
}
