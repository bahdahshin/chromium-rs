// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/browser/uninstall_reason.h`: why an extension was
//! uninstalled, and where the uninstall came from. The values are the C++
//! enumerator values, counted from 0.

/// `UninstallReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum UninstallReason {
    /// Used for testing code only.
    ForTesting = 0,
    /// User performed some UI gesture.
    UserInitiated = 1,
    /// Extension disabled due to error.
    ExtensionDisabled = 2,
    StorageThresholdExceeded = 3,
    InstallCanceled = 4,
    ManagementApi = 5,
    Sync = 6,
    OrphanedTheme = 7,
    OrphanedEphemeralExtension = 8,
    // The entries below imply bypassing checking user has permission to
    // uninstall the corresponding extension id.
    OrphanedExternalExtension = 9,
    OrphanedSharedModule = 10,
    /// Internal extensions (see usages).
    InternalManagement = 11,
    Reinstall = 12,
    ComponentRemoved = 13,
    /// Migrated to component extensions.
    Migrated = 14,
    ChromeWebstore = 15,
    /// Web app that was uninstalled via ARC.
    Arc = 16,
    /// Should always be the last value.
    Max = 17,
}

/// `UninstallSource`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum UninstallSource {
    ForTesting = 0,
    ToolbarContextMenu = 1,
    PermissionsIncrease = 2,
    StorageThresholdExceeded = 3,
    AppList = 4,
    AppInfoDialog = 5,
    ChromeAppsPage = 6,
    ChromeExtensionsPage = 7,
    Extension = 8,
    ChromeWebstore = 9,
    HostedAppMenu = 10,
}

/// `NUM_UNINSTALL_SOURCES`: the number of uninstall sources.
pub const NUM_UNINSTALL_SOURCES: usize = UninstallSource::HostedAppMenu as usize + 1;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_count_from_zero_in_cpp_order() {
        assert_eq!(UninstallReason::ForTesting as u8, 0);
        assert_eq!(UninstallReason::UserInitiated as u8, 1);
        assert_eq!(UninstallReason::OrphanedExternalExtension as u8, 9);
        assert_eq!(UninstallReason::InternalManagement as u8, 11);
        assert_eq!(UninstallReason::Arc as u8, 16);
        assert_eq!(UninstallReason::Max as u8, 17);
        assert_eq!(UninstallSource::ForTesting as u8, 0);
        assert_eq!(UninstallSource::ToolbarContextMenu as u8, 1);
        assert_eq!(UninstallSource::ChromeExtensionsPage as u8, 7);
        assert_eq!(UninstallSource::HostedAppMenu as u8, 10);
    }

    #[test]
    fn source_count_matches_the_last_source() {
        assert_eq!(NUM_UNINSTALL_SOURCES, 11);
    }
}
