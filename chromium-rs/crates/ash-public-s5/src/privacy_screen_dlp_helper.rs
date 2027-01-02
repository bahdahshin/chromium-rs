// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/privacy_screen_dlp_helper.h` and `.cc`: the privacy screen
//! enforcement for Data Leak Protection.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use crate::singleton::{self, Registration};

thread_local! {
    static INSTANCE: RefCell<Option<Weak<dyn PrivacyScreenDlpHelper>>> =
        const { RefCell::new(None) };
}

/// `ash::PrivacyScreenDlpHelper`.
pub trait PrivacyScreenDlpHelper {
    /// Whether the privacy screen is supported by the device.
    fn is_supported(&self) -> bool;

    /// Sets the privacy screen enforcement because of Data Leak Protection.
    fn set_enforced(&self, enforced: bool);
}

impl dyn PrivacyScreenDlpHelper {
    /// `PrivacyScreenDlpHelper::Get()`. The C++ `DCHECK` that an instance exists
    /// becomes the `None` result.
    pub fn get() -> Option<Rc<dyn PrivacyScreenDlpHelper>> {
        singleton::current(&INSTANCE)
    }
}

/// Registers `helper` as the singleton of this thread.
///
/// # Panics
///
/// Panics if another helper of this thread is still registered.
pub fn register(
    helper: &Rc<dyn PrivacyScreenDlpHelper>,
) -> Registration<dyn PrivacyScreenDlpHelper> {
    singleton::register(&INSTANCE, helper)
}
