// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/search_engines/choice_made_location.h`.

/// `search_engines::ChoiceMadeLocation`. The values are persisted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ChoiceMadeLocation {
    /// Some unspecified source, not matching some requirements that the full
    /// search engine choice surfaces are compatible with. Might be used for
    /// example when automatically changing default search engine via an
    /// extension, or some enterprise policy.
    Other = 0,
    /// `chrome://settings/search`.
    SearchSettings = 1,
    /// `chrome://settings/searchEngines`. Also used for the settings pages on
    /// mobile.
    SearchEngineSettings = 2,
    /// The search engine choice dialog for existing users or the profile
    /// picker for new users.
    ChoiceScreen = 3,
    /// Programmatic import of a search engine choice selected at the device
    /// level (e.g., Android Play API). Behaves mostly like `ChoiceScreen` for
    /// initial recording, but allows repeated signals from the OS to be dropped
    /// silently without triggering assertion failures or creating duplicate
    /// records.
    DeviceChoiceImport = 4,
    /// `chrome://settings/search` "More search engines" dialog.
    SearchSettingsMoreEngines = 5,
}

impl ChoiceMadeLocation {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::SearchSettingsMoreEngines;
}
