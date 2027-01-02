// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The chooser controller of the permission prompts, `components/permissions/
//! chooser_controller.{h,cc}`.
//!
//! `ChooserController` is an abstract class in C++. Here it is the trait
//! [`ChooserController`]: the methods that the C++ declares virtual have their
//! C++ default bodies, and the pure virtual methods are required methods. The
//! data that the C++ base class keeps (the title and the view) is in
//! [`ChooserBase`], which every implementation holds. `ChooserController::View`
//! is the trait [`ChooserView`].
//!
//! The view is not owned by the controller, as in C++. It is held as a `Weak`,
//! so an upgrade fails once the view is dropped, where the C++ pointer would
//! dangle.
//!
//! The string lookup `l10n_util::GetStringUTF16` is the trait method
//! [`ChooserController::get_string_utf16`]. Only the message ids that this file
//! uses are in [`MessageId`]; their numbers come from the build and are not
//! written here.

use std::rc::{Rc, Weak};

use ui_base_s2::l10n_util::String16;

/// The message ids that this file looks up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MessageId {
    /// `IDS_DEVICE_CHOOSER_CANCEL_BUTTON_TEXT`.
    DeviceChooserCancelButtonText,
}

/// `ChooserController::View`. The controller calls the view; the view keeps
/// its own state, so the methods take `&self`.
pub trait ChooserView {
    /// `OnOptionsInitialized`: called once, after the options list is first
    /// initialised.
    fn on_options_initialized(&self);

    /// `OnOptionAdded`: called after `get_option(index)` was added as the last
    /// element. Calling `get_option(index)` from here sees the new string.
    fn on_option_added(&self, index: usize);

    /// `OnOptionRemoved`: called when the option at `index` is gone and the
    /// later options have moved up by one. Calling `get_option(index)` from
    /// here does not see the removed string.
    fn on_option_removed(&self, index: usize);

    /// `OnOptionUpdated`: the option at `index` changed.
    fn on_option_updated(&self, index: usize);

    /// `OnAdapterEnabledChanged`: the device adapter was turned on or off.
    fn on_adapter_enabled_changed(&self, enabled: bool);

    /// `OnAdapterAuthorizationChanged`. The C++ default is NOTREACHED, so a
    /// view that does not implement it must not be told.
    ///
    /// # Panics
    ///
    /// In the default body, as the C++ NOTREACHED ends the process.
    fn on_adapter_authorization_changed(&self, _authorized: bool) {
        not_reached("ChooserView::OnAdapterAuthorizationChanged")
    }

    /// `OnRefreshStateChanged`: refreshing started or finished.
    fn on_refresh_state_changed(&self, refreshing: bool);
}

/// The data of the C++ base class: the title, which is set once, and the view.
#[derive(Default)]
pub struct ChooserBase {
    title: String16,
    view: Option<Weak<dyn ChooserView>>,
}

impl ChooserBase {
    /// `ChooserController::ChooserController(std::u16string title)`.
    pub fn new(title: String16) -> Self {
        ChooserBase { title, view: None }
    }

    /// `ChooserController::GetTitle`.
    pub fn get_title(&self) -> String16 {
        self.title.clone()
    }

    /// `ChooserController::set_view`. Only one view may be registered at a
    /// time; `None` clears it.
    pub fn set_view(&mut self, view: Option<Weak<dyn ChooserView>>) {
        self.view = view;
    }

    /// `ChooserController::view`: the registered view, if it is still alive.
    pub fn view(&self) -> Option<Rc<dyn ChooserView>> {
        self.view.as_ref().and_then(Weak::upgrade)
    }

    /// `ChooserController::set_title_for_testing`.
    pub fn set_title_for_testing(&mut self, title: String16) {
        self.title = title;
    }
}

/// `permissions::ChooserController`. Implementations hold a [`ChooserBase`]
/// and return it from [`ChooserController::base`].
pub trait ChooserController {
    /// The base class data.
    fn base(&self) -> &ChooserBase;

