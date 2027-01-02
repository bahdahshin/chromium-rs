// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/emoji/emoji_panel_helper.{h,cc}`, and of the ChromeOS
//! functions of the header from `emoji_panel_helper_chromeos.cc`, which are in
//! the [`chromeos`] module.
//!
//! The emoji panel is not supported on Linux: [`is_emoji_panel_supported`] and
//! [`show_emoji_panel`] are the Linux versions. ChromeOS builds the other two
//! functions of the pair, which ask a callback that the embedder registers.

/// `IsEmojiPanelSupported`: the emoji panel is never supported here.
pub fn is_emoji_panel_supported() -> bool {
    false
}

/// `ShowEmojiPanel`: does nothing, because the panel is not supported.
pub fn show_emoji_panel() {}

/// `EmojiPickerCategory` (ChromeOS).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmojiPickerCategory {
    Emojis,
    Symbols,
    Emoticons,
    Gifs,
}

/// `EmojiPickerFocusBehavior` (ChromeOS).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmojiPickerFocusBehavior {
    OnlyShowWhenFocused,
    AlwaysShow,
}

/// `EmojiKeyboardCallback` (ChromeOS): called with the category, the focus
/// behaviour and the initial query.
pub type EmojiKeyboardCallback =
    std::rc::Rc<dyn Fn(EmojiPickerCategory, EmojiPickerFocusBehavior, &str)>;

/// The ChromeOS functions of the emoji panel. The callbacks are per thread, as
/// the C++ callbacks are per process.
pub mod chromeos {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::{EmojiKeyboardCallback, EmojiPickerCategory, EmojiPickerFocusBehavior};

    /// `base::RepeatingClosure` for the tablet mode emoji keyboard.
    pub type TabletModeEmojiKeyboardCallback = Rc<dyn Fn()>;

    thread_local! {
        static SHOW_EMOJI_KEYBOARD_CALLBACK: RefCell<Option<EmojiKeyboardCallback>> =
            const { RefCell::new(None) };
        static TABLET_MODE_SHOW_EMOJI_KEYBOARD_CALLBACK: RefCell<Option<TabletModeEmojiKeyboardCallback>> =
            const { RefCell::new(None) };
    }

    /// `IsEmojiPanelSupported` (ChromeOS): a callback is registered.
    pub fn is_emoji_panel_supported() -> bool {
        SHOW_EMOJI_KEYBOARD_CALLBACK.with(|callback| callback.borrow().is_some())
    }

    /// `ShowEmojiPanel` (ChromeOS): shows the emoji category, only when focused.
    ///
    /// # Panics
    ///
    /// Panics if no callback is registered (`CHECK`).
    pub fn show_emoji_panel() {
        show_emoji_panel_in_specific_mode(
            EmojiPickerCategory::Emojis,
            EmojiPickerFocusBehavior::OnlyShowWhenFocused,
            "",
        );
    }

    /// `ShowEmojiPanelInSpecificMode`: shows `category` with `initial_query`.
    ///
    /// # Panics
    ///
    /// Panics if no callback is registered (`CHECK`).
    pub fn show_emoji_panel_in_specific_mode(
        category: EmojiPickerCategory,
        focus_behavior: EmojiPickerFocusBehavior,
        initial_query: &str,
    ) {
        // The callback is cloned out first, so that it may register another one.
        let callback = SHOW_EMOJI_KEYBOARD_CALLBACK.with(|callback| callback.borrow().clone());
        let Some(callback) = callback else {
            panic!("CHECK(GetShowEmojiKeyboardCallback())");
        };
        callback(category, focus_behavior, initial_query);
    }

    /// `ShowTabletModeEmojiPanel`.
    ///
    /// # Panics
    ///
    /// Panics if no tablet mode callback is registered (`CHECK`).
    pub fn show_tablet_mode_emoji_panel() {
        let callback =
            TABLET_MODE_SHOW_EMOJI_KEYBOARD_CALLBACK.with(|callback| callback.borrow().clone());
        let Some(callback) = callback else {
            panic!("CHECK(GetTabletModeShowEmojiKeyboardCallback())");
        };
        callback();
    }

    /// `SetShowEmojiKeyboardCallback`. `None` removes the callback.
    pub fn set_show_emoji_keyboard_callback(callback: Option<EmojiKeyboardCallback>) {
        SHOW_EMOJI_KEYBOARD_CALLBACK.with(|slot| *slot.borrow_mut() = callback);
    }

    /// `SetTabletModeShowEmojiKeyboardCallback`. `None` removes the callback.
    pub fn set_tablet_mode_show_emoji_keyboard_callback(
        callback: Option<TabletModeEmojiKeyboardCallback>,
    ) {
        TABLET_MODE_SHOW_EMOJI_KEYBOARD_CALLBACK.with(|slot| *slot.borrow_mut() = callback);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn emoji_panel_is_not_supported() {
        assert!(!is_emoji_panel_supported());
        show_emoji_panel();
    }

    #[test]
    fn chromeos_panel_is_supported_only_with_a_callback() {
        chromeos::set_show_emoji_keyboard_callback(None);
        assert!(!chromeos::is_emoji_panel_supported());
        chromeos::set_show_emoji_keyboard_callback(Some(Rc::new(|_, _, _| {})));
        assert!(chromeos::is_emoji_panel_supported());
        chromeos::set_show_emoji_keyboard_callback(None);
        assert!(!chromeos::is_emoji_panel_supported());
    }

    #[test]
    fn chromeos_show_passes_the_arguments() {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let recorded = Rc::clone(&calls);
        chromeos::set_show_emoji_keyboard_callback(Some(Rc::new(move |category, focus, query| {
            recorded
                .borrow_mut()
                .push((category, focus, query.to_string()));
        })));
        chromeos::show_emoji_panel();
        chromeos::show_emoji_panel_in_specific_mode(
            EmojiPickerCategory::Gifs,
            EmojiPickerFocusBehavior::AlwaysShow,
            "cat",
        );
        assert_eq!(
            *calls.borrow(),
            vec![
                (
                    EmojiPickerCategory::Emojis,
                    EmojiPickerFocusBehavior::OnlyShowWhenFocused,
                    String::new()
                ),
                (
                    EmojiPickerCategory::Gifs,
                    EmojiPickerFocusBehavior::AlwaysShow,
                    "cat".to_string()
                ),
            ]
        );
        chromeos::set_show_emoji_keyboard_callback(None);
    }

    #[test]
    fn chromeos_tablet_mode_callback_runs() {
        let count = Rc::new(RefCell::new(0));
        let counter = Rc::clone(&count);
        chromeos::set_tablet_mode_show_emoji_keyboard_callback(Some(Rc::new(move || {
            *counter.borrow_mut() += 1;
        })));
        chromeos::show_tablet_mode_emoji_panel();
        assert_eq!(*count.borrow(), 1);
        chromeos::set_tablet_mode_show_emoji_keyboard_callback(None);
    }

    #[test]
    #[should_panic(expected = "CHECK(GetShowEmojiKeyboardCallback())")]
    fn chromeos_show_without_callback_panics() {
        chromeos::set_show_emoji_keyboard_callback(None);
        chromeos::show_emoji_panel();
    }
}
