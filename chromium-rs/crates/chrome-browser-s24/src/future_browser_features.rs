// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Glic's forwarding helpers over the browser window interface.
//!
//! Port of `chrome/browser/glic/common/future_browser_features.h`. Each helper
//! forwards to the method of [`BrowserWindowInterface`]. The C++ functions
//! take a raw `BrowserWindowInterface*`. The Rust functions take a reference,
//! which cannot be null, so the C++ null checks of the pointer are not needed.
//! The one helper that takes a nullable pointer is
//! [`get_browser_window_interface_weak_ptr`], which takes an `Option`.
//!
//! Each C++ helper has an `#else` branch for Android (`BUILDFLAG(IS_ANDROID)`),
//! which is not compiled on Linux or ChromeOS, so the Android branches are not
//! ported.

use std::rc::Weak;

use chrome_browser_s8::ui::browser_window::public::browser_window_interface::{
    ActiveTabChangeCallback, BrowserDidCloseCallback, BrowserWindowInterface,
};
use chromium_base::observers::Subscription;

/// `RegisterBrowserDidClose(browser_window, callback)`. The callback is
/// removed when the returned subscription is dropped.
pub fn register_browser_did_close<B>(
    browser_window: &B,
    callback: BrowserDidCloseCallback<B>,
) -> Subscription
where
    B: BrowserWindowInterface,
{
    browser_window.register_browser_did_close(callback)
}

/// `RegisterActiveTabDidChange(browser_window, callback)`.
pub fn register_active_tab_did_change<B>(
    browser_window: &B,
    callback: ActiveTabChangeCallback<B>,
) -> Subscription
where
    B: BrowserWindowInterface,
{
    browser_window.register_active_tab_did_change(callback)
}

/// `IsActive(browser_window)`.
pub fn is_active<B>(browser_window: &B) -> bool
where
    B: BrowserWindowInterface,
{
    browser_window.is_active()
}

/// `GetBrowserWindowInterfaceWeakPtr(browser_window)`: a weak pointer to the
/// window, or an empty one when `browser_window` is null.
pub fn get_browser_window_interface_weak_ptr<B>(browser_window: Option<&B>) -> Weak<B>
where
    B: BrowserWindowInterface,
{
    match browser_window {
        Some(browser_window) => browser_window.get_weak_ptr(),
        None => Weak::new(),
    }
}
