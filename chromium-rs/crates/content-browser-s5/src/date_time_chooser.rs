// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/date_time_chooser/date_time_chooser`: the browser end of the
//! `blink::mojom::DateTimeChooser` interface, which shows the date and time
//! dialog of a page. One chooser belongs to each web contents.
//!
//! The dialog itself is platform specific. The C++ base class does nothing for
//! it, so the platform is a trait with default methods that do nothing, and a
//! subclass of the C++ class is a value of another type that implements it.
//!
//! The blink interface and its types are not generated in `chromium-mojom`, so
//! they are defined here.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use crate::bad_message::BadMessageReporter;
use chromium_mojom::bindings::{PendingReceiver, Receiver};
use content_public_s3::web_contents_user_data::{
    from_web_contents, WebContentsUserDataBase, WebContentsUserDataHost,
};
use ui_base_s1::text_input_type::TextInputType;

/// `blink::mojom::DateTimeSuggestion`.
#[derive(Clone, Debug, PartialEq)]
pub struct DateTimeSuggestion {
    /// The date/time value represented as a double.
    pub value: f64,
    /// The localized value to be shown to the user.
    pub localized_value: Vec<u16>,
    /// The label for the suggestion.
    pub label: Vec<u16>,
}

/// `blink::mojom::DateTimeDialogValue`.
#[derive(Clone, Debug, PartialEq)]
pub struct DateTimeDialogValue {
    pub dialog_type: TextInputType,
    pub dialog_value: f64,
    pub minimum: f64,
    pub maximum: f64,
    pub step: f64,
    pub suggestions: Vec<DateTimeSuggestion>,
}

/// The reply of `OpenDateTimeDialog`: whether it succeeded, and the new value.
pub type OpenDateTimeDialogCallback = Box<dyn FnOnce(bool, f64)>;

/// `blink::mojom::DateTimeChooser`: the interface that a page uses.
pub trait DateTimeChooserInterface {
    /// `OpenDateTimeDialog(value) => (bool success, double dialog_value)`.
    fn open_date_time_dialog(
        &self,
        value: DateTimeDialogValue,
        callback: Box<dyn FnOnce(bool, f64)>,
    );

    /// `CloseDateTimeDialog()`.
    fn close_date_time_dialog(&self);
}

/// The platform dialog of a `DateTimeChooser`. The default methods are the C++
/// defaults, which do nothing.
pub trait PlatformDateTimeDialog {
    /// `OpenPlatformDialog(value, callback)`. The callback is dropped when the
    /// platform does not keep it, as in C++.
    fn open_platform_dialog(
        &mut self,
        value: DateTimeDialogValue,
        callback: Box<dyn FnOnce(bool, f64)>,
    ) {
        let _ = (value, callback);
    }

    /// `ClosePlatformDialog()`.
    fn close_platform_dialog(&mut self) {}
}

/// The platform dialog of the base class, which does nothing.
pub struct NoPlatformDialog;

impl PlatformDateTimeDialog for NoPlatformDialog {}

/// `content::DateTimeChooser`.
pub struct DateTimeChooser {
    /// The `WebContentsUserData` part: the contents the chooser belongs to.
    web_contents: WebContentsUserDataBase<dyn WebContentsUserDataHost>,
    /// `open_date_time_response_callback_`: the reply to the open request.
    open_date_time_response_callback: RefCell<Option<OpenDateTimeDialogCallback>>,
    /// `date_time_chooser_receiver_`: the receiver of the page's requests.
    date_time_chooser_receiver: RefCell<Option<Receiver<dyn DateTimeChooserInterface>>>,
    /// The platform dialog, which the subclasses of the C++ class provide.
    platform: RefCell<Box<dyn PlatformDateTimeDialog>>,
}

/// The target of the receiver. It holds a `Weak` reference to the chooser, so
/// that the receiver does not keep the chooser it belongs to alive.
struct ReceiverTarget {
    chooser: Weak<DateTimeChooser>,
}

