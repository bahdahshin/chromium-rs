// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The `browser_command.mojom.Command` enum of
//! `ui/webui/resources/js/browser_command/browser_command.mojom`. No crate
//! holds this generated type, so the enum is written here with the values of
//! the `.mojom` file. The deprecated values 15, 18 and 20 are not in it.

/// `browser_command::mojom::Command`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Command {
    UnknownCommand = 0,
    OpenSafetyCheck = 1,
    OpenSafeBrowsingEnhancedProtectionSettings = 2,
    OpenFeedbackForm = 3,
    OpenPrivacyGuide = 4,
    StartTabGroupTutorial = 5,
    OpenPasswordManager = 6,
    NoOpCommand = 7,
    OpenPerformanceSettings = 8,
    OpenNtpAndStartCustomizeChromeTutorial = 9,
    StartPasswordManagerTutorial = 10,
    StartSavedTabGroupTutorial = 11,
    OpenAiSettings = 12,
    OpenSafetyCheckFromWhatsNew = 13,
    OpenPaymentsSettings = 14,
    OpenGlic = 16,
    OpenGlicSettings = 17,
    OpenSplitView = 19,
    EnableVerticalTabs = 21,
    OpenGlicForQuizzes = 22,
}

impl Command {
    /// `Command::kMinValue`: the smallest value of the enum.
    pub const MIN_VALUE: Command = Command::UnknownCommand;
    /// `Command::kMaxValue`: the largest value of the enum.
    pub const MAX_VALUE: Command = Command::OpenGlicForQuizzes;
}
