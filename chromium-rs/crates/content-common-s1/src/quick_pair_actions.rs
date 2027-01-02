// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/quick_pair/ui/actions.h` and `.cc`.

use std::fmt;

/// `DiscoveryAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiscoveryAction {
    PairToDevice = 0,
    DismissedByUser = 1,
    DismissedByOs = 2,
    LearnMore = 3,
    DismissedByTimeout = 4,
}

/// `AssociateAccountAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssociateAccountAction {
    AssociateAccount = 0,
    LearnMore = 1,
    DismissedByUser = 2,
    DismissedByOs = 3,
    DismissedByTimeout = 4,
}

/// `CompanionAppAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompanionAppAction {
    DownloadAndLaunchApp = 0,
    LaunchApp = 1,
    DismissedByUser = 2,
    Dismissed = 3,
}

/// `PairingFailedAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PairingFailedAction {
    NavigateToSettings = 0,
    DismissedByUser = 1,
    Dismissed = 2,
}

impl fmt::Display for DiscoveryAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            DiscoveryAction::PairToDevice => "[Pair to device]",
            DiscoveryAction::DismissedByUser => "[Dismissed by user]",
            DiscoveryAction::DismissedByOs => "[Dismissed by OS]",
            DiscoveryAction::LearnMore => "[Learn more]",
            DiscoveryAction::DismissedByTimeout => "[Dismissed by timeout]",
        };
        f.write_str(text)
    }
}

impl fmt::Display for AssociateAccountAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            AssociateAccountAction::AssociateAccount => "[Associate account]",
            AssociateAccountAction::LearnMore => "[Learn more]",
            AssociateAccountAction::DismissedByUser => "[Dismissed by user]",
            AssociateAccountAction::DismissedByOs => "[Dismissed by OS]",
            AssociateAccountAction::DismissedByTimeout => "[Dismissed by timeout]",
        };
        f.write_str(text)
    }
}

impl fmt::Display for CompanionAppAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            CompanionAppAction::DownloadAndLaunchApp => "[Download and launch app]",
            CompanionAppAction::LaunchApp => "[Launch app]",
            CompanionAppAction::DismissedByUser => "[Dismissed by user]",
            CompanionAppAction::Dismissed => "[Dismissed]",
        };
        f.write_str(text)
    }
}

impl fmt::Display for PairingFailedAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            PairingFailedAction::NavigateToSettings => "[Navigate to settings]",
            PairingFailedAction::DismissedByUser => "[Dismissed by user]",
            PairingFailedAction::Dismissed => "[Dismissed]",
        };
        f.write_str(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displays_each_action() {
        assert_eq!(
            DiscoveryAction::DismissedByTimeout.to_string(),
            "[Dismissed by timeout]"
        );
        assert_eq!(
            AssociateAccountAction::AssociateAccount.to_string(),
            "[Associate account]"
        );
        assert_eq!(
            CompanionAppAction::DownloadAndLaunchApp.to_string(),
            "[Download and launch app]"
        );
        assert_eq!(
            PairingFailedAction::NavigateToSettings.to_string(),
            "[Navigate to settings]"
        );
        assert_eq!(PairingFailedAction::Dismissed.to_string(), "[Dismissed]");
    }
}
