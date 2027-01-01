// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tells listeners when the native focus moves between views,
//! `views::NativeViewFocusManager` and its listener
//! (`ui/views/focus/native_view_focus_manager.h` and `.cc`).

use std::cell::RefCell;
use std::rc::Rc;

use ui_gfx_s1::native_ui_types::NativeView;

/// Receives native focus changes. Listeners are shared, so the methods take
/// `&self`.
pub trait NativeViewFocusChangeListener {
    /// Called before the native focus changes. `focused_now` is `None` when
    /// focus is lost.
    fn on_native_focus_changed(&self, focused_now: Option<NativeView<()>>);
}

thread_local! {
    static INSTANCE: Rc<RefCell<NativeViewFocusManager>> =
        Rc::new(RefCell::new(NativeViewFocusManager::new()));
}

/// Keeps the listeners and the on/off switch for notifications.
///
/// The C++ singleton is one per process and is used on the UI thread, so it
/// is one per thread here.
pub struct NativeViewFocusManager {
    focus_change_listeners: Vec<Rc<dyn NativeViewFocusChangeListener>>,
    enabled: bool,
}

impl Default for NativeViewFocusManager {
    /// Notifications are on, as in the C++ constructor.
    fn default() -> Self {
        Self::new()
    }
}

impl NativeViewFocusManager {
    fn new() -> Self {
        Self {
            focus_change_listeners: Vec::new(),
            enabled: true,
        }
    }

    /// Returns the instance of this thread. It is created on first use.
    pub fn get_instance() -> Rc<RefCell<NativeViewFocusManager>> {
        INSTANCE.with(Rc::clone)
    }

    /// Adds `listener` to the active listeners. Adding the same listener
    /// twice keeps it once, as the observer list does.
    pub fn add_focus_change_listener(&mut self, listener: Rc<dyn NativeViewFocusChangeListener>) {
        if !self.has_listener(&listener) {
            self.focus_change_listeners.push(listener);
        }
    }

    /// Removes `listener` from the active listeners. Does nothing if it is
    /// not there.
    pub fn remove_focus_change_listener(
        &mut self,
        listener: &Rc<dyn NativeViewFocusChangeListener>,
    ) {
        self.focus_change_listeners
            .retain(|l| !Rc::ptr_eq(l, listener));
    }

    fn has_listener(&self, listener: &Rc<dyn NativeViewFocusChangeListener>) -> bool {
        self.focus_change_listeners
            .iter()
            .any(|l| Rc::ptr_eq(l, listener))
    }

    /// Turns notifications on for the listeners.
    pub fn enable_notifications(&mut self) {
        self.enabled = true;
    }

    /// Turns notifications off, so that listeners are not told of focus
    /// changes.
    pub fn disable_notifications(&mut self) {
        self.enabled = false;
    }

    /// Tells the listeners that native focus moved. `focused_now` is `None`
    /// when focus is lost. Nothing is sent while notifications are off.
    ///
    /// The manager is not borrowed while a listener runs, so a listener can
    /// add or remove listeners. A listener removed by an earlier listener in
    /// the same call is not told, and one added during the call is not told
    /// either.
    pub fn on_native_focus_changed(
        this: &RefCell<NativeViewFocusManager>,
        focused_now: Option<NativeView<()>>,
    ) {
        let listeners = {
            let manager = this.borrow();
            if !manager.enabled {
                return;
            }
            manager.focus_change_listeners.clone()
        };
        for listener in listeners {
            if !this.borrow().has_listener(&listener) {
                continue;
            }
            listener.on_native_focus_changed(focused_now);
        }
    }
}

/// Turns notifications off while it is alive, and on again when dropped.
pub struct AutoNativeNotificationDisabler {
    manager: Rc<RefCell<NativeViewFocusManager>>,
}

impl AutoNativeNotificationDisabler {
    /// Turns the notifications of the instance off.
    pub fn new() -> Self {
        let manager = NativeViewFocusManager::get_instance();
        manager.borrow_mut().disable_notifications();
        Self { manager }
    }
}

impl Default for AutoNativeNotificationDisabler {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for AutoNativeNotificationDisabler {
    fn drop(&mut self) {
        self.manager.borrow_mut().enable_notifications();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Recorder {
        seen: RefCell<Vec<Option<NativeView<()>>>>,
    }

    impl NativeViewFocusChangeListener for Recorder {
        fn on_native_focus_changed(&self, focused_now: Option<NativeView<()>>) {
            self.seen.borrow_mut().push(focused_now);
        }
    }

    fn view(address: usize) -> NativeView<()> {
        NativeView::<()>::from_address(address)
    }

    #[test]
    fn listeners_are_told_and_can_be_removed() {
        let manager = RefCell::new(NativeViewFocusManager::new());
        let recorder = Rc::new(Recorder::default());
        let listener: Rc<dyn NativeViewFocusChangeListener> = recorder.clone();
        manager
            .borrow_mut()
            .add_focus_change_listener(listener.clone());
        // Adding the same listener again does not add it twice.
        manager
            .borrow_mut()
            .add_focus_change_listener(listener.clone());

        NativeViewFocusManager::on_native_focus_changed(&manager, Some(view(7)));
        NativeViewFocusManager::on_native_focus_changed(&manager, None);
        assert_eq!(*recorder.seen.borrow(), vec![Some(view(7)), None]);

        manager.borrow_mut().remove_focus_change_listener(&listener);
        NativeViewFocusManager::on_native_focus_changed(&manager, Some(view(8)));
        assert_eq!(recorder.seen.borrow().len(), 2);
    }

    #[test]
    fn default_has_notifications_on() {
        let manager = RefCell::new(NativeViewFocusManager::default());
        let recorder = Rc::new(Recorder::default());
        manager
            .borrow_mut()
            .add_focus_change_listener(recorder.clone());
        NativeViewFocusManager::on_native_focus_changed(&manager, Some(view(2)));
        assert_eq!(*recorder.seen.borrow(), vec![Some(view(2))]);
    }

    #[test]
    fn disabled_notifications_are_not_sent() {
        let manager = RefCell::new(NativeViewFocusManager::new());
        let recorder = Rc::new(Recorder::default());
        manager
            .borrow_mut()
            .add_focus_change_listener(recorder.clone());
        manager.borrow_mut().disable_notifications();
        NativeViewFocusManager::on_native_focus_changed(&manager, Some(view(1)));
        assert!(recorder.seen.borrow().is_empty());
        manager.borrow_mut().enable_notifications();
        NativeViewFocusManager::on_native_focus_changed(&manager, Some(view(1)));
        assert_eq!(recorder.seen.borrow().len(), 1);
    }

    #[test]
    fn auto_disabler_turns_notifications_off_until_dropped() {
        let manager = NativeViewFocusManager::get_instance();
        let recorder = Rc::new(Recorder::default());
        manager
            .borrow_mut()
            .add_focus_change_listener(recorder.clone());
        {
            let _disabler = AutoNativeNotificationDisabler::new();
            NativeViewFocusManager::on_native_focus_changed(&manager, Some(view(3)));
            assert!(recorder.seen.borrow().is_empty());
        }
        NativeViewFocusManager::on_native_focus_changed(&manager, Some(view(3)));
        assert_eq!(*recorder.seen.borrow(), vec![Some(view(3))]);
    }
}
