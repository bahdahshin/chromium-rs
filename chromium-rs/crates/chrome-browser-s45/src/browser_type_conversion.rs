// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/browser_delegate/browser_type_conversion.{h,cc}`.

use chrome_browser_s8::ui::browser_window::public::browser_window_interface::BrowserWindowType;
use chromeos_ash_s10::browser_type::BrowserType;

/// `ash::ToInternalBrowserType`.
///
/// # Panics
///
/// Panics for `BrowserType::Other`, like the `NOTREACHED()` of the C++.
#[must_use]
pub fn to_internal_browser_type(browser_type: BrowserType) -> BrowserWindowType {
    match browser_type {
        BrowserType::App => BrowserWindowType::App,
        BrowserType::AppPopup => BrowserWindowType::AppPopup,
        BrowserType::DevTools => BrowserWindowType::Devtools,
        BrowserType::Normal => BrowserWindowType::Normal,
        BrowserType::Popup => BrowserWindowType::Popup,
        BrowserType::Other => panic!("BrowserType::Other has no internal browser type"),
    }
}

/// `ash::FromInternalBrowserType`. Every type that has no `BrowserType`
/// (`TYPE_FLOATING`) gives `BrowserType::Other`.
#[must_use]
pub fn from_internal_browser_type(internal_type: BrowserWindowType) -> BrowserType {
    match internal_type {
        BrowserWindowType::App => BrowserType::App,
        BrowserWindowType::AppPopup => BrowserType::AppPopup,
        BrowserWindowType::Devtools => BrowserType::DevTools,
        BrowserWindowType::Normal => BrowserType::Normal,
        BrowserWindowType::Popup => BrowserType::Popup,
        BrowserWindowType::Floating => BrowserType::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_every_ash_type_but_other() {
        for browser_type in [
            BrowserType::App,
            BrowserType::AppPopup,
            BrowserType::DevTools,
            BrowserType::Normal,
            BrowserType::Popup,
        ] {
            assert_eq!(
                from_internal_browser_type(to_internal_browser_type(browser_type)),
                browser_type
            );
        }
    }

    #[test]
    fn floating_windows_are_other() {
        assert_eq!(
            from_internal_browser_type(BrowserWindowType::Floating),
            BrowserType::Other
        );
    }

    #[test]
    #[should_panic(expected = "no internal browser type")]
    fn other_has_no_internal_type() {
        let _ = to_internal_browser_type(BrowserType::Other);
    }
}
