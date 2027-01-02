// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/webui/print_management/backend/print_management_handler.{h,cc}`.
//!
//! The mojom interface `chromeos.printing.printing_manager.mojom.PrintManagementHandler`
//! is not generated into `chromium-mojom`, so the interface is the trait
//! [`PrintManagementHandlerInterface`] here, and [`LaunchSource`] is its enum.
//!
//! The mojo receiver holds only a `Weak` pointer to the handler, so the
//! handler and its pipe do not keep each other alive.

use std::cell::RefCell;
use std::marker::PhantomData;
use std::rc::{Rc, Weak};

use chromeos_ash_s38::settings_app_manager::{self, OpenParams, SettingsAppManager};
use chromium_base::metrics::Histograms;
use chromium_mojom::bindings::{PendingReceiver, Receiver};
use components_user_manager_s1::user::User;

/// `kPrintingDetailsSubpagePath` of `ash/webui/settings/public/constants/routes.mojom`.
pub const PRINTING_DETAILS_SUBPAGE_PATH: &str = "cupsPrinters";

/// `RecordGetPrintJobsRequestDuration()`: the histogram of the time that a
/// print jobs request takes.
const RECORD_REQUEST_DURATION_METRIC: &str = "Printing.PrintManagement.GetPrintJobsRequestDuration";

/// `LaunchPrinterSettings()`: the histogram of the button that launched the settings.
const RECORD_USER_ACTION_METRIC: &str = "ChromeOS.PrintManagement.PrinterSettingsLaunchSource";

/// `chromeos.printing.printing_manager.mojom.LaunchSource`. The values are the
/// mojom enum values, which the histogram records.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaunchSource {
    /// Button displayed in Print Management when there are no print jobs.
    EmptyStateButton = 0,
    /// Button displayed in Print Management when there are ongoing or historical
    /// print jobs.
    HeaderButton = 1,
}

/// The mojom interface `PrintManagementHandler`, which the handler implements.
pub trait PrintManagementHandlerInterface {
    /// Opens OS Settings to the Printer settings subpage. `source` is used to
    /// record the user's action.
    fn launch_printer_settings(&self, source: LaunchSource);

    /// Records the length of time in milliseconds for a print jobs request.
    fn record_get_print_jobs_request_duration(&self, duration: u32);
}

/// `ash::printing::printing_manager::PrintManagementHandler`.
///
/// `S` is the setting type of the settings app manager, which is
/// `chromeos::settings::mojom::Setting` in the browser.
pub struct PrintManagementHandler<S: 'static> {
    /// The user, which the settings are opened for.
    user: Rc<User>,
    /// The histograms that the `UmaHistogram*` calls record into.
    histograms: Histograms,
    /// `receiver_`: the mojo receiver, bound by `bind_interface`.
    receiver: RefCell<Option<Receiver<dyn PrintManagementHandlerInterface>>>,
    setting: PhantomData<fn() -> S>,
}

impl<S: 'static> PrintManagementHandler<S> {
    /// The constructor. `user` must be the user that the settings are opened
    /// for.
    pub fn new(user: Rc<User>, histograms: Histograms) -> Rc<Self> {
        Rc::new(Self {
            user,
            histograms,
            receiver: RefCell::new(None),
            setting: PhantomData,
        })
    }

    /// `BindInterface()`: resets the receiver, and binds it to this handler.
    pub fn bind_interface(
        self: &Rc<Self>,
        receiver: PendingReceiver<dyn PrintManagementHandlerInterface>,
    ) {
        // The old receiver is dropped outside the borrow, as its drop closes the pipe.
        let previous = self.receiver.replace(None);
        drop(previous);
        let target: Rc<dyn PrintManagementHandlerInterface> =
            Rc::new(ReceiverTarget(Rc::downgrade(self)));
        let bound = receiver.bind(target);
        *self.receiver.borrow_mut() = Some(bound);
    }
}

impl<S: 'static> PrintManagementHandlerInterface for PrintManagementHandler<S> {
    /// `LaunchPrinterSettings()`: opens the printing subpage of the settings for
    /// the user, and records the source.
    ///
    /// # Panics
    ///
    /// Panics if no settings app manager is alive, as the C++ `Get()` CHECKs.
    fn launch_printer_settings(&self, source: LaunchSource) {
        let manager: Rc<dyn SettingsAppManager<S>> = settings_app_manager::get_instance::<S>()
            .unwrap_or_else(|| panic!("SettingsAppManager::Get() needs an instance"));
        manager.open(
            &self.user,
            OpenParams {
                sub_page: PRINTING_DETAILS_SUBPAGE_PATH,
                ..OpenParams::default()
            },
        );

        // Record launch triggered by pressing button in header or empty state.
        self.histograms
            .record(RECORD_USER_ACTION_METRIC, source as i64);
    }

    fn record_get_print_jobs_request_duration(&self, duration: u32) {
        self.histograms
            .record(RECORD_REQUEST_DURATION_METRIC, i64::from(duration));
    }
}