    /// The base class data, mutably.
    fn base_mut(&mut self) -> &mut ChooserBase;

    /// The string lookup, `l10n_util::GetStringUTF16`.
    fn get_string_utf16(&self, id: MessageId) -> String16;

    /// `GetTitle`: the title of the chooser.
    fn get_title(&self) -> String16 {
        self.base().get_title()
    }

    /// `set_view`: registers the view that observes this controller.
    fn set_view(&mut self, view: Option<Weak<dyn ChooserView>>) {
        self.base_mut().set_view(view);
    }

    /// `view`: the registered view, if any.
    fn view(&self) -> Option<Rc<dyn ChooserView>> {
        self.base().view()
    }

    /// `ShouldShowIconBeforeText`: whether an icon comes before the text. For
    /// WebBluetooth this is the signal strength icon.
    fn should_show_icon_before_text(&self) -> bool {
        false
    }

    /// `ShouldShowHelpButton`.
    fn should_show_help_button(&self) -> bool {
        true
    }

    /// `ShouldShowReScanButton`.
    fn should_show_re_scan_button(&self) -> bool {
        false
    }

    /// `AllowMultipleSelection`.
    fn allow_multiple_selection(&self) -> bool {
        false
    }

    /// `ShouldShowSelectAllCheckbox`.
    fn should_show_select_all_checkbox(&self) -> bool {
        false
    }

    /// `GetNoOptionsText`: the text shown when there are no options.
    fn get_no_options_text(&self) -> String16;

    /// `GetOkButtonLabel`.
    fn get_ok_button_label(&self) -> String16;

    /// `GetCancelButtonLabel`. The default is the localised "Cancel".
    fn get_cancel_button_label(&self) -> String16 {
        self.get_string_utf16(MessageId::DeviceChooserCancelButtonText)
    }

    /// `GetSelectAllCheckboxLabel`. The default is the empty string.
    fn get_select_all_checkbox_label(&self) -> String16 {
        String16::new()
    }

    /// `GetThrobberLabelAndTooltip`: the label and tooltip of the throbber
    /// shown while options initialise or a re-scan runs.
    fn get_throbber_label_and_tooltip(&self) -> (String16, String16);

    /// `BothButtonsAlwaysEnabled`. The default is false: the OK button is
    /// enabled only with at least one option.
    fn both_buttons_always_enabled(&self) -> bool {
        false
    }

    /// `TableViewAlwaysDisabled`.
    fn table_view_always_disabled(&self) -> bool {
        false
    }

    /// `NumOptions`: the number of options the user can pick from.
    fn num_options(&self) -> usize;

    /// `GetSignalStrengthLevel`: the level, 0 to 4, of the option at `index`,
    /// or -1 when no icon is shown.
    fn get_signal_strength_level(&self, _index: usize) -> i32 {
        -1
    }

    /// `GetOption`: the text of the option at `index`.
    fn get_option(&self, index: usize) -> String16;

    /// `IsConnected`. The default is false.
    fn is_connected(&self, _index: usize) -> bool {
        false
    }

    /// `IsPaired`. The default is false.
    fn is_paired(&self, _index: usize) -> bool {
        false
    }

    /// `RefreshOptions`.
    ///
    /// # Panics
    ///
    /// In the default body, as the C++ NOTREACHED ends the process.
    fn refresh_options(&mut self) {
        not_reached("ChooserController::RefreshOptions")
    }

    /// `Select`: the user selected the options at `indices`.
    fn select(&mut self, indices: &[usize]);

    /// `Cancel`: the user pressed the Cancel button.
    fn cancel(&mut self);

    /// `Close`: the dialog closed without an explicit action.
    fn close(&mut self);

    /// `OpenHelpCenterUrl`.
    fn open_help_center_url(&self);

    /// `OpenAdapterOffHelpUrl`.
    ///
    /// # Panics
    ///
    /// In the default body, as the C++ NOTREACHED ends the process.
    fn open_adapter_off_help_url(&self) {
        not_reached("ChooserController::OpenAdapterOffHelpUrl")
    }

