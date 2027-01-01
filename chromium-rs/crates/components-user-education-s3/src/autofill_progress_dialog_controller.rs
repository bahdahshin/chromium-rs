// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/ui/payments/autofill_progress_dialog_controller.h`,
//! an interface. The view is the associated type [`AutofillProgressDialogController::View`],
//! which is `AutofillProgressDialogView` in C++.
//!
//! The iOS build has a different `ShowDialog`, which is not ported.

use std::rc::{Rc, Weak};

/// `autofill::AutofillProgressDialogController`: shows the progress dialog of the
/// underlying authorization.
pub trait AutofillProgressDialogController {
    /// The dialog view, `AutofillProgressDialogView`.
    type View;

    /// Shows a progress dialog. `create_and_show_view_callback` is called at once,
    /// to create the view.
    fn show_dialog(&mut self, create_and_show_view_callback: Box<dyn FnOnce() -> Self::View>);

    /// Called when the progress dialog is dismissed. `is_canceled_by_user` is true
    /// if the user cancelled it, and false if it closed after the confirmation.
    fn on_dismissed(&mut self, is_canceled_by_user: bool);

    /// The title while the card unmasking is in progress.
    fn get_loading_title(&self) -> String;

    /// The title of the confirmation after a successful card unmask.
    fn get_confirmation_title(&self) -> String;

    /// The label of the cancel button.
    fn get_cancel_button_label(&self) -> String;

    /// The text below the progress bar while loading.
    fn get_loading_message(&self) -> String;

    /// The text below the progress bar for the confirmation.
    fn get_confirmation_message(&self) -> String;

    /// `GetWeakPtr()`: a weak handle to the controller, which is dead once the
    /// controller is dropped. The controller must be in an `Rc`, so that the
    /// handle can be made. The receiver is `&Rc<Self>`, so the method is not
    /// callable on a trait object, and it is left out of the vtable.
    fn get_weak_ptr(self: &Rc<Self>) -> Weak<Self>
    where
        Self: Sized,
    {
        Rc::downgrade(self)
    }
}
