// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chromeos/ash/experiences/arc/metrics/arc_metrics_constants.h`.

use chromium_base::time::TimeDelta;

/// Default period for collecting VM memory PSI metrics.
pub const VM_MEMORY_PSI_PERIOD: TimeDelta = TimeDelta::from_secs(10);

/// Native bridge types for UMA recording (Arc.NativeBridge). These values are
/// persisted to logs, and should therefore never be renumbered nor reused.
/// Should be synced with ArcNativeBridgeType in tools/metrics/histograms/enums.xml.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum NativeBridgeType {
    /// Native bridge value has not been received from the container yet.
    Unknown = 0,
    /// Native bridge is not used.
    None = 1,
    /// Using houdini translator.
    Houdini = 2,
    /// Using ndk-translation translator.
    NdkTranslation = 3,
}

impl NativeBridgeType {
    /// `kMaxValue`, the last value.
    pub const MAX_VALUE: Self = Self::NdkTranslation;
}

/// Defines ARC App user interaction types to track how users use ARC apps.
/// These enums are used to define the buckets for an enumerated UMA histogram
/// and need to be synced with the ArcUserInteraction enum in
/// tools/metrics/histograms/metadata/arc/enums.xml.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum UserInteractionType {
    /// Default to not user-initiated. Can be used temporarily for a new action
    /// path or to denote an action that was not directly user-initiated.
    NotUserInitiated = 0,
    /// User started an app from the launcher.
    AppStartedFromLauncher = 1,
    /// User started an app from a context menu click in the launcher.
    AppStartedFromLauncherContextMenu = 2,
    /// User started an app from a launcher search result.
    AppStartedFromLauncherSearch = 3,
    /// User started an app from a a context menu click on a search result.
    AppStartedFromLauncherSearchContextMenu = 4,
    /// User started a suggested app in the launcher.
    AppStartedFromLauncherSuggestedApp = 5,
    /// User started a suggested app using the context menu in the launcher.
    AppStartedFromLauncherSuggestedAppContextMenu = 6,
    /// User started an app from the shelf.
    AppStartedFromShelf = 7,
    /// User started an app from the shelf using the context menu.
    AppStartedFromShelfContextMenu = 8,
    /// User started an app from settings.
    AppStartedFromSettings = 9,
    /// User interacted with an ARC++ notification. Dismissal of notifications
    /// such as closing and swiping out are not being considered.
    NotificationInteraction = 10,
    /// User interacted with the content window.
    AppContentWindowInteraction = 11,
    /// User started an app from chrome.arcAppsPrivate.launchApp.
    AppStartedFromExtensionApi = 12,
    /// User started note-taking app from stylus tools.
    AppStartedFromStylusTools = 13,
    /// User started an app by opening files in the file manager.
    AppStartedFromFileManager = 14,
    /// User started an app by left-clicking on links in the browser.
    AppStartedFromLink = 15,
    /// User started an app from context menu by right-clicking on links in the
    /// browser.
    AppStartedFromLinkContextMenu = 16,
    /// User started an app from Smart Text Selection context menu.
    AppStartedFromSmartTextSelectionContextMenu = 17,
    /// User started an app from the Kiosk Next Home app.
    AppStartedFromKioskNextHome = 18,
    /// User interacted with an app using a gamepad.
    GamepadInteraction = 19,
    /// User started an app from entering URL in the Omnibox in the browser.
    AppStartedFromOmnibox = 20,
    /// User started an app from Chrome OS sharesheet.
    AppStartedFromSharesheet = 21,
    /// User started an app from Chrome OS full restore.
    AppStartedFromFullRestore = 22,
    /// User started an app from another app.
    AppStartedFromOtherApp = 23,
    /// User started the app by interacting with the App Install Service
    /// installer.
    AppStartedFromInstaller = 24,
}

impl UserInteractionType {
    /// `kMaxValue`, the last value.
    pub const MAX_VALUE: Self = Self::AppStartedFromInstaller;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interval_and_max_values() {
        assert_eq!(VM_MEMORY_PSI_PERIOD, TimeDelta::from_secs(10));
        assert_eq!(NativeBridgeType::MAX_VALUE as i32, 3);
        assert_eq!(UserInteractionType::MAX_VALUE as i32, 24);
    }
}
