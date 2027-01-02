// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/autofill/email_verifier/email_verification_popup_view.h`.
//!
//! The header declares the interface of the popup and the static `Show()`,
//! which is defined in the views code and is not ported.

/// `autofill::EmailVerificationPopupView`: the interface for the email
/// verification permission prompt popup.
pub trait EmailVerificationPopupView {
    /// Hides and destroys the popup view.
    fn hide(&mut self);

    /// Transitions the verify button into its loading state with an active
    /// spinner and disables the cancel button.
    fn show_loading_state(&mut self);

    /// Checks if the popup overlaps with a picture-in-picture window.
    fn overlaps_with_picture_in_picture_window(&self) -> bool;

    /// Returns whether the popup has focus, i.e. whether its widget is active.
    fn is_active(&self) -> bool;
}
