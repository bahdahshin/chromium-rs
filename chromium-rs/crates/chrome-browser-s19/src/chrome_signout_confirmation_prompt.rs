// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/signin/chrome_signout_confirmation_prompt.h` and
//! `.cc`.

use crate::uma;

/// `ChromeSignoutConfirmationChoice`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ChromeSignoutConfirmationChoice {
    CancelSignout = 0,
    Signout = 1,
    CancelSignoutAndReauth = 2,
}

impl ChromeSignoutConfirmationChoice {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::CancelSignoutAndReauth;
}

/// `AccountExtensionsSignoutChoice`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum AccountExtensionsSignoutChoice {
    CancelSignout = 0,
    SignoutAccountExtensionsKept = 1,
    SignoutAccountExtensionsUninstalled = 2,
}

impl AccountExtensionsSignoutChoice {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::SignoutAccountExtensionsUninstalled;
}

/// `SignoutConfirmationCallback`: called with the choice and whether the
/// user chose to keep the account extensions.
pub type SignoutConfirmationCallback = Box<dyn FnOnce(ChromeSignoutConfirmationChoice, bool)>;

/// `ChromeSignoutConfirmationPromptVariant`. Each variant is recorded under
/// its own histogram.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChromeSignoutConfirmationPromptVariant {
    /// The user does not have unsynced data.
    NoUnsyncedData,
    /// The user has unsynced data, and can cancel the signout or proceed.
    UnsyncedData,
    /// The user has unsynced data, and can reauthenticate or proceed.
    UnsyncedDataWithReauthButton,
    /// The user is supervised and parental controls apply to their profile.
    ProfileWithParentalControls,
    /// The user has more bookmarks than the account storage limit.
    TooManyBookmarks,
}

/// `RecordChromeSignoutConfirmationPromptMetrics`.
pub fn record_chrome_signout_confirmation_prompt_metrics(
    variant: ChromeSignoutConfirmationPromptVariant,
    choice: ChromeSignoutConfirmationChoice,
) {
    const BASE_NAME: &str = "Signin.ChromeSignoutConfirmationPrompt.";
    let variant_name = match variant {
        ChromeSignoutConfirmationPromptVariant::NoUnsyncedData => "NoUnsynced",
        ChromeSignoutConfirmationPromptVariant::UnsyncedData => "Unsynced",
        ChromeSignoutConfirmationPromptVariant::UnsyncedDataWithReauthButton => "UnsyncedReauth",
        ChromeSignoutConfirmationPromptVariant::ProfileWithParentalControls => "SupervisedProfile",
        ChromeSignoutConfirmationPromptVariant::TooManyBookmarks => "TooManyBookmarks",
    };
    uma::record(
        &format!("{BASE_NAME}{variant_name}"),
        i64::from(choice as i32),
    );
}

/// `RecordAccountExtensionsSignoutChoice`.
pub fn record_account_extensions_signout_choice(
    choice: ChromeSignoutConfirmationChoice,
    account_extensions_kept: bool,
) {
    let extension_choice = match choice {
        ChromeSignoutConfirmationChoice::CancelSignout
        | ChromeSignoutConfirmationChoice::CancelSignoutAndReauth => {
            AccountExtensionsSignoutChoice::CancelSignout
        }
        ChromeSignoutConfirmationChoice::Signout => {
            if account_extensions_kept {
                AccountExtensionsSignoutChoice::SignoutAccountExtensionsKept
            } else {
                AccountExtensionsSignoutChoice::SignoutAccountExtensionsUninstalled
            }
        }
    };
    uma::record(
        "Signin.Extensions.AccountExtensionsSignoutChoice",
        i64::from(extension_choice as i32),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_histograms_use_the_variant_name() {
        record_chrome_signout_confirmation_prompt_metrics(
            ChromeSignoutConfirmationPromptVariant::TooManyBookmarks,
            ChromeSignoutConfirmationChoice::Signout,
        );
        assert_eq!(
            uma::histograms().count("Signin.ChromeSignoutConfirmationPrompt.TooManyBookmarks", 1),
            1
        );
    }

    #[test]
    fn cancel_with_reauth_records_cancel() {
        record_account_extensions_signout_choice(
            ChromeSignoutConfirmationChoice::CancelSignoutAndReauth,
            true,
        );
        assert!(uma::histograms()
            .samples("Signin.Extensions.AccountExtensionsSignoutChoice")
            .contains(&0));
    }
}