    /// `OpenPermissionPreferences`.
    ///
    /// # Panics
    ///
    /// In the default body, as the C++ NOTREACHED ends the process.
    fn open_permission_preferences(&self) {
        not_reached("ChooserController::OpenPermissionPreferences")
    }

    /// `OpenBluetoothPermissionHelpUrl`.
    ///
    /// # Panics
    ///
    /// In the default body, as the C++ NOTREACHED ends the process.
    fn open_bluetooth_permission_help_url(&self) {
        not_reached("ChooserController::OpenBluetoothPermissionHelpUrl")
    }

    /// `ShouldShowAdapterOffView`. The default is false.
    fn should_show_adapter_off_view(&self) -> bool {
        false
    }

    /// `GetAdapterOffMessageId`: the message id, returned by the
    /// implementation.
    ///
    /// # Panics
    ///
    /// In the default body, as the C++ NOTREACHED ends the process.
    fn get_adapter_off_message_id(&self) -> i32 {
        not_reached("ChooserController::GetAdapterOffMessageId")
    }

    /// `GetTurnAdapterOnLinkTextMessageId`.
    ///
    /// # Panics
    ///
    /// In the default body, as the C++ NOTREACHED ends the process.
    fn get_turn_adapter_on_link_text_message_id(&self) -> i32 {
        not_reached("ChooserController::GetTurnAdapterOnLinkTextMessageId")
    }

    /// `ShouldShowAdapterUnauthorizedView`. The default is false.
    fn should_show_adapter_unauthorized_view(&self) -> bool {
        false
    }

    /// `GetBluetoothUnauthorizedMessageId`.
    ///
    /// # Panics
    ///
    /// In the default body, as the C++ NOTREACHED ends the process.
    fn get_bluetooth_unauthorized_message_id(&self) -> i32 {
        not_reached("ChooserController::GetBluetoothUnauthorizedMessageId")
    }

    /// `GetAuthorizeBluetoothLinkTextMessageId`.
    ///
    /// # Panics
    ///
    /// In the default body, as the C++ NOTREACHED ends the process.
    fn get_authorize_bluetooth_link_text_message_id(&self) -> i32 {
        not_reached("ChooserController::GetAuthorizeBluetoothLinkTextMessageId")
    }
}

