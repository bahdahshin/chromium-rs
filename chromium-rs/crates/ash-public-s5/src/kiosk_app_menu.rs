// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/kiosk_app_menu.h` and `.cc`: the menu of the kiosk apps.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use components_user_manager_s1::account_id::AccountId;
use ui_gfx_s1::image_skia::ImageSkia;

use crate::singleton::{self, Registration};

thread_local! {
    static INSTANCE: RefCell<Option<Weak<dyn KioskAppMenu>>> = const { RefCell::new(None) };
}

/// `ash::KioskAppMenuEntry::AppType`. Mirrors `KioskAppType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KioskAppMenuAppType {
    ChromeApp,
    WebApp,
    IsolatedWebApp,
    ArcvmApp,
}

/// `ash::KioskAppMenuEntry`.
#[derive(Clone)]
pub struct KioskAppMenuEntry {
    pub app_type: KioskAppMenuAppType,
    pub account_id: AccountId,
    /// Only present in Chrome apps, `None` in other types.
    pub chrome_app_id: Option<String>,
    /// The name, as UTF-16.
    pub name: Vec<u16>,
    pub icon: ImageSkia,
}

impl KioskAppMenuEntry {
    /// `KioskAppMenuEntry(type, account_id, chrome_app_id, name, icon)`.
    ///
    /// # Panics
    ///
    /// Panics if a `ChromeApp` has no `chrome_app_id`, or another type has one,
    /// as the C++ `CHECK_EQ` does.
    pub fn new(
        app_type: KioskAppMenuAppType,
        account_id: AccountId,
        chrome_app_id: Option<String>,
        name: Vec<u16>,
        icon: ImageSkia,
    ) -> Self {
        let should_have_chrome_app_id = app_type == KioskAppMenuAppType::ChromeApp;
        assert_eq!(should_have_chrome_app_id, chrome_app_id.is_some());
        Self {
            app_type,
            account_id,
            chrome_app_id,
            name,
            icon,
        }
    }
}

/// `ash::KioskAppMenu`.
pub trait KioskAppMenu {
    /// Updates the kiosk app data.
    fn set_kiosk_apps(&self, kiosk_apps: &[KioskAppMenuEntry]);

    /// Configures the callbacks. `launch_app` is called when the user selects
    /// an app from the menu, and `on_show_menu` when the menu is displayed.
    fn configure_kiosk_callbacks(
        &self,
        launch_app: Box<dyn Fn(&KioskAppMenuEntry)>,
        on_show_menu: Box<dyn Fn()>,
    );
}

impl dyn KioskAppMenu {
    /// `KioskAppMenu::Get()`: the singleton of this thread, if registered.
    pub fn get() -> Option<Rc<dyn KioskAppMenu>> {
        singleton::current(&INSTANCE)
    }
}

/// Registers `menu` as the singleton of this thread.
///
/// # Panics
///
/// Panics if another menu of this thread is still registered.
pub fn register(menu: &Rc<dyn KioskAppMenu>) -> Registration<dyn KioskAppMenu> {
    singleton::register(&INSTANCE, menu)
}
