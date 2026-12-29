// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/media_session/public/cpp/features.{h,cc}`.

use chromium_base::feature::Feature;

/// `media_session::features::kMediaSessionService`: enabled everywhere except
/// Android.
pub const MEDIA_SESSION_SERVICE: Feature = Feature {
    name: "MediaSessionService",
    enabled_by_default: !cfg!(target_os = "android"),
};

/// `media_session::features::kAudioFocusEnforcement`: enabled on ChromeOS only.
pub const AUDIO_FOCUS_ENFORCEMENT: Feature = Feature {
    name: "AudioFocusEnforcement",
    enabled_by_default: false,
};

/// `media_session::features::kAudioFocusSessionGrouping`: enabled on ChromeOS
/// only.
pub const AUDIO_FOCUS_SESSION_GROUPING: Feature = Feature {
    name: "AudioFocusSessionGrouping",
    enabled_by_default: false,
};
