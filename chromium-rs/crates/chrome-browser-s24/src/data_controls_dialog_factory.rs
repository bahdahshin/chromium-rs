// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Shows one data controls dialog per web contents and dialog type.
//!
//! Port of `chrome/browser/enterprise/data_controls/data_controls_dialog_factory.{h,cc}`.
//!
//! The C++ keys the current dialogs by the `WebContents` pointer. Here the
//! caller passes the `WebContents` itself (`&W`), and a `web_contents_id` that
//! is unique for it, such as an address or a counter, because a `Type` has no
//! `Hash` and the map is a plain list. The C++ null check on `web_contents` is
//! the type of the argument here.
//!
//! The current dialogs are kept per thread, as the C++ keeps them in a
//! `NoDestructor` on the UI thread.

use std::cell::RefCell;
use std::rc::Rc;

use components_enterprise_s2::data_controls_dialog::{
    BypassCallback, DataControlsDialog, DataControlsDialogShow, Type,
};

/// A dialog the factory shows: the dialog itself, with its show method.
pub trait DialogShown: DataControlsDialogShow {
    /// The `DataControlsDialog` part, whose callbacks the factory adds to.
    fn dialog_mut(&mut self) -> &mut DataControlsDialog;
}

/// A current dialog and the key it is stored under.
type CurrentDialog = (usize, Type, Rc<RefCell<dyn DialogShown>>);

thread_local! {
    /// `CurrentDialogsStorage()`: the dialogs that are showing now.
    static CURRENT_DIALOGS: RefCell<Vec<CurrentDialog>> = const { RefCell::new(Vec::new()) };
}

/// `GetCurrentDialog`: the dialog showing for this web contents and type.
fn get_current_dialog(web_contents_id: usize, type_: Type) -> Option<Rc<RefCell<dyn DialogShown>>> {
    CURRENT_DIALOGS.with(|dialogs| {
        dialogs
            .borrow()
            .iter()
            .find(|(id, t, _)| *id == web_contents_id && *t == type_)
            .map(|(_, _, dialog)| Rc::clone(dialog))
    })
}

/// Forgets the dialog for this web contents and type, as the show callback
/// does when the dialog is destroyed. The removed entry is dropped after the
/// borrow of the list ends.
fn remove_current_dialog(web_contents_id: usize, type_: Type) {
    let removed = CURRENT_DIALOGS.with(|dialogs| {
        let mut dialogs = dialogs.borrow_mut();
        let index = dialogs
            .iter()
            .position(|(id, t, _)| *id == web_contents_id && *t == type_)?;
        Some(dialogs.remove(index))
    });
    drop(removed);
}

/// `DataControlsDialogFactory`. The implementation supplies `create_dialog`.
pub trait DataControlsDialogFactory<W: ?Sized> {
    /// `CreateDialog`: makes a dialog that is not shown yet.
    fn create_dialog(
        &self,
        type_: Type,
        web_contents: &W,
        callback: Option<BypassCallback>,
    ) -> Rc<RefCell<dyn DialogShown>>;

    /// `ShowDialogIfNeeded(web_contents, type, callback)`. If a dialog of the
    /// same type is already showing for `web_contents`, a non-null `callback`
    /// is added to it, and no dialog is made. Otherwise a dialog is made,
    /// remembered and shown.
    fn show_dialog_if_needed(
        &self,
        web_contents: &W,
        web_contents_id: usize,
        type_: Type,
        callback: Option<BypassCallback>,
    ) {
        if let Some(dialog) = get_current_dialog(web_contents_id, type_) {
            if let Some(callback) = callback {
                dialog
                    .borrow_mut()
                    .dialog_mut()
                    .add_callback(Some(callback));
            }
            return;
        }
        let dialog = self.create_dialog(type_, web_contents, callback);
        CURRENT_DIALOGS.with(|dialogs| {
            dialogs
                .borrow_mut()
                .push((web_contents_id, type_, Rc::clone(&dialog)));
        });
        // The storage is not borrowed while the dialog is shown.
        dialog.borrow_mut().show(Box::new(move || {
            remove_current_dialog(web_contents_id, type_);
        }));
    }

