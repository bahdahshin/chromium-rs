// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/enterprise/data_controls/core/browser/data_controls_dialog.{h,cc}`.

/// `data_controls::DataControlsDialog::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    ClipboardPasteBlock,
    ClipboardPasteWarn,
    ClipboardCopyBlock,
    ClipboardCopyWarn,
    ClipboardShareBlock,
    ClipboardShareWarn,
    ClipboardActionBlock,
    ClipboardActionWarn,
    ClipboardDragBlock,
}

/// A callback that receives `bypassed`. `true` is the user ignoring a warning
/// and proceeding, `false` is the user cancelling.
pub type BypassCallback = Box<dyn FnOnce(bool)>;

/// The virtual `DataControlsDialog::Show`: shows the dialog asynchronously.
/// `on_destructed` runs when the dialog is destroyed, so that the caller of
/// `show` drops its references to the dialog.
pub trait DataControlsDialogShow {
    /// `Show(base::OnceClosure on_destructed)`.
    fn show(&mut self, on_destructed: Box<dyn FnOnce()>);
}

/// `data_controls::DataControlsDialog`. A null callback is kept in the list,
/// as the C++ keeps it, and it is skipped when the button is clicked.
pub struct DataControlsDialog {
    type_: Type,
    callbacks: Vec<Option<BypassCallback>>,
}

impl DataControlsDialog {
    /// `DataControlsDialog(Type type, OnceCallback callback)`: a null `callback` is
    /// not added.
    pub fn new(type_: Type, callback: Option<BypassCallback>) -> Self {
        let mut dialog = Self {
            type_,
            callbacks: Vec::new(),
        };
        if callback.is_some() {
            dialog.callbacks.push(callback);
        }
        dialog
    }

    /// `type()`.
    pub fn type_(&self) -> Type {
        self.type_
    }

    /// `AddCallback(callback)`: adds the callback, null or not.
    pub fn add_callback(&mut self, callback: Option<BypassCallback>) {
        self.callbacks.push(callback);
    }

    /// `ClearCallbacks()`: removes every callback without running it.
    pub fn clear_callbacks(&mut self) {
        self.callbacks.clear();
    }

    /// `OnDialogButtonClicked(bool bypassed)`: runs each callback with `bypassed`,
    /// then clears the list. Only the callbacks of non-blocking dialogs are run.
    pub fn on_dialog_button_clicked(&mut self, bypassed: bool) {
        for callback in std::mem::take(&mut self.callbacks).into_iter().flatten() {
            callback(bypassed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn type_is_kept() {
        let dialog = DataControlsDialog::new(Type::ClipboardDragBlock, None);
        assert_eq!(Type::ClipboardDragBlock, dialog.type_());
    }

    #[test]
    fn null_callback_is_not_added_by_constructor() {
        let mut dialog = DataControlsDialog::new(Type::ClipboardCopyWarn, None);
        assert!(dialog.callbacks.is_empty());
        dialog.add_callback(None);
        assert_eq!(1, dialog.callbacks.len());
    }

    #[test]
    fn button_click_runs_callbacks_once_in_order() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let first = log.clone();
        let second = log.clone();
        let mut dialog = DataControlsDialog::new(
            Type::ClipboardPasteWarn,
            Some(Box::new(move |bypassed| {
                first.borrow_mut().push((1, bypassed))
            })),
        );
        dialog.add_callback(None);
        dialog.add_callback(Some(Box::new(move |bypassed| {
            second.borrow_mut().push((2, bypassed))
        })));
        dialog.on_dialog_button_clicked(true);
        assert_eq!(vec![(1, true), (2, true)], *log.borrow());
        assert!(dialog.callbacks.is_empty());
        dialog.on_dialog_button_clicked(false);
        assert_eq!(2, log.borrow().len());
    }

    #[test]
    fn clear_callbacks_does_not_run_them() {
        let log = Rc::new(RefCell::new(0));
        let counter = log.clone();
        let mut dialog = DataControlsDialog::new(
            Type::ClipboardShareBlock,
            Some(Box::new(move |_| *counter.borrow_mut() += 1)),
        );
        dialog.clear_callbacks();
        dialog.on_dialog_button_clicked(false);
        assert_eq!(0, *log.borrow());
    }
}
