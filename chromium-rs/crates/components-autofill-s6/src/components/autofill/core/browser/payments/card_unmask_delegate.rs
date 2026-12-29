// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/card_unmask_delegate.h`
//! and `.cc`.

/// `CardUnmaskDelegate::UserProvidedUnmaskDetails`: what the user entered in the
/// card unmask prompt. Strings are UTF-16, as in the C++.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UserProvidedUnmaskDetails {
    /// User input data.
    pub cvc: Vec<u16>,
    /// Two digit month.
    pub exp_month: Vec<u16>,
    /// Four digit year.
    pub exp_year: Vec<u16>,
    /// User is opting-in for FIDO Authentication for future card unmasking.
    pub enable_fido_auth: bool,
    /// If the FIDO auth checkbox was visible to the user.
    pub was_checkbox_visible: bool,
}

/// `CardUnmaskDelegate`: receives the result of the card unmask prompt.
pub trait CardUnmaskDelegate {
    /// Called when the user has attempted a verification. Prompt is still open
    /// at this point.
    fn on_unmask_prompt_accepted(&mut self, details: &UserProvidedUnmaskDetails);

    /// Called when the unmask prompt is cancelled. This specifically refers to
    /// the flow being aborted, and is not invoked when the prompt is closed after
    /// card unmask flow is finished successfully.
    fn on_unmask_prompt_cancelled(&mut self);

    /// Returns whether or not the user, while on the CVC prompt, should be
    /// offered to switch to FIDO authentication for card unmasking. This is
    /// always false on Desktop, where FIDO authentication is offered as a
    /// separate prompt after the CVC prompt. On Android it is offered through a
    /// checkbox on the CVC prompt. This feature does not yet exist on iOS.
    fn should_offer_fido_auth(&self) -> bool;
}
