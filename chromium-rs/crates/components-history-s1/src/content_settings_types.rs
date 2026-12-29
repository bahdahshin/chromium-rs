// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/content_settings/core/common/content_settings_types.h`.

pub use chromium_mojom::components::content_settings::core::common::content_settings_types::ContentSettingsType;

/// `ContentSettingsTypeHash`: the hash of a content settings type is its
/// numeric value.
#[derive(Clone, Copy, Debug, Default)]
pub struct ContentSettingsTypeHash;

impl ContentSettingsTypeHash {
    /// `operator()`.
    pub fn hash(&self, content_settings_type: ContentSettingsType) -> usize {
        content_settings_type as usize
    }
}
