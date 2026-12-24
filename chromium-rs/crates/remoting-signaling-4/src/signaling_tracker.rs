// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Interface for tracking signaling activity, for telemetry and debugging.

/// Receives a call whenever signaling activity is detected. For an active
/// signaling channel, this should be called at least once per minute.
pub trait SignalingTracker {
    fn on_signaling_active(&mut self);
}
