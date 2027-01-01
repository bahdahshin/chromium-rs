// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Reasons not to discard a page (`performance_manager::policies::CannotDiscardReason`).

/// List of reasons not to discard a page. These values are persisted to logs.
/// Entries should not be renumbered and numeric values should never be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum CannotDiscardReason {
    NotATab = 0,
    AlreadyDiscarded = 1,
    DiscardAttempted = 2,
    NoMainFrame = 3,
    Visible = 4,
    Audible = 5,
    RecentlyAudible = 6,
    RecentlyVisible = 7,
    PictureInPicture = 8,
    Pdf = 9,
    NotWebOrInternal = 10,
    InvalidUrl = 11,
    OptedOut = 12,
    NotificationsEnabled = 13,
    ExtensionProtected = 14,
    CapturingVideo = 15,
    CapturingAudio = 16,
    BeingMirrored = 17,
    CapturingWindow = 18,
    CapturingDisplay = 19,
    ConnectedToBluetooth = 20,
    ConnectedToUsb = 21,
    ActiveTab = 22,
    PinnedTab = 23,
    DevToolsOpen = 24,
    BackgroundActivity = 25,
    FormInteractions = 26,
    UserEdits = 27,
    GlicShared = 28,
    WebApp = 29,
}

impl CannotDiscardReason {
    /// `kMaxValue`.
    pub const MAX_VALUE: CannotDiscardReason = CannotDiscardReason::WebApp;
}

/// `CannotDiscardReasonToString`. Returns the text of each reason.
pub fn cannot_discard_reason_to_string(reason: CannotDiscardReason) -> &'static str {
    match reason {
        CannotDiscardReason::NotATab => "The Page is not a tab",
        CannotDiscardReason::AlreadyDiscarded => "Tab is already discarded",
        CannotDiscardReason::DiscardAttempted => "Tab discarding has already been attempted",
        CannotDiscardReason::NoMainFrame => "Tab doesn't have a main frame",
        CannotDiscardReason::Visible => "Tab is currently visible",
        CannotDiscardReason::Audible => "Tab is playing audio",
        CannotDiscardReason::RecentlyAudible => "Tab has recently played audio",
        CannotDiscardReason::RecentlyVisible => "Tab is recently visible",
        CannotDiscardReason::PictureInPicture => "Tab is displaying content in picture-in-picture",
        CannotDiscardReason::Pdf => "Tab is hosting a PDF",
        CannotDiscardReason::NotWebOrInternal => "URL scheme is not http, https, chrome or data",
        CannotDiscardReason::InvalidUrl => "URL is invalid",
        CannotDiscardReason::OptedOut => "Tab was opted out via a setting or enterprise policy",
        CannotDiscardReason::NotificationsEnabled => "Notification permission is granted",
        CannotDiscardReason::ExtensionProtected => "Tab is protected by an extension",
        CannotDiscardReason::CapturingVideo => "Tab is capturing video",
        CannotDiscardReason::CapturingAudio => "Tab is capturing audio",
        CannotDiscardReason::BeingMirrored => "Tab is currently being mirrored (casting, etc)",
        CannotDiscardReason::CapturingWindow => "Tab is currently capturing a window",
        CannotDiscardReason::CapturingDisplay => "Tab is currently capturing a display",
        CannotDiscardReason::ConnectedToBluetooth => {
            "Tab is currently connected to a bluetooth device"
        }
        CannotDiscardReason::ConnectedToUsb => "Tab is currently connected to a USB device",
        CannotDiscardReason::ActiveTab => "Tab is currently active",
        CannotDiscardReason::PinnedTab => "Tab was pinned",
        CannotDiscardReason::DevToolsOpen => "Tab is currently using DevTools",
        CannotDiscardReason::BackgroundActivity => {
            "Tab is updating favicon or title in the background"
        }
        CannotDiscardReason::FormInteractions => "Tab has form interactions",
        CannotDiscardReason::UserEdits => "The user has edited the tab's content",
        CannotDiscardReason::GlicShared => "Tab is currently shared with Gemini",
        CannotDiscardReason::WebApp => "Tab is a web application",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_the_cpp_enum() {
        assert_eq!(CannotDiscardReason::NotATab as u8, 0);
        assert_eq!(CannotDiscardReason::Visible as u8, 4);
        assert_eq!(CannotDiscardReason::ConnectedToUsb as u8, 21);
        assert_eq!(CannotDiscardReason::MAX_VALUE as u8, 29);
    }

    #[test]
    fn strings_are_the_cpp_strings() {
        assert_eq!(
            cannot_discard_reason_to_string(CannotDiscardReason::NotATab),
            "The Page is not a tab"
        );
        assert_eq!(
            cannot_discard_reason_to_string(CannotDiscardReason::Pdf),
            "Tab is hosting a PDF"
        );
        assert_eq!(
            cannot_discard_reason_to_string(CannotDiscardReason::UserEdits),
            "The user has edited the tab's content"
        );
        assert_eq!(
            cannot_discard_reason_to_string(CannotDiscardReason::WebApp),
            "Tab is a web application"
        );
    }
}
