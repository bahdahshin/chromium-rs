// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/network/text_message_suppression_state.h`.

/// `ash::PolicyTextMessageSuppressionState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PolicyTextMessageSuppressionState {
    Unset = 0,
    Allow = 1,
    Suppress = 2,
}

/// `ash::UserTextMessageSuppressionState`: text message notifications are
/// allowed, or suppressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UserTextMessageSuppressionState {
    Allow = 1,
    Suppress = 2,
}
