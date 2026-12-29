// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `permission_settings_info.{h,cc}` and
//! `permission_settings_registry.{h,cc}`, and of `IsMorePermissive` from
//! `content_settings_utils.cc`.
//!
//! This is a private module. The C++ `PermissionSettingsInfo::Delegate` is a
//! trait, [`PermissionSettingsDelegate`]. Its implementations are
//! [`crate::geolocation_setting_delegate::GeolocationSettingDelegate`] and
//! the content setting delegate in [`crate::content_settings_info`].

use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::value::Value;
use chromium_mojom::components::content_settings::core::common::content_settings_types::ContentSettingsType;
use components_content_settings_s1::content_settings::{
    ContentSetting, PermissionOption, PermissionSetting,
};

use crate::website_settings::{
    IncognitoBehavior, LossyStatus, Platforms, ScopingType, SyncStatus, WebsiteSettingsInfo,
    WebsiteSettingsRegistry,
};

/// `PermissionSettingsInfo::OriginRestriction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OriginRestriction {
    ExceptionsOnSecureOriginsOnly,
    ExceptionsOnSecureAndInsecureOrigins,
}

/// `PermissionSettingsInfo::Delegate`: what the permission type does with its
/// values. The methods without a body are pure virtual in the C++.
///
/// The `PermissionSetting` arguments of the methods are of the kind that the
/// implementation takes. Each implementation panics when it gets the other
/// kind, as the C++ `std::get` throws.
pub trait PermissionSettingsDelegate {
    fn is_valid(&self, setting: &PermissionSetting) -> bool;
    fn is_default_setting_valid(&self, setting: &PermissionSetting) -> bool;
    fn inherit_in_incognito(&self, setting: &PermissionSetting) -> PermissionSetting;
    fn is_any_permission_allowed(&self, setting: &PermissionSetting) -> bool;
    fn is_undecided(&self, setting: &PermissionSetting) -> bool;

    /// `Delegate::IsBlocked`: neither allowed nor undecided.
    fn is_blocked(&self, setting: &PermissionSetting) -> bool {
        !self.is_any_permission_allowed(setting) && !self.is_undecided(setting)
    }

    fn remove_blocked_permissions_for_ephemeral_grant(
        &self,
        setting: &PermissionSetting,
        new_ephemeral_setting: &PermissionSetting,
    ) -> PermissionSetting;
    fn can_track_last_visit(&self) -> bool;
    fn should_coalesce_ephemeral_state(&self) -> bool;
    fn apply_permission_embargo(&self, setting: &PermissionSetting) -> PermissionSetting;

    /// `Delegate::CoalesceEphemeralState`. The C++ default is `NOTREACHED()`,
    /// so an implementation that does not coalesce must not be asked.
    ///
    /// # Panics
    ///
    /// The default panics, as `NOTREACHED()` ends the process.
    fn coalesce_ephemeral_state(
        &self,
        _persistent_permission_setting: &PermissionSetting,
        _ephemeral_permission_setting: &PermissionSetting,
    ) -> PermissionSetting {
        unreachable!("CoalesceEphemeralState is not implemented by this delegate")
    }

    fn to_permission_setting(&self, setting: ContentSetting) -> PermissionSetting;
    fn to_value(&self, setting: &PermissionSetting) -> Value;
    #[allow(clippy::wrong_self_convention)]
    fn from_value(&self, value: &Value) -> Option<PermissionSetting>;
}

/// `IsMorePermissive(ContentSetting, ContentSetting)`: whether `a` comes before
/// `b` in the order ALLOW, SESSION_ONLY, ASK, BLOCK.
///
/// # Panics
///
/// Panics for a setting that is not in that order (`NOTREACHED`).
pub fn is_more_permissive_content_setting(a: ContentSetting, b: ContentSetting) -> bool {
    const ORDER: [ContentSetting; 4] = [
        ContentSetting::Allow,
        ContentSetting::SessionOnly,
        ContentSetting::Ask,
        ContentSetting::Block,
    ];
    for setting in ORDER {
        if setting == b {
            return false;
        }
        if setting == a {
            return true;
        }
    }
    unreachable!("IsMorePermissive: setting is not in the order")
}

/// `IsMorePermissive(PermissionOption, PermissionOption)`: whether `a` comes
/// before `b` in the order Allowed, Ask, Denied.
///
/// # Panics
///
/// Panics for an option that is not in that order (`NOTREACHED`).
pub fn is_more_permissive_permission_option(a: PermissionOption, b: PermissionOption) -> bool {
    const ORDER: [PermissionOption; 3] = [
        PermissionOption::Allowed,
        PermissionOption::Ask,
        PermissionOption::Denied,
    ];
    for setting in ORDER {
        if setting == b {
            return false;
        }
        if setting == a {
            return true;
        }
    }
    unreachable!("IsMorePermissive: option is not in the order")
}

/// `content_settings::PermissionSettingsInfo`: the website settings of a
/// permission type, its allowed schemes, its origin restriction and its delegate.
pub struct PermissionSettingsInfo {
    website_settings_info: WebsiteSettingsInfo,
    allowlisted_primary_schemes: Vec<String>,
    origin_restriction: OriginRestriction,
    delegate: Box<dyn PermissionSettingsDelegate>,
}

