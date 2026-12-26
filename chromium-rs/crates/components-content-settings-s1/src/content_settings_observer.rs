// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/content_settings/core/browser/content_settings_observer.h`
//! and `content_settings_observer.cc`.

use chromium_mojom::components::content_settings::core::common::content_settings_types::ContentSettingsType;

use crate::content_settings_pattern::ContentSettingsPattern;
use crate::content_settings_type_set::ContentSettingsTypeSet;

/// Receives the changes of content settings. The `ContentSettingsTypeSet`
/// method is the one to implement. The `ContentSettingsType` method is
/// deprecated, and it is what the default of the other method calls.
pub trait Observer {
    /// Called when the settings of the types in `content_type_set` change for
    /// the patterns. By default, calls the deprecated method with the type.
    fn on_content_setting_changed(
        &mut self,
        primary_pattern: &ContentSettingsPattern,
        secondary_pattern: &ContentSettingsPattern,
        content_type_set: ContentSettingsTypeSet,
    ) {
        self.on_content_setting_changed_for_type(
            primary_pattern,
            secondary_pattern,
            content_type_set.get_type_or_default(),
        );
    }

    /// Deprecated. Use `on_content_setting_changed` instead.
    /// Open item (crbug.com/40196354): Migrate remaining clients and remove this method.
    fn on_content_setting_changed_for_type(
        &mut self,
        _primary_pattern: &ContentSettingsPattern,
        _secondary_pattern: &ContentSettingsPattern,
        _content_type: ContentSettingsType,
    ) {
    }
}
