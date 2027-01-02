// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the data of `chrome/browser/lookalikes/safety_tip_ui.h`.
//!
//! [`SafetyTipInteraction`] is ported with its values. They are persisted to
//! logs, so they must not be renumbered or reused. `ShowSafetyTipDialog` is the
//! trait [`SafetyTipDialogUi`], because its body is in the platform UI.

use components_download_s2::security_state::SafetyTipStatus;
use url_s2::gurl::GURL;

/// `SafetyTipInteraction`: the user interactions with a Safety Tip dialog.
///
/// Keep in sync with `SafetyTipInteraction` in enums.xml.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SafetyTipInteraction {
    /// The user dismissed the safety tip. A histogram is recorded once with
    /// this value, and again with a more specific way of dismissing it.
    Dismiss = 0,
    /// The user followed the call to action to leave the site.
    LeaveSite = 1,
    NoAction = 2,
    /// The values below record specific ways that the user dismissed the tip.
    DismissWithEsc = 3,
    DismissWithClose = 4,
    DismissWithIgnore = 5,
    /// The user clicked the 'learn more' button.
    LearnMore = 6,
    /// No safety tip was shown to the user.
    NotShown = 7,
    /// The user did not interact with the UI directly, but the bubble closed.
    CloseTab = 8,
    SwitchTab = 9,
    /// Deprecated in favor of `ChangePrimaryPage`.
    StartNewNavigation = 10,
    ChangePrimaryPage = 11,
}

impl SafetyTipInteraction {
    /// `kMaxValue`.
    pub const MAX_VALUE: SafetyTipInteraction = SafetyTipInteraction::ChangePrimaryPage;

    /// The numeric value that is logged.
    pub fn value(self) -> i32 {
        self as i32
    }
}

/// `ShowSafetyTipDialog`: shows the Safety Tip UI for `web_contents`, unless it
/// is already showing. The dialog is implemented by the platform UI, which the
/// caller supplies.
pub trait SafetyTipDialogUi {
    /// `content::WebContents`.
    type WebContents: ?Sized;

    /// `ShowSafetyTipDialog`. `suggested_url` is the URL that the browser thinks
    /// the user may have wanted to navigate to, if any. `close_callback` runs
    /// when the dialog closes, with the interaction that closed it.
    fn show_safety_tip_dialog(
        &self,
        web_contents: &Self::WebContents,
        status: SafetyTipStatus,
        suggested_url: &GURL,
        close_callback: Box<dyn FnOnce(SafetyTipInteraction)>,
    );
}
