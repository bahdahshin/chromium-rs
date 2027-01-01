// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/web_applications/scheduler/navigate_and_trigger_install_dialog_result.{h,cc}`.

use std::fmt;

/// The result of the command that navigates and triggers the install dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavigateAndTriggerInstallDialogResult {
    /// The command failed, e.g. due to navigation error or the site not being
    /// installable.
    Failure,
    /// The web app was already installed.
    AlreadyInstalled,
    /// The install dialog was successfully shown to the user.
    DialogShown,
    /// The system was shut down before the command could complete.
    Shutdown,
}

impl fmt::Display for NavigateAndTriggerInstallDialogResult {
    /// `operator<<`: writes the name of the entry, such as `kFailure`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            NavigateAndTriggerInstallDialogResult::Failure => "kFailure",
            NavigateAndTriggerInstallDialogResult::AlreadyInstalled => "kAlreadyInstalled",
            NavigateAndTriggerInstallDialogResult::DialogShown => "kDialogShown",
            NavigateAndTriggerInstallDialogResult::Shutdown => "kShutdown",
        };
        f.write_str(name)
    }
}

/// `NavigateAndTriggerInstallDialogCommandCallback`. The navigation always
/// succeeds. The result says whether the install dialog could be triggered.
pub type NavigateAndTriggerInstallDialogCommandCallback =
    Box<dyn FnOnce(NavigateAndTriggerInstallDialogResult)>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_writes_the_entry_name() {
        assert_eq!(
            "kFailure",
            NavigateAndTriggerInstallDialogResult::Failure.to_string()
        );
        assert_eq!(
            "kAlreadyInstalled",
            NavigateAndTriggerInstallDialogResult::AlreadyInstalled.to_string()
        );
        assert_eq!(
            "kDialogShown",
            NavigateAndTriggerInstallDialogResult::DialogShown.to_string()
        );
        assert_eq!(
            "kShutdown",
            NavigateAndTriggerInstallDialogResult::Shutdown.to_string()
        );
    }
}
