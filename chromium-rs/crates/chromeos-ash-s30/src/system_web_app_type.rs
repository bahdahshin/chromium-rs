// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/system_web_apps/system_web_app_type.h`.
//!
//! The numbers are saved in the web app database, so they are kept, and the
//! numbers of deprecated apps (`TELEMETRY_DEPRECATED = 2`, `OS_URL_HANDLER =
//! 21`, `FACE_ML = 24`, `PRINT_PREVIEW_CROS = 26`) are never reused.

/// `SystemWebAppType`: the System Apps that exist.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum SystemWebAppType {
    FileManager = 1,
    Sample = 3,
    Settings = 4,
    Camera = 5,
    Terminal = 6,
    Media = 7,
    Help = 8,
    PrintManagement = 9,
    Scanning = 10,
    Diagnostics = 11,
    ConnectivityDiagnostics = 12,
    Eche = 13,
    Crosh = 14,
    Personalization = 15,
    ShortcutCustomization = 16,
    ShimlessRma = 17,
    DemoMode = 18,
    OsFeedback = 19,
    Projector = 20,
    FirmwareUpdate = 22,
    OsFlags = 23,
    VcBackground = 25,
    Boca = 27,
    Mall = 28,
    OsSanitize = 29,
    Recorder = 30,
    Graduation = 31,
}

/// `SystemWebAppType::kMaxValue`: the last value of the enum.
pub const MAX_VALUE: SystemWebAppType = SystemWebAppType::Graduation;

#[cfg(test)]
mod tests {
    use super::*;

    /// The numbers of the apps are the saved ones.
    #[test]
    fn saved_numbers_are_kept() {
        assert_eq!(SystemWebAppType::FileManager as i32, 1);
        assert_eq!(SystemWebAppType::Boca as i32, 27);
        assert_eq!(MAX_VALUE as i32, 31);
    }
}
