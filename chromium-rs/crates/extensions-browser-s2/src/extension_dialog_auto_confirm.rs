// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/browser/extension_dialog_auto_confirm.h` and `.cc`: a
//! test switch that makes the extension install dialogs show, accept or cancel
//! by themselves.
//!
//! The C++ globals are kept per thread, so tests that run on several threads
//! do not share them.

use std::cell::{Cell, RefCell};

/// `ScopedTestDialogAutoConfirm::AutoConfirm`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutoConfirm {
    /// The prompt will show normally.
    None,
    /// The prompt will always accept.
    Accept,
    /// The prompt will always check an option (if any) and accept.
    AcceptAndOption,
    /// The prompt will always cancel.
    Cancel,
}

thread_local! {
    /// `g_extension_dialog_auto_confirm_value`.
    static AUTO_CONFIRM_VALUE: Cell<AutoConfirm> = const { Cell::new(AutoConfirm::None) };
    /// `g_extension_dialog_justification`.
    static JUSTIFICATION: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// `ScopedTestDialogAutoConfirm`: sets the auto confirm value while it lives,
/// and restores the previous value and justification when dropped.
pub struct ScopedTestDialogAutoConfirm {
    /// The old auto confirm value, reset when the dialog goes out of scope.
    old_auto_confirm_value: AutoConfirm,
    /// The old justification, reset when the dialog goes out of scope.
    old_justification: Vec<u8>,
}

impl ScopedTestDialogAutoConfirm {
    /// `ScopedTestDialogAutoConfirm(AutoConfirm)`: sets the auto confirm value
    /// to `override_confirm_value`, so the dialog is automatically shown,
    /// accepted or cancelled.
    pub fn new(override_confirm_value: AutoConfirm) -> Self {
        let old_auto_confirm_value =
            AUTO_CONFIRM_VALUE.with(|value| value.replace(override_confirm_value));
        Self {
            old_auto_confirm_value,
            old_justification: Vec::new(),
        }
    }

    /// `GetAutoConfirmValue()`: whether the dialog should be shown, accepted
    /// or cancelled.
    pub fn get_auto_confirm_value() -> AutoConfirm {
        AUTO_CONFIRM_VALUE.with(Cell::get)
    }

    /// `GetJustification()`: the stored justification.
    pub fn get_justification() -> Vec<u8> {
        JUSTIFICATION.with(|justification| justification.borrow().clone())
    }

    /// `set_justification(const std::string&)`: stores `justification`. The
    /// previous stored justification is kept to be restored on drop.
    pub fn set_justification(&mut self, justification: &[u8]) {
        JUSTIFICATION.with(|stored| {
            let mut stored = stored.borrow_mut();
            self.old_justification.clear();
            self.old_justification.extend_from_slice(&stored);
            stored.clear();
            stored.extend_from_slice(justification);
        });
    }
}

impl Drop for ScopedTestDialogAutoConfirm {
    /// `~ScopedTestDialogAutoConfirm()`. The justification is set from the C
    /// string of the old one, so it ends at the first NUL byte, as the C++
    /// `operator=(const char*)` does.
    fn drop(&mut self) {
        AUTO_CONFIRM_VALUE.with(|value| value.set(self.old_auto_confirm_value));
        let end = self
            .old_justification
            .iter()
            .position(|&byte| byte == 0)
            .unwrap_or(self.old_justification.len());
        let restored = self
            .old_justification
            .get(..end)
            .unwrap_or_default()
            .to_vec();
        JUSTIFICATION.with(|stored| {
            *stored.borrow_mut() = restored;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_none_and_empty() {
        assert_eq!(
            ScopedTestDialogAutoConfirm::get_auto_confirm_value(),
            AutoConfirm::None
        );
        assert!(ScopedTestDialogAutoConfirm::get_justification().is_empty());
    }

    #[test]
    fn scope_sets_and_restores_the_value() {
        {
            let _outer = ScopedTestDialogAutoConfirm::new(AutoConfirm::Accept);
            assert_eq!(
                ScopedTestDialogAutoConfirm::get_auto_confirm_value(),
                AutoConfirm::Accept
            );
            {
                let _inner = ScopedTestDialogAutoConfirm::new(AutoConfirm::Cancel);
                assert_eq!(
                    ScopedTestDialogAutoConfirm::get_auto_confirm_value(),
                    AutoConfirm::Cancel
                );
            }
            assert_eq!(
                ScopedTestDialogAutoConfirm::get_auto_confirm_value(),
                AutoConfirm::Accept
            );
        }
        assert_eq!(
            ScopedTestDialogAutoConfirm::get_auto_confirm_value(),
            AutoConfirm::None
        );
    }

    #[test]
    fn justification_is_set_and_restored() {
        {
            let mut scope = ScopedTestDialogAutoConfirm::new(AutoConfirm::AcceptAndOption);
            scope.set_justification(b"first");
            assert_eq!(ScopedTestDialogAutoConfirm::get_justification(), b"first");
        }
        assert_eq!(ScopedTestDialogAutoConfirm::get_justification(), b"");
    }

    #[test]
    fn restored_justification_ends_at_nul() {
        {
            let mut outer = ScopedTestDialogAutoConfirm::new(AutoConfirm::None);
            outer.set_justification(b"ab\0cd");
            {
                let mut inner = ScopedTestDialogAutoConfirm::new(AutoConfirm::None);
                inner.set_justification(b"x");
                assert_eq!(ScopedTestDialogAutoConfirm::get_justification(), b"x");
            }
            // The old justification is cut at its NUL byte when restored.
            assert_eq!(ScopedTestDialogAutoConfirm::get_justification(), b"ab");
        }
        assert_eq!(ScopedTestDialogAutoConfirm::get_justification(), b"");
    }
}