/// The target of the mojo receiver. It passes each call on to the handler, if
/// the handler is still alive.
struct ReceiverTarget<S: 'static>(Weak<PrintManagementHandler<S>>);

impl<S: 'static> PrintManagementHandlerInterface for ReceiverTarget<S> {
    fn launch_printer_settings(&self, source: LaunchSource) {
        if let Some(handler) = self.0.upgrade() {
            handler.launch_printer_settings(source);
        }
    }

    fn record_get_print_jobs_request_duration(&self, duration: u32) {
        if let Some(handler) = self.0.upgrade() {
            handler.record_get_print_jobs_request_duration(duration);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_user_manager_s1::account_id::AccountId;
    use components_user_manager_s1::user_type::UserType;
    use google_apis_gaia_s1::gaia_id::GaiaId;
    use std::cell::Cell;

    /// The setting type of the tests. The tests open no setting.
    type TestSetting = ();

    /// `FakeSettingsAppManager`: records each call to `open`.
    #[derive(Default)]
    struct FakeSettingsAppManager {
        open_count: Cell<i32>,
        /// The user of the last call, as a pointer, which is compared as the
        /// C++ test compares pointers.
        last_opened_user: Cell<Option<*const User>>,
        last_sub_page: RefCell<String>,
    }

    impl SettingsAppManager<TestSetting> for FakeSettingsAppManager {
        fn open(&self, user: &User, params: OpenParams<'_, TestSetting>) {
            self.open_count.set(self.open_count.get() + 1);
            self.last_opened_user.set(Some(std::ptr::from_ref(user)));
            *self.last_sub_page.borrow_mut() = params.sub_page.to_string();
        }
    }

    /// The test fixture: a user, the fake settings app manager, which is the
    /// instance of this thread, and the handler.
    struct Fixture {
        user: Rc<User>,
        settings_app_manager: Rc<FakeSettingsAppManager>,
        // Kept alive, so that the instance stays registered.
        _manager_instance: Rc<dyn SettingsAppManager<TestSetting>>,
        handler: Rc<PrintManagementHandler<TestSetting>>,
        histograms: Histograms,
    }

    impl Fixture {
        fn new() -> Self {
            let account_id = AccountId::from_user_email_gaia_id(
                "user1test@gmail.com",
                GaiaId::new("111".to_string()),
            );
            let user = Rc::new(User::new(&account_id, UserType::Regular, None));
            let settings_app_manager = Rc::new(FakeSettingsAppManager::default());
            let manager_instance: Rc<dyn SettingsAppManager<TestSetting>> =
                settings_app_manager.clone();
            settings_app_manager::register_instance(&manager_instance);
            let histograms = Histograms::default();
            let handler = PrintManagementHandler::new(user.clone(), histograms.clone());
            Self {
                user,
                settings_app_manager,
                _manager_instance: manager_instance,
                handler,
                histograms,
            }
        }
    }

    /// Verifies handler opens printer settings for the associated user.
    #[test]
    fn launch_printer_settings_opens_settings() {
        let fixture = Fixture::new();
        assert_eq!(0, fixture.settings_app_manager.open_count.get());

        fixture
            .handler
            .launch_printer_settings(LaunchSource::EmptyStateButton);

        assert_eq!(1, fixture.settings_app_manager.open_count.get());
        assert_eq!(
            Some(std::ptr::from_ref(fixture.user.as_ref())),
            fixture.settings_app_manager.last_opened_user.get()
        );
        assert_eq!(
            PRINTING_DETAILS_SUBPAGE_PATH,
            fixture.settings_app_manager.last_sub_page.borrow().as_str()
        );
    }

    /// Verifies handler records expected metrics when launch printer settings
    /// called.
    #[test]
    fn launch_printer_settings_triggers_metric() {
        let fixture = Fixture::new();
        let empty_state = LaunchSource::EmptyStateButton as i64;
        let header = LaunchSource::HeaderButton as i64;
        assert_eq!(
            0,
            fixture
                .histograms
                .count(RECORD_USER_ACTION_METRIC, empty_state)
        );
        assert_eq!(
            0,
            fixture.histograms.count(RECORD_USER_ACTION_METRIC, header)
        );

        // Simulate launch from empty state 'manage printers' button.
        fixture
            .handler
            .launch_printer_settings(LaunchSource::EmptyStateButton);

        assert_eq!(
            1,
            fixture
                .histograms
                .count(RECORD_USER_ACTION_METRIC, empty_state)
        );
        assert_eq!(
            0,
            fixture.histograms.count(RECORD_USER_ACTION_METRIC, header)
        );

        // Simulate launch from header 'manage printers' button.
        fixture
            .handler
            .launch_printer_settings(LaunchSource::HeaderButton);

        assert_eq!(
            1,
            fixture
                .histograms
                .count(RECORD_USER_ACTION_METRIC, empty_state)
        );
        assert_eq!(
            1,
            fixture.histograms.count(RECORD_USER_ACTION_METRIC, header)
        );
    }
}
