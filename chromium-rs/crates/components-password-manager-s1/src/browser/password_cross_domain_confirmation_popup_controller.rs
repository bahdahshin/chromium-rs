// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of
//! `components/password_manager/core/browser/password_cross_domain_confirmation_popup_controller.h`.
//!
//! The C++ class has no methods besides its virtual destructor, so it is an
//! empty trait. The enum is the result of the user interaction, for metrics.

/// The result of user interaction with the cross-domain confirmation bubble.
/// The values are persisted to logs and must not be renumbered or reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CrossDomainPasswordFillingConfirmation {
    /// Cross-domain password filling was confirmed by the user.
    Confirmed = 0,
    /// Cross-domain password filling was explicitly canceled by the user.
    Canceled = 1,
    /// Something else closed the bubble, such as scrolling or switching apps.
    Ignored = 2,
}

impl CrossDomainPasswordFillingConfirmation {
    pub const MAX_VALUE: Self = Self::Ignored;
}

/// `PasswordCrossDomainConfirmationPopupController`. No methods.
pub trait PasswordCrossDomainConfirmationPopupController {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_stable() {
        assert_eq!(CrossDomainPasswordFillingConfirmation::Confirmed as i32, 0);
        assert_eq!(CrossDomainPasswordFillingConfirmation::Canceled as i32, 1);
        assert_eq!(CrossDomainPasswordFillingConfirmation::Ignored as i32, 2);
        assert_eq!(
            CrossDomainPasswordFillingConfirmation::MAX_VALUE,
            CrossDomainPasswordFillingConfirmation::Ignored
        );
    }
}
