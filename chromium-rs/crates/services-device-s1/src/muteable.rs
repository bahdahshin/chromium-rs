// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/audio/muteable.h`.

/// `audio::Muteable`: a member of a group whose outbound audio can be muted.
pub trait Muteable {
    /// Starts muting the outbound audio signal of this group member. The audio
    /// sent to snoopers stays the original, unmuted audio. Starting and
    /// stopping need not be paired: redundant calls are ignored.
    fn start_muting(&self);

    /// Stops muting the outbound audio signal of this group member.
    fn stop_muting(&self);
}