    /// `ShowDialogIfNeeded(web_contents, type)`: the same, with no callback.
    fn show_dialog_if_needed_without_callback(
        &self,
        web_contents: &W,
        web_contents_id: usize,
        type_: Type,
    ) {
        self.show_dialog_if_needed(web_contents, web_contents_id, type_, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// A dialog that records how it was shown, and keeps the show callback
    /// so that a test can destroy the dialog.
    #[derive(Default)]
    struct FakeDialog {
        dialog: Option<DataControlsDialog>,
        shows: usize,
        on_destructed: Option<Box<dyn FnOnce()>>,
    }

    impl DataControlsDialogShow for FakeDialog {
        fn show(&mut self, on_destructed: Box<dyn FnOnce()>) {
            self.shows += 1;
            self.on_destructed = Some(on_destructed);
        }
    }

    impl DialogShown for FakeDialog {
        fn dialog_mut(&mut self) -> &mut DataControlsDialog {
            self.dialog
                .get_or_insert_with(|| DataControlsDialog::new(Type::ClipboardPasteBlock, None))
        }
    }

    /// The fake factory: records the dialogs it makes.
    #[derive(Default)]
    struct FakeFactory {
        created: RefCell<Vec<Rc<RefCell<FakeDialog>>>>,
    }

    impl DataControlsDialogFactory<str> for FakeFactory {
        fn create_dialog(
            &self,
            type_: Type,
            _web_contents: &str,
            callback: Option<BypassCallback>,
        ) -> Rc<RefCell<dyn DialogShown>> {
            let dialog = Rc::new(RefCell::new(FakeDialog {
                dialog: Some(DataControlsDialog::new(type_, callback)),
                ..FakeDialog::default()
            }));
            self.created.borrow_mut().push(Rc::clone(&dialog));
            dialog
        }
    }

    #[test]
    fn shows_one_dialog_per_web_contents_and_type() {
        let factory = FakeFactory::default();
        factory.show_dialog_if_needed_without_callback("a", 1, Type::ClipboardCopyWarn);
        factory.show_dialog_if_needed_without_callback("a", 1, Type::ClipboardCopyWarn);
        assert_eq!(factory.created.borrow().len(), 1);
        assert_eq!(factory.created.borrow()[0].borrow().shows, 1);

        factory.show_dialog_if_needed_without_callback("a", 1, Type::ClipboardPasteWarn);
        factory.show_dialog_if_needed_without_callback("b", 2, Type::ClipboardCopyWarn);
        assert_eq!(factory.created.borrow().len(), 3);
        // Clean up the shown dialogs of this thread.
        let destructed: Vec<Box<dyn FnOnce()>> = factory
            .created
            .borrow()
            .iter()
            .filter_map(|dialog| dialog.borrow_mut().on_destructed.take())
            .collect();
        for on_destructed in destructed {
            on_destructed();
        }
    }

    #[test]
    fn a_new_callback_joins_the_showing_dialog() {
        let factory = FakeFactory::default();
        let bypassed = Rc::new(Cell::new(None));
        let sink = Rc::clone(&bypassed);
        factory.show_dialog_if_needed("c", 3, Type::ClipboardDragBlock, None);
        let callback: BypassCallback = Box::new(move |value| sink.set(Some(value)));
        factory.show_dialog_if_needed("c", 3, Type::ClipboardDragBlock, Some(callback));
        // The second call did not make a dialog, so only one exists.
        assert_eq!(factory.created.borrow().len(), 1);
        let dialog = Rc::clone(&factory.created.borrow()[0]);
        dialog
            .borrow_mut()
            .dialog_mut()
            .on_dialog_button_clicked(true);
        assert_eq!(bypassed.get(), Some(true));
        let destructed = dialog.borrow_mut().on_destructed.take();
        if let Some(on_destructed) = destructed {
            on_destructed();
        }
    }

    #[test]
    fn dialog_is_forgotten_when_destructed() {
        let factory = FakeFactory::default();
        factory.show_dialog_if_needed_without_callback("d", 4, Type::ClipboardShareBlock);
        let first = Rc::clone(&factory.created.borrow()[0]);
        let on_destructed = first.borrow_mut().on_destructed.take();
        if let Some(on_destructed) = on_destructed {
            on_destructed();
        }
        factory.show_dialog_if_needed_without_callback("d", 4, Type::ClipboardShareBlock);
        assert_eq!(factory.created.borrow().len(), 2);
    }
}
