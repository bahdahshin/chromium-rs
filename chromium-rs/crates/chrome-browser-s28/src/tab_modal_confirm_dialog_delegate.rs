// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/tab_modal_confirm_dialog_delegate.h` and `.cc`.
//!
//! `TabModalConfirmDialogDelegate` is an interface with default methods. Its
//! data, the closing flag and the close delegate, are [`TabModalConfirmDialogBase`],
//! which each implementation holds.
//!
//! Differences from the C++:
//! - The close delegate is not owned, as in C++, so it is held as a `Weak`.
//! - `content::WebContentsObserver` is not a base class here. The WebContents
//!   calls [`TabModalConfirmDialogDelegate::did_start_loading`] instead.
//! - The destructor's work is [`TabModalConfirmDialogDelegate::on_destroyed`],
//!   which the implementation calls from its `Drop`.
//! - The `IDS_OK` and `IDS_CANCEL` texts come from the l10n lookup, which is
//!   [`TabModalConfirmDialogDelegate::get_string_utf16`].

use std::cell::{Cell, RefCell};
use std::rc::Weak;

use chromium_mojom::ui::base::mojom::dialog_button::DialogButton;
use chromium_mojom::ui::base::mojom::window_open_disposition::WindowOpenDisposition;
use ui_gfx_s1::image::Image;

/// The resource strings that the default button titles use (`IDS_OK` and
/// `IDS_CANCEL`). Their numbers are given at build time, so they are names here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabModalStringId {
    /// `IDS_OK`.
    Ok,
    /// `IDS_CANCEL`.
    Cancel,
}

/// `TabModalConfirmDialogCloseDelegate`: closes the dialog.
pub trait TabModalConfirmDialogCloseDelegate {
    fn close_dialog(&self);
}

/// The data of `TabModalConfirmDialogDelegate`.
pub struct TabModalConfirmDialogBase {
    /// `close_delegate_`: not owned.
    close_delegate: RefCell<Option<Weak<dyn TabModalConfirmDialogCloseDelegate>>>,
    /// `closing_`: true iff the dialog is closing, to avoid running callbacks
    /// more than once.
    closing: Cell<bool>,
}

impl Default for TabModalConfirmDialogBase {
    fn default() -> Self {
        Self {
            close_delegate: RefCell::new(None),
            closing: Cell::new(false),
        }
    }
}

impl TabModalConfirmDialogBase {
    /// `set_close_delegate()`.
    pub fn set_close_delegate(
        &self,
        close_delegate: Option<Weak<dyn TabModalConfirmDialogCloseDelegate>>,
    ) {
        *self.close_delegate.borrow_mut() = close_delegate;
    }

    /// `close_delegate()`.
    pub fn close_delegate(&self) -> Option<Weak<dyn TabModalConfirmDialogCloseDelegate>> {
        self.close_delegate.borrow().clone()
    }
}

/// `TabModalConfirmDialogDelegate`: the interface of a confirmation dialog.
pub trait TabModalConfirmDialogDelegate {
    /// The data of the dialog.
    fn base(&self) -> &TabModalConfirmDialogBase;

    /// The text of the resource string `id`, from the l10n lookup.
    fn get_string_utf16(&self, id: TabModalStringId) -> Vec<u16>;

    /// The title of the dialog. It is not shown on all platforms.
    fn get_title(&self) -> Vec<u16>;

    fn get_dialog_message(&self) -> Vec<u16>;

    /// Called when the user accepts the dialog.
    fn on_accepted(&self) {}

    /// Called when the user cancels the dialog.
    fn on_canceled(&self) {}

    /// Called when the dialog is closed.
    fn on_closed(&self) {}

    /// Called when the link is clicked.
    fn on_link_clicked(&self, _disposition: WindowOpenDisposition) {}

    /// The icon of the dialog. The default is none, and a default icon (like the
    /// application icon) is shown.
    fn get_icon(&self) -> Option<&Image> {
        None
    }

    /// The buttons: `kOk` and `kCancel`.
    fn get_dialog_buttons(&self) -> i32 {
        DialogButton::kOk as i32 | DialogButton::kCancel as i32
    }

    /// The title of the accept button.
    fn get_accept_button_title(&self) -> Vec<u16> {
        self.get_string_utf16(TabModalStringId::Ok)
    }

    /// The title of the cancel button.
    fn get_cancel_button_title(&self) -> Vec<u16> {
        self.get_string_utf16(TabModalStringId::Cancel)
    }

    /// The text of the link, or nothing.
    fn get_link_text(&self) -> Vec<u16> {
        Vec::new()
    }