/// The C++ `NOTREACHED()`: ends the process, here by a panic.
fn not_reached(what: &str) -> ! {
    panic!("NOTREACHED: {what} has no default in this implementation")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// A controller with the required methods filled in, and the rest left
    /// to the defaults.
    struct Plain {
        base: ChooserBase,
        options: Vec<String16>,
        selected: RefCell<Vec<usize>>,
        cancelled: Cell<bool>,
    }

    impl Plain {
        fn new(title: &str) -> Self {
            Plain {
                base: ChooserBase::new(title.encode_utf16().collect()),
                options: vec![],
                selected: RefCell::new(vec![]),
                cancelled: Cell::new(false),
            }
        }
    }

    fn text(s: &str) -> String16 {
        s.encode_utf16().collect()
    }

    impl ChooserController for Plain {
        fn base(&self) -> &ChooserBase {
            &self.base
        }
        fn base_mut(&mut self) -> &mut ChooserBase {
            &mut self.base
        }
        fn get_string_utf16(&self, id: MessageId) -> String16 {
            match id {
                MessageId::DeviceChooserCancelButtonText => text("Cancel"),
            }
        }
        fn get_no_options_text(&self) -> String16 {
            text("No devices")
        }
        fn get_ok_button_label(&self) -> String16 {
            text("Select")
        }
        fn get_throbber_label_and_tooltip(&self) -> (String16, String16) {
            (text("Searching"), text("Searching for devices"))
        }
        fn num_options(&self) -> usize {
            self.options.len()
        }
        fn get_option(&self, index: usize) -> String16 {
            self.options[index].clone()
        }
        fn select(&mut self, indices: &[usize]) {
            self.selected.borrow_mut().extend_from_slice(indices);
        }
        fn cancel(&mut self) {
            self.cancelled.set(true);
        }
        fn close(&mut self) {}
        fn open_help_center_url(&self) {}
    }

    #[test]
    fn title_is_kept_as_given() {
        let c = Plain::new("Choose a device");
        assert_eq!(c.get_title(), text("Choose a device"));
    }

    #[test]
    fn base_defaults_match_the_cc() {
        let c = Plain::new("t");
        assert!(!c.should_show_icon_before_text());
        assert!(c.should_show_help_button());
        assert!(!c.should_show_re_scan_button());
        assert!(!c.allow_multiple_selection());
        assert!(!c.should_show_select_all_checkbox());
        assert_eq!(c.get_cancel_button_label(), text("Cancel"));
        assert!(c.get_select_all_checkbox_label().is_empty());
        assert!(!c.both_buttons_always_enabled());
        assert!(!c.table_view_always_disabled());
        assert_eq!(c.get_signal_strength_level(0), -1);
        assert!(!c.is_connected(0));
        assert!(!c.is_paired(0));
        assert!(!c.should_show_adapter_off_view());
        assert!(!c.should_show_adapter_unauthorized_view());
    }

    #[test]
    fn required_methods_and_actions_reach_the_implementation() {
        let mut c = Plain::new("t");
        c.options = vec![text("a"), text("b")];
        assert_eq!(c.num_options(), 2);
        assert_eq!(c.get_option(1), text("b"));
        c.select(&[0, 1]);
        assert_eq!(*c.selected.borrow(), vec![0, 1]);
        c.cancel();
        assert!(c.cancelled.get());
    }

    #[test]
    #[should_panic(expected = "RefreshOptions")]
    fn refresh_options_default_is_not_reached() {
        let mut c = Plain::new("t");
        c.refresh_options();
    }

    #[test]
    #[should_panic(expected = "GetAdapterOffMessageId")]
    fn adapter_off_message_id_default_is_not_reached() {
        let c = Plain::new("t");
        let _ = c.get_adapter_off_message_id();
    }

    struct CountingView {
        added: Cell<usize>,
        enabled: Cell<bool>,
    }

    impl ChooserView for CountingView {
        fn on_options_initialized(&self) {}
        fn on_option_added(&self, _index: usize) {
            self.added.set(self.added.get() + 1);
        }
        fn on_option_removed(&self, _index: usize) {}
        fn on_option_updated(&self, _index: usize) {}
        fn on_adapter_enabled_changed(&self, enabled: bool) {
            self.enabled.set(enabled);
        }
        fn on_refresh_state_changed(&self, _refreshing: bool) {}
    }

    #[test]
    fn view_is_registered_and_cleared() {
        let mut c = Plain::new("t");
        assert!(c.view().is_none());

        let view = Rc::new(CountingView {
            added: Cell::new(0),
            enabled: Cell::new(false),
        });
        let as_dyn: Rc<dyn ChooserView> = view.clone();
        c.set_view(Some(Rc::downgrade(&as_dyn)));
        let got = c.view().expect("the view is registered");
        got.on_option_added(0);
        got.on_adapter_enabled_changed(true);
        assert_eq!(view.added.get(), 1);
        assert!(view.enabled.get());

        c.set_view(None);
        assert!(c.view().is_none());
    }

    #[test]
    fn dropped_view_is_not_returned() {
        let mut c = Plain::new("t");
        let view: Rc<dyn ChooserView> = Rc::new(CountingView {
            added: Cell::new(0),
            enabled: Cell::new(false),
        });
        c.set_view(Some(Rc::downgrade(&view)));
        assert!(c.view().is_some());
        drop(view);
        assert!(c.view().is_none());
    }

    #[test]
    fn set_title_for_testing_replaces_the_title() {
        let mut c = Plain::new("old");
        c.base_mut().set_title_for_testing(text("new"));
        assert_eq!(c.get_title(), text("new"));
    }
}
