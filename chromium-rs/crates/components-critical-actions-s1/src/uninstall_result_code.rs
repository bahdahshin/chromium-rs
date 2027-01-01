// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/webapps/browser/uninstall_result_code.h` and `.cc`.

use std::fmt;

/// `webapps::UninstallResultCode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UninstallResultCode {
    /// The app was uninstalled since there is no other install source or URL.
    AppRemoved,
    NoAppToUninstall,
    Cancelled,
    Error,
    Shutdown,
    /// The specified install source was removed, but others remain, so the app
    /// was not uninstalled.
    InstallSourceRemoved,
    /// The specified install URL was removed, but others remain, so the app was
    /// not uninstalled.
    InstallUrlRemoved,
}

/// `webapps::UninstallSucceeded`.
pub fn uninstall_succeeded(code: UninstallResultCode) -> bool {
    match code {
        UninstallResultCode::AppRemoved
        | UninstallResultCode::InstallSourceRemoved
        | UninstallResultCode::InstallUrlRemoved
        | UninstallResultCode::NoAppToUninstall => true,
        UninstallResultCode::Cancelled
        | UninstallResultCode::Error
        | UninstallResultCode::Shutdown => false,
    }
}

impl fmt::Display for UninstallResultCode {
    /// `operator<<(std::ostream&, UninstallResultCode)`: the C++ enum name.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            UninstallResultCode::AppRemoved => "kAppRemoved",
            UninstallResultCode::NoAppToUninstall => "kNoAppToUninstall",
            UninstallResultCode::Cancelled => "kCancelled",
            UninstallResultCode::Error => "kError",
            UninstallResultCode::Shutdown => "kShutdown",
            UninstallResultCode::InstallSourceRemoved => "kInstallSourceRemoved",
            UninstallResultCode::InstallUrlRemoved => "kInstallUrlRemoved",
        };
        f.write_str(name)
    }
}
