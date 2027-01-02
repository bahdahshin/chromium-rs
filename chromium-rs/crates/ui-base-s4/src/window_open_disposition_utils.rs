// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/window_open_disposition_utils.{h,cc}`.
//!
//! Only the Linux and ChromeOS branch is ported: the Apple branch, where the
//! Command key opens tabs, is left out.

use chromium_mojom::ui::base::mojom::window_open_disposition::WindowOpenDisposition;
use ui_events_s1::event_constants::{
    EventFlags, EF_ALT_DOWN, EF_COMMAND_DOWN, EF_CONTROL_DOWN, EF_MIDDLE_MOUSE_BUTTON,
    EF_SHIFT_DOWN,
};

/// Returns the disposition of a click, given which buttons and keys were down.
/// Without a modifier, the result is `disposition_for_current_tab`.
pub fn disposition_from_click(
    middle_button: bool,
    alt_key: bool,
    ctrl_key: bool,
    meta_key: bool,
    shift_key: bool,
    disposition_for_current_tab: WindowOpenDisposition,
) -> WindowOpenDisposition {
    // Not on Apple: the Control key and the middle button open new tabs.
    let new_tab_modifier = middle_button || ctrl_key;
    let split_view_modifier = ctrl_key;
    // `meta_key` is the Command key, which only Apple uses for this.
    let _ = meta_key;

    if split_view_modifier && alt_key && !shift_key {
        return WindowOpenDisposition::kNewSplitView;
    }
    if new_tab_modifier {
        return if shift_key {
            WindowOpenDisposition::kNewForegroundTab
        } else {
            WindowOpenDisposition::kNewBackgroundTab
        };
    }
    if shift_key {
        return WindowOpenDisposition::kNewWindow;
    }
    if alt_key {
        return WindowOpenDisposition::kSaveToDisk;
    }
    disposition_for_current_tab
}

/// Like [`disposition_from_click`], with the buttons and keys taken from
/// `event_flags`.
pub fn disposition_from_event_flags(
    event_flags: EventFlags,
    disposition_for_current_tab: WindowOpenDisposition,
) -> WindowOpenDisposition {
    disposition_from_click(
        event_flags & EF_MIDDLE_MOUSE_BUTTON != 0,
        event_flags & EF_ALT_DOWN != 0,
        event_flags & EF_CONTROL_DOWN != 0,
        event_flags & EF_COMMAND_DOWN != 0,
        event_flags & EF_SHIFT_DOWN != 0,
        disposition_for_current_tab,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const CURRENT: WindowOpenDisposition = WindowOpenDisposition::kCurrentTab;

    #[test]
    fn plain_click_keeps_current_tab() {
        assert_eq!(
            disposition_from_click(false, false, false, false, false, CURRENT),
            CURRENT
        );
    }

    #[test]
    fn ctrl_alt_opens_split_view() {
        assert_eq!(
            disposition_from_click(false, true, true, false, false, CURRENT),
            WindowOpenDisposition::kNewSplitView
        );
    }

    #[test]
    fn ctrl_alt_shift_is_not_split_view() {
        assert_eq!(
            disposition_from_click(false, true, true, false, true, CURRENT),
            WindowOpenDisposition::kNewForegroundTab
        );
    }

    #[test]
    fn middle_button_and_ctrl_open_tabs() {
        assert_eq!(
            disposition_from_click(true, false, false, false, false, CURRENT),
            WindowOpenDisposition::kNewBackgroundTab
        );
        assert_eq!(
            disposition_from_click(false, false, true, false, true, CURRENT),
            WindowOpenDisposition::kNewForegroundTab
        );
    }

    #[test]
    fn shift_opens_window_and_alt_saves() {
        assert_eq!(
            disposition_from_click(false, false, false, false, true, CURRENT),
            WindowOpenDisposition::kNewWindow
        );
        assert_eq!(
            disposition_from_click(false, true, false, false, false, CURRENT),
            WindowOpenDisposition::kSaveToDisk
        );
    }

    #[test]
    fn meta_key_is_ignored_off_apple() {
        assert_eq!(
            disposition_from_click(false, false, false, true, false, CURRENT),
            CURRENT
        );
    }

    #[test]
    fn event_flags_select_the_same_dispositions() {
        assert_eq!(
            disposition_from_event_flags(EF_MIDDLE_MOUSE_BUTTON, CURRENT),
            WindowOpenDisposition::kNewBackgroundTab
        );
        assert_eq!(
            disposition_from_event_flags(EF_COMMAND_DOWN, CURRENT),
            CURRENT
        );
        assert_eq!(
            disposition_from_event_flags(EF_SHIFT_DOWN | EF_ALT_DOWN, CURRENT),
            WindowOpenDisposition::kNewWindow
        );
        assert_eq!(disposition_from_event_flags(0, CURRENT), CURRENT);
    }
}
