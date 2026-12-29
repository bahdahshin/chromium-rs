// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/growth/campaigns_constants.h`.

/// `growth::CampaignEvent`: the events that a Growth campaign supports.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CampaignEvent {
    Impression = 0,
    /// Dismissed explicitly by the user, for example by a click on a button.
    Dismissed,
    AppOpened,
    Event,
    GroupImpression,
    GroupDismissed,
}

/// The event that is triggered when the mouse hovers over the hotseat.
pub const GROWTH_CAMPAIGNS_EVENT_HOTSEAT_HOVER: &str = "hotseat_hover";

/// The event that is triggered when the session is unlocked.
pub const GROWTH_CAMPAIGNS_EVENT_SESSION_UNLOCK: &str = "session_unlock";

/// The event that is triggered when the game window is opened.
pub const GROWTH_CAMPAIGNS_EVENT_GAME_WINDOW_OPENED: &str = "GameWindowOpened";
