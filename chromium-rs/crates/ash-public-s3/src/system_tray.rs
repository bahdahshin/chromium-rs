// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/system_tray.h`.

use std::rc::Rc;

use crate::locale_update_controller::LocaleInfo;

/// The public interface to control the system tray bubble in ash. The types
/// that the tray shares with Chrome are associated types, which Chrome
/// chooses.
pub trait SystemTray {
    /// The client interface in the browser.
    type SystemTrayClient: ?Sized;
    /// The Phone Hub manager.
    type PhoneHubManager: ?Sized;
    /// Device enterprise information, shown as a menu item.
    type DeviceEnterpriseInfo;
    /// The state of the relaunch notification policy.
    type RelaunchNotificationState;
    /// How critical a software update is.
    type UpdateSeverity;
    /// The state of a deferred update.
    type DeferredUpdateState;

    /// Sets the client interface in the browser.
    fn set_client(&self, client: Rc<Self::SystemTrayClient>);

    /// Sets whether the tray on the primary display is enabled. When it is
    /// not, an open menu is closed.
    fn set_primary_tray_enabled(&self, enabled: bool);

    /// Sets whether the tray on the primary display is visible.
    fn set_primary_tray_visible(&self, visible: bool);

    /// Sets the clock to 24 hour time when `use_24_hour` is true, and to 12
    /// hour time otherwise.
    fn set_use_24_hour_clock(&self, use_24_hour: bool);

    /// Creates or updates the menu item about enterprise management.
    fn set_device_enterprise_info(&self, device_enterprise_info: &Self::DeviceEnterpriseInfo);

    /// Creates or updates the menu item about enterprise management. The
    /// text is a domain name, such as "foo.com", or an email address. It is
    /// not sanitized, so it must come from a trusted source.
    fn set_enterprise_account_domain_info(&self, account_domain_manager: &str);

    /// Sets the supported UI locales. `current_locale_iso_code` is the locale
    /// that the UI uses now.
    fn set_locale_list(&self, locale_list: Vec<LocaleInfo>, current_locale_iso_code: &str);

    /// Shows an icon in the tray, or a notification in the unified system menu,
    /// saying that a software update is available. It stays until reboot.
    /// `factory_reset_required` is true when the update wipes the device.
    /// `rollback` is true when an admin started a rollback, which wipes the
    /// device too.
    fn show_update_icon(
        &self,
        severity: Self::UpdateSeverity,
        factory_reset_required: bool,
        rollback: bool,
    );

    /// Changes the update notification of the unified system menu, for
    /// example when a relaunch policy makes the update required. The
    /// countdown logic stays in Chrome.
    fn set_relaunch_notification_state(
        &self,
        relaunch_notification_state: &Self::RelaunchNotificationState,
    );

    /// Resets the update state, which hides the update icon and notification.
    /// It is called when a new update starts before the current one is applied.
    fn reset_update_state(&self);

    /// Sets the state of a deferred update: a dialog, or an icon in the tray.
    fn set_update_deferred(&self, state: Self::DeferredUpdateState);

    /// Shows the icon that says an update needs the user's agreement on a
    /// cellular connection when `visible` is true. When it is false, the icon
    /// is hidden, because the user allowed the update over cellular.
    fn set_update_over_cellular_available_icon_visible(&self, visible: bool);

    /// Sets whether the end of life notice is shown in quick settings.
    fn set_show_eol_notice(&self, show: bool);

    /// Sets whether the extended updates support notice is shown in quick
    /// settings.
    fn set_show_extended_updates_notice(&self, show: bool);

    /// Shows the volume slider bubble at the bottom right of the screen.
    fn show_volume_slider_bubble(&self);

    /// Shows the network detailed view bubble at the bottom right of the
    /// primary display.
    fn show_network_detailed_view_bubble(&self);

    /// Provides the Phone Hub functions to the system tray. `None` removes the
    /// manager: the C++ takes a pointer that may be null, and the model passes
    /// it on unchanged.
    fn set_phone_hub_manager(&self, phone_hub_manager: Option<Rc<Self::PhoneHubManager>>);
}
