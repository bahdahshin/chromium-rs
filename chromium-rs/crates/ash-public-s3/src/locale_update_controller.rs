// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/locale_update_controller.h` and `.cc`.

use std::rc::Rc;

/// The locale info that the system tray locale detailed view shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocaleInfo {
    /// The ISO code of the locale.
    pub iso_code: String,
    /// The display name of the locale.
    pub display_name: String,
}

impl LocaleInfo {
    pub fn new(iso_code: String, display_name: String) -> Self {
        Self {
            iso_code,
            display_name,
        }
    }
}

/// The response that `LocaleUpdateController::OnLocaleChanged` gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocaleNotificationResult {
    Accept,
    Revert,
}

/// Observes the locale changes.
pub trait LocaleChangeObserver {
    /// Called when the locale changes.
    fn on_locale_changed(&self);
}

/// Used by Chrome to notify the locale change events.
pub trait LocaleUpdateController {
    /// Called when the system locale changes, and the user should be told.
    /// Used during OOBE, or at login when the preferred locale of the user
    /// does not match the locale of the login screen.
    fn on_locale_changed(&self);

    /// Called when the locale changes in a user session, for example by sync.
    /// This shows a notification that asks the user to confirm the change.
    /// `callback` runs when the user accepts or rejects the change.
    fn confirm_locale_change(
        &self,
        current_locale: &str,
        from_locale: &str,
        to_locale: &str,
        callback: Box<dyn FnOnce(LocaleNotificationResult)>,
    );

    fn add_observer(&self, observer: &Rc<dyn LocaleChangeObserver>);

    fn remove_observer(&self, observer: &Rc<dyn LocaleChangeObserver>);
}

interface_singleton!(LocaleUpdateController, INSTANCE, debug_assert);