    /// The GTK stock icon name of the accept button. Not used on other systems.
    fn get_accept_button_icon(&self) -> Option<&'static str> {
        None
    }

    /// The GTK stock icon name of the cancel button. Not used on other systems.
    fn get_cancel_button_icon(&self) -> Option<&'static str> {
        None
    }

    /// The default button. `None` uses the default behaviour.
    fn get_default_dialog_button(&self) -> Option<i32> {
        None
    }

    /// The button that is initially focused. `None` uses the default behaviour.
    fn get_initially_focused_button(&self) -> Option<i32> {
        None
    }

    /// Accepts the confirmation prompt and calls `on_accepted()`, if no other
    /// call to `accept()`, `cancel()` or `close()` has been made before. Safe to
    /// call from the callbacks.
    fn accept(&self) {
        if self.base().closing.get() {
            return;
        }
        // Make sure we won't do anything when another action occurs.
        self.base().closing.set(true);
        self.on_accepted();
        self.close_dialog_internal();
    }

    /// Cancels the confirmation prompt and calls `on_canceled()`, if no other
    /// call to `accept()`, `cancel()` or `close()` has been made before.
    fn cancel(&self) {
        if self.base().closing.get() {
            return;
        }
        self.base().closing.set(true);
        self.on_canceled();
        self.close_dialog_internal();
    }

    /// Called when the dialog is closed without selecting an option. Calls
    /// `on_closed()` and closes the dialog, if no other call to `accept()`,
    /// `cancel()` or `close()` has been made before.
    fn close(&self) {
        if self.base().closing.get() {
            return;
        }
        self.base().closing.set(true);
        self.on_closed();
        self.close_dialog_internal();
    }

    /// Called when the link is clicked. Calls `on_link_clicked()` if the dialog
    /// is not closing.
    fn link_clicked(&self, disposition: WindowOpenDisposition) {
        if self.base().closing.get() {
            return;
        }
        self.on_link_clicked(disposition);
    }

    /// `DidStartLoading()`: closes the dialog when the page loads, because the
    /// action might not apply to the same page anymore.
    fn did_start_loading(&self) {
        self.close();
    }

    /// The destructor's work: forgets the close delegate, then cancels. The
    /// implementation calls this from its `Drop`.
    fn on_destroyed(&self) {
        self.base().set_close_delegate(None);
        self.cancel();
    }

    /// `CloseDialog()`: asks the close delegate to close the dialog, if any.
    fn close_dialog_internal(&self) {
        let delegate = self.base().close_delegate();
        if let Some(delegate) = delegate.and_then(|weak| weak.upgrade()) {
            delegate.close_dialog();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    #[derive(Default)]
    struct Dialog {
        base: TabModalConfirmDialogBase,
        log: RefCell<Vec<&'static str>>,
    }

    impl TabModalConfirmDialogDelegate for Dialog {
        fn base(&self) -> &TabModalConfirmDialogBase {
            &self.base
        }

        fn get_string_utf16(&self, id: TabModalStringId) -> Vec<u16> {
            let text = match id {
                TabModalStringId::Ok => "OK",
                TabModalStringId::Cancel => "Cancel",
            };
            text.encode_utf16().collect()
        }

        fn get_title(&self) -> Vec<u16> {
            "title".encode_utf16().collect()
        }

        fn get_dialog_message(&self) -> Vec<u16> {
            "message".encode_utf16().collect()
        }

        fn on_accepted(&self) {
            self.log.borrow_mut().push("accepted");
        }

        fn on_canceled(&self) {
            self.log.borrow_mut().push("canceled");
        }

        fn on_closed(&self) {
            self.log.borrow_mut().push("closed");
        }
    }

    struct CloseRecorder(Rc<RefCell<u32>>);

    impl TabModalConfirmDialogCloseDelegate for CloseRecorder {
        fn close_dialog(&self) {
            *self.0.borrow_mut() += 1;
        }
    }

    #[test]
    fn only_the_first_action_runs_and_the_dialog_closes_once() {
        let dialog = Dialog::default();
        let closes = Rc::new(RefCell::new(0));
        let recorder: Rc<dyn TabModalConfirmDialogCloseDelegate> =
            Rc::new(CloseRecorder(Rc::clone(&closes)));
        dialog
            .base
            .set_close_delegate(Some(Rc::downgrade(&recorder)));
        dialog.accept();
        dialog.cancel();
        dialog.close();
        dialog.did_start_loading();
        assert_eq!(*dialog.log.borrow(), vec!["accepted"]);
        assert_eq!(*closes.borrow(), 1);
    }

    #[test]
    fn link_clicks_are_ignored_while_closing() {
        let dialog = Dialog::default();
        dialog.link_clicked(WindowOpenDisposition::default());
        dialog.close();
        dialog.link_clicked(WindowOpenDisposition::default());
        assert_eq!(*dialog.log.borrow(), vec!["closed"]);
    }

    #[test]
    fn default_buttons_and_titles() {
        let dialog = Dialog::default();
        assert_eq!(dialog.get_dialog_buttons(), 3);
        assert_eq!(
            dialog.get_accept_button_title(),
            "OK".encode_utf16().collect::<Vec<u16>>()
        );
        assert_eq!(
            dialog.get_cancel_button_title(),
            "Cancel".encode_utf16().collect::<Vec<u16>>()
        );
        assert!(dialog.get_link_text().is_empty());
        assert!(dialog.get_icon().is_none());
        assert_eq!(dialog.get_default_dialog_button(), None);
        assert_eq!(dialog.get_initially_focused_button(), None);
    }

    #[test]
    fn close_delegate_is_not_owned() {
        let dialog = Dialog::default();
        let closes = Rc::new(RefCell::new(0));
        {
            let recorder: Rc<dyn TabModalConfirmDialogCloseDelegate> =
                Rc::new(CloseRecorder(Rc::clone(&closes)));
            dialog
                .base
                .set_close_delegate(Some(Rc::downgrade(&recorder)));
        }
        dialog.on_destroyed();
        assert_eq!(*closes.borrow(), 0);
    }
}
