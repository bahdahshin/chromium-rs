// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_manager_settings_service.h`.
//!
//! The class is an interface. The implementation is elsewhere, so this is a
//! trait that the caller implements.

use super::password_manager_setting::PasswordManagerSetting;
use components_feature_engagement_s1::keyed_service::KeyedService;

/// `PasswordManagerSettingsService`: reads the password manager settings for a
/// profile.
pub trait PasswordManagerSettingsService: KeyedService {
    /// `IsSettingEnabled(setting)`: whether `setting` is enabled. It reads the
    /// right preference on Android, which depends on the unified password
    /// manager status.
    fn is_setting_enabled(&self, setting: PasswordManagerSetting) -> bool;

    /// `RequestSettingsFromBackend()`: asks the backend for the password
    /// settings, asynchronously.
    fn request_settings_from_backend(&mut self);

    /// `TurnOffAutoSignIn()`: sets the auto sign-in setting to off. The
    /// auto sign-in first run dialog uses this.
    fn turn_off_auto_sign_in(&mut self);
}