impl DateTimeChooserInterface for ReceiverTarget {
    fn open_date_time_dialog(
        &self,
        value: DateTimeDialogValue,
        callback: Box<dyn FnOnce(bool, f64)>,
    ) {
        if let Some(chooser) = self.chooser.upgrade() {
            chooser.open_date_time_dialog(value, callback);
        }
    }

    fn close_date_time_dialog(&self) {
        if let Some(chooser) = self.chooser.upgrade() {
            chooser.close_date_time_dialog();
        }
    }
}

impl DateTimeChooser {
    /// `DateTimeChooser(WebContents*)`, with the platform dialog of the subclass.
    pub fn new(
        web_contents: &Rc<dyn WebContentsUserDataHost>,
        platform: Box<dyn PlatformDateTimeDialog>,
    ) -> Self {
        Self {
            web_contents: WebContentsUserDataBase::new(web_contents),
            open_date_time_response_callback: RefCell::new(None),
            date_time_chooser_receiver: RefCell::new(None),
            platform: RefCell::new(platform),
        }
    }

    /// `OnDateTimeChooserReceiver(receiver)`: disconnects the previous page first,
    /// then serves `receiver`. When the page disconnects, the dialog is closed.
    pub fn on_date_time_chooser_receiver(
        self: &Rc<Self>,
        receiver: PendingReceiver<dyn DateTimeChooserInterface>,
    ) {
        // Disconnect the previous picker first. The old receiver is dropped after
        // the borrow is released.
        let previous = self.date_time_chooser_receiver.borrow_mut().take();
        drop(previous);
        let target: Rc<dyn DateTimeChooserInterface> = Rc::new(ReceiverTarget {
            chooser: Rc::downgrade(self),
        });
        let bound = receiver.bind(target);
        let chooser = Rc::downgrade(self);
        bound.set_disconnect_handler(move || {
            if let Some(chooser) = chooser.upgrade() {
                chooser.on_date_time_chooser_receiver_connection_error();
            }
        });
        *self.date_time_chooser_receiver.borrow_mut() = Some(bound);
    }

    /// `OnDateTimeChooserReceiverConnectionError()`: closes the dialog, and resets
    /// the callback and the receiver.
    fn on_date_time_chooser_receiver_connection_error(&self) {
        self.close_date_time_dialog();
        // The callback and the receiver are dropped outside their borrows.
        let callback = self.open_date_time_response_callback.borrow_mut().take();
        drop(callback);
        let receiver = self.date_time_chooser_receiver.borrow_mut().take();
        drop(receiver);
    }

    /// `GetWebContents()`: the contents that the chooser belongs to, while they exist.
    pub fn web_contents(&self) -> Option<Rc<dyn WebContentsUserDataHost>> {
        self.web_contents.get_web_contents()
    }

    /// `GetDateTimeChooser(web_contents)`: the chooser of the contents, if any.
    pub fn get_date_time_chooser(web_contents: &dyn WebContentsUserDataHost) -> Option<Rc<Self>> {
        from_web_contents::<Self, dyn WebContentsUserDataHost>(web_contents)
    }

    /// `OpenDateTimeDialog(value, callback)`: opens the platform dialog.
    fn open_date_time_dialog(
        &self,
        value: DateTimeDialogValue,
        callback: Box<dyn FnOnce(bool, f64)>,
    ) {
        self.platform
            .borrow_mut()
            .open_platform_dialog(value, callback);
    }

    /// `CloseDateTimeDialog()`: closes the platform dialog.
    fn close_date_time_dialog(&self) {
        self.platform.borrow_mut().close_platform_dialog();
    }

    /// `ReportBadMessage(error)`: reports `error` to `reporter`, the peer's bad
    /// message handler. Nothing is reported while no receiver is bound, as the
    /// C++ receiver then has no pipe to report on.
    pub fn report_bad_message(&self, reporter: &dyn BadMessageReporter, error: &str) {
        if self.date_time_chooser_receiver.borrow().is_some() {
            reporter.report_bad_message(error);
        }
    }
}
