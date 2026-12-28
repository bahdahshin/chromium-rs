// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/content_settings/core/browser/user_modifiable_provider.h`
//! and `.cc`.

use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_base::value::Value;
use chromium_mojom::components::content_settings::core::common::content_settings::ContentSetting;
use chromium_mojom::components::content_settings::core::common::content_settings_types::ContentSettingsType;
use components_content_settings_s1::content_settings_pattern::ContentSettingsPattern;
use content_settings_core_browser_2::provider::ProviderInterface;
use url_parse_s1::GURL;

/// `content_settings::UserModifiableProvider`: a provider whose settings the
/// user can change. The C++ class derives from `ObservableProvider`, so the
/// setting functions of the provider are the supertrait's
/// [`ProviderInterface::set_website_setting`].
pub trait UserModifiableProvider:
    ProviderInterface<Pattern = ContentSettingsPattern, ContentType = ContentSettingsType>
{
    /// `UpdateLastUsedTime`: records the time that the setting for the URLs
    /// was last used. Returns whether a setting was updated.
    fn update_last_used_time(
        &mut self,
        primary_url: &GURL,
        secondary_url: &GURL,
        content_type: ContentSettingsType,
        time: Time,
    ) -> bool;

    /// `UpdateLastVisitTime`: records the last visit time of the patterns.
    /// Returns whether a setting was updated.
    fn update_last_visit_time(
        &mut self,
        primary_pattern: &ContentSettingsPattern,
        secondary_pattern: &ContentSettingsPattern,
        content_type: ContentSettingsType,
    ) -> bool;

    /// `SetAutorevocationBypassedByUser`: the user keeps the setting, so it is
    /// not revoked automatically. Returns whether a setting was updated.
    fn set_autorevocation_bypassed_by_user(
        &mut self,
        primary_pattern: &ContentSettingsPattern,
        secondary_pattern: &ContentSettingsPattern,
        content_type: ContentSettingsType,
    ) -> bool;

    /// `RenewContentSetting`: renews the setting for the URLs, if it matches
    /// `setting_to_match`. Returns the time until the setting expires, if any.
    fn renew_content_setting(
        &mut self,
        primary_url: &GURL,
        secondary_url: &GURL,
        content_type: ContentSettingsType,
        setting_to_match: Option<ContentSetting>,
    ) -> Option<TimeDelta>;

    /// `SetClockForTesting`: uses `clock` for the times, or the system clock
    /// when it is `None`.
    fn set_clock_for_testing(&mut self, clock: Option<&dyn Clock>);

    /// `ExpireWebsiteSetting`: sets the setting to a null value, which removes
    /// it from the provider.
    fn expire_website_setting(
        &mut self,
        primary_pattern: &ContentSettingsPattern,
        secondary_pattern: &ContentSettingsPattern,
        content_settings_type: ContentSettingsType,
    ) where
        Self::Constraints: Default,
    {
        self.set_website_setting(
            primary_pattern,
            secondary_pattern,
            content_settings_type,
            &Value::Null,
            &Self::Constraints::default(),
        );
    }

    /// `EnsureUpdatedSettings`: runs `callback` once the settings are updated.
    /// The default implementation has nothing to wait for, so it runs the
    /// callback at once.
    fn ensure_updated_settings(&mut self, callback: Box<dyn FnOnce()>) {
        callback();
    }
}
