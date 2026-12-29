// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/content_settings/core/browser/content_settings_type_set.h`.

use chromium_mojom::components::content_settings::core::common::content_settings_types::ContentSettingsType;

/// This class either contains a single type or represents all types. It
/// enforces correct type handling of content_setting Observers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContentSettingsTypeSet {
    type_: ContentSettingsType,
}

impl ContentSettingsTypeSet {
    /// Returns a set that holds only `type_`.
    pub fn new(type_: ContentSettingsType) -> Self {
        ContentSettingsTypeSet { type_ }
    }

    /// Returns the set that represents all content settings types.
    pub fn all_types() -> Self {
        ContentSettingsTypeSet::new(ContentSettingsType::DEFAULT)
    }

    /// Returns true if `type_` is in this set.
    pub fn contains(&self, type_: ContentSettingsType) -> bool {
        self.contains_all_types() || type_ == self.type_
    }

    /// Returns true if this set represents all content settings types.
    pub fn contains_all_types(&self) -> bool {
        self.type_ == ContentSettingsType::DEFAULT
    }

    /// Returns the type in this set. Can only be called if
    /// `contains_all_types` is false.
    pub fn get_type(&self) -> ContentSettingsType {
        debug_assert!(!self.contains_all_types());
        self.type_
    }

    /// Returns the content settings type or DEFAULT if this set contains all
    /// types. Avoid usage if possible.
    pub fn get_type_or_default(&self) -> ContentSettingsType {
        self.type_
    }
}