impl PermissionSettingsInfo {
    /// The constructor. The C++ `CHECK(delegate_)` always holds here, since a
    /// `Box` cannot be null.
    pub fn new(
        website_settings_info: WebsiteSettingsInfo,
        allowlisted_primary_schemes: &[&str],
        origin_restriction: OriginRestriction,
        delegate: Box<dyn PermissionSettingsDelegate>,
    ) -> Self {
        Self {
            website_settings_info,
            allowlisted_primary_schemes: allowlisted_primary_schemes
                .iter()
                .map(|scheme| scheme.to_string())
                .collect(),
            origin_restriction,
            delegate,
        }
    }

    pub fn website_settings_info(&self) -> &WebsiteSettingsInfo {
        &self.website_settings_info
    }

    pub fn allowlisted_primary_schemes(&self) -> &[String] {
        &self.allowlisted_primary_schemes
    }

    pub fn origin_restriction(&self) -> OriginRestriction {
        self.origin_restriction
    }

    pub fn delegate(&self) -> &dyn PermissionSettingsDelegate {
        self.delegate.as_ref()
    }

    /// `PermissionSettingsInfo::GetInitialDefaultSetting`.
    ///
    /// # Panics
    ///
    /// Panics when the initial default value does not read back as a setting
    /// of this type.
    pub fn get_initial_default_setting(&self) -> PermissionSetting {
        let initial_default = self.website_settings_info.initial_default_value();
        let Some(default_setting) = self.delegate.from_value(initial_default) else {
            unreachable!("the initial default value is not a setting of this type")
        };
        assert!(
            self.delegate.is_valid(&default_setting),
            "the initial default setting is not valid"
        );
        default_setting
    }
}

/// `content_settings::PermissionSettingsRegistry`: the permission types of the
/// platform, by type. Each one is registered in the website settings too.
pub struct PermissionSettingsRegistry {
    permission_settings_info: BTreeMap<ContentSettingsType, Rc<PermissionSettingsInfo>>,
}

impl PermissionSettingsRegistry {
    /// The constructor, which registers the permission types. The website
    /// settings registry is the one the C++ registry keeps a pointer to.
    pub fn new(website_settings_registry: &mut WebsiteSettingsRegistry) -> Self {
        let mut registry = Self {
            permission_settings_info: BTreeMap::new(),
        };
        registry.init(website_settings_registry);
        registry
    }

    /// `PermissionSettingsRegistry::ResetForTesting`: clears this registry and
    /// the website settings registry, then registers again.
    pub fn reset_for_testing(&mut self, website_settings_registry: &mut WebsiteSettingsRegistry) {
        self.permission_settings_info.clear();
        website_settings_registry.reset_for_test();
        self.init(website_settings_registry);
    }

    /// `PermissionSettingsRegistry::Get`.
    pub fn get(&self, type_: ContentSettingsType) -> Option<&Rc<PermissionSettingsInfo>> {
        self.permission_settings_info.get(&type_)
    }

    /// The permission types, in the order of their types.
    pub fn iter(&self) -> impl Iterator<Item = &Rc<PermissionSettingsInfo>> {
        self.permission_settings_info.values()
    }

    /// `PermissionSettingsRegistry::Init`.
    fn init(&mut self, website_settings_registry: &mut WebsiteSettingsRegistry) {
        let delegate = Box::new(crate::geolocation_setting_delegate::GeolocationSettingDelegate);
        let initial = PermissionSetting::Geolocation(
            components_content_settings_s1::content_settings::GeolocationSetting {
                approximate: PermissionOption::Ask,
                precise: PermissionOption::Ask,
            },
        );
        self.register(
            website_settings_registry,
            ContentSettingsType::GEOLOCATION_WITH_OPTIONS,
            "geolocation-with-options",
            initial,
            SyncStatus::Unsyncable,
            &[],
            ScopingType::TopOriginOnlyScope,
            crate::website_settings::PLATFORM_ANDROID | crate::website_settings::DESKTOP,
            OriginRestriction::ExceptionsOnSecureOriginsOnly,
            delegate,
        );
    }

    /// `PermissionSettingsRegistry::Register`. Returns `None` when the website
    /// settings registry does not use the type on this platform.
    #[allow(clippy::too_many_arguments)]
    pub fn register(
        &mut self,
        website_settings_registry: &mut WebsiteSettingsRegistry,
        type_: ContentSettingsType,
        name: &str,
        initial_default_value: PermissionSetting,
        sync_status: SyncStatus,
        allowlisted_primary_schemes: &[&str],
        scoping_type: ScopingType,
        platforms: Platforms,
        origin_restriction: OriginRestriction,
        delegate: Box<dyn PermissionSettingsDelegate>,
    ) -> Option<Rc<PermissionSettingsInfo>> {
        debug_assert!(website_settings_registry.get(type_).is_none());
        let default_value = delegate.to_value(&initial_default_value);
        let website_settings_info = website_settings_registry
            .register(
                type_,
                name,
                default_value,
                sync_status,
                LossyStatus::NotLossy,
                scoping_type,
                platforms,
                IncognitoBehavior::InheritInIncognito,
            )?
            .clone();
        let info = Rc::new(PermissionSettingsInfo::new(
            website_settings_info,
            allowlisted_primary_schemes,
            origin_restriction,
            delegate,
        ));
        self.permission_settings_info
            .insert(type_, Rc::clone(&info));
        Some(info)
    }
}
