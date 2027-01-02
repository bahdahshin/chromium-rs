// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui::ShortcutMappingPrefDelegate`: the interface that tells whether the
//! shortcut mapping preference applies. Port of
//! `ui/base/shortcut_mapping_pref_delegate.{h,cc}`.
//!
//! The C++ keeps one instance per process. The delegate holds an `Rc`, which
//! is not `Send`, so the instance is kept per thread.

use std::cell::RefCell;
use std::rc::Rc;

/// The preferences that the shortcut mapping reads.
pub trait ShortcutMappingPrefDelegate {
    /// Returns true if the device is managed by an enterprise.
    fn is_device_enterprise_managed(&self) -> bool;

    /// Returns true if the internationalized shortcut preference is enabled.
    fn is_i18n_shortcut_pref_enabled(&self) -> bool;
}

thread_local! {
    static INSTANCE: RefCell<Option<Rc<dyn ShortcutMappingPrefDelegate>>> = const { RefCell::new(None) };
}

/// Keeps a delegate registered as the instance of this thread until it is
/// dropped. Only one delegate may be registered at a time.
#[must_use = "the delegate is unregistered when this is dropped"]
pub struct ShortcutMappingPrefDelegateRegistration {
    delegate: Rc<dyn ShortcutMappingPrefDelegate>,
}

impl ShortcutMappingPrefDelegateRegistration {
    /// Registers `delegate` as the instance.
    ///
    /// # Panics
    ///
    /// Panics if another delegate is already registered on this thread.
    pub fn new(delegate: Rc<dyn ShortcutMappingPrefDelegate>) -> Self {
        INSTANCE.with(|instance| {
            let mut instance = instance.borrow_mut();
            assert!(instance.is_none(), "a delegate is already registered");
            *instance = Some(Rc::clone(&delegate));
        });
        Self { delegate }
    }

    /// Returns the registered delegate.
    pub fn delegate(&self) -> &Rc<dyn ShortcutMappingPrefDelegate> {
        &self.delegate
    }
}

impl Drop for ShortcutMappingPrefDelegateRegistration {
    fn drop(&mut self) {
        INSTANCE.with(|instance| {
            let mut instance = instance.borrow_mut();
            let is_this = instance
                .as_ref()
                .is_some_and(|registered| Rc::ptr_eq(registered, &self.delegate));
            assert!(is_this, "the registered delegate is not this one");
            *instance = None;
        });
    }
}

/// `ShortcutMappingPrefDelegate::GetInstance()`: the registered delegate of
/// this thread, if there is one.
pub fn get_instance() -> Option<Rc<dyn ShortcutMappingPrefDelegate>> {
    INSTANCE.with(|instance| instance.borrow().clone())
}

/// `ShortcutMappingPrefDelegate::IsInitialized()`.
pub fn is_initialized() -> bool {
    INSTANCE.with(|instance| instance.borrow().is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake {
        managed: bool,
        i18n: bool,
    }

    impl ShortcutMappingPrefDelegate for Fake {
        fn is_device_enterprise_managed(&self) -> bool {
            self.managed
        }
        fn is_i18n_shortcut_pref_enabled(&self) -> bool {
            self.i18n
        }
    }

    #[test]
    fn registers_and_unregisters() {
        assert!(!is_initialized());
        assert!(get_instance().is_none());
        {
            let registration = ShortcutMappingPrefDelegateRegistration::new(Rc::new(Fake {
                managed: true,
                i18n: false,
            }));
            assert!(is_initialized());
            let delegate = get_instance();
            assert!(delegate.is_some_and(|d| d.is_device_enterprise_managed()));
            assert!(!registration.delegate().is_i18n_shortcut_pref_enabled());
        }
        assert!(!is_initialized());
    }
}
