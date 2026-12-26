// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/audio/audio_pref_observer.h`.

/// `ash::AudioPrefObserver`. Observers are kept in an `ObserverList`, so the
/// methods take `&self`.
pub trait AudioPrefObserver {
    /// Called when audio policy prefs changed.
    fn on_audio_policy_pref_changed(&self);

    /// Called when voice isolation prefs changed.
    fn on_voice_isolation_pref_changed(&self);
}
