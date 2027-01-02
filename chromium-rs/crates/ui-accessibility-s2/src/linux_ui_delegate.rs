// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/linux/linux_ui_delegate.h` and `.cc`.
//!
//! The C++ class registers itself as the process-wide instance in its
//! constructor. Here the instance is held in a thread-local slot, and a
//! `LinuxUiDelegateRegistration` keeps it registered until it is dropped.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use ui_gfx_s1::native_ui_types::AcceleratedWidget;

/// `ui::LinuxUiBackend`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinuxUiBackend {
    Stub,
    X11,
    Wayland,
}

/// `ui::LinuxUiDelegate`.
pub trait LinuxUiDelegate {
    /// `GetBackend()`.
    fn get_backend(&self) -> LinuxUiBackend;

    /// `SetTransientWindowForParent`. Only implemented on X11.
    ///
    /// # Panics
    ///
    /// The default panics, as the C++ `NOTREACHED` does: a platform that does
    /// not implement it must not be asked.
    fn set_transient_window_for_parent(
        &mut self,
        parent: AcceleratedWidget,
        transient: AcceleratedWidget,
    ) {
        let _ = (parent, transient);
        panic!("SetTransientWindowForParent is not implemented on this platform");
    }

    /// `GetX11ScreenNumber()`: the X11 screen number of the windows. It is 0 on
    /// other platforms.
    fn get_x11_screen_number(&self) -> i32 {
        0
    }

    /// `ExportWindowHandle(window_id, callback)`: exports a platform window
    /// handle and passes it to `callback`. The callback gets an empty string if
    /// the export fails or is not supported. It may run synchronously or
    /// asynchronously.
    fn export_window_handle(
        &mut self,
        window_id: AcceleratedWidget,
        callback: Box<dyn FnOnce(String)>,
    );
}

/// A delegate that can be shared between the registration and its callers.
pub type SharedLinuxUiDelegate = Rc<RefCell<dyn LinuxUiDelegate>>;

thread_local! {
    /// `LinuxUiDelegate::instance_`. It does not own the delegate.
    static INSTANCE: RefCell<Option<Weak<RefCell<dyn LinuxUiDelegate>>>> =
        const { RefCell::new(None) };
}

/// `LinuxUiDelegate::GetInstance()`: the registered delegate, if any.
pub fn get_instance() -> Option<SharedLinuxUiDelegate> {
    INSTANCE.with(|instance| instance.borrow().as_ref().and_then(Weak::upgrade))
}

/// The registration of a delegate as the instance. It stands for the C++
/// constructor and destructor of `LinuxUiDelegate`.
pub struct LinuxUiDelegateRegistration {
    delegate: SharedLinuxUiDelegate,
}

impl LinuxUiDelegateRegistration {
    /// `LinuxUiDelegate::LinuxUiDelegate()`: registers `delegate` as the
    /// instance.
    ///
    /// # Panics
    ///
    /// In debug builds, panics if another delegate is registered, as the C++
    /// `DCHECK` does.
    pub fn register(delegate: SharedLinuxUiDelegate) -> Self {
        INSTANCE.with(|instance| {
            let mut slot = instance.borrow_mut();
            debug_assert!(
                slot.as_ref().and_then(Weak::upgrade).is_none(),
                "a LinuxUiDelegate is already registered"
            );
            *slot = Some(Rc::downgrade(&delegate));
        });
        Self { delegate }
    }

    /// The registered delegate.
    pub fn delegate(&self) -> &SharedLinuxUiDelegate {
        &self.delegate
    }
}

impl Drop for LinuxUiDelegateRegistration {
    /// `LinuxUiDelegate::~LinuxUiDelegate()`.
    ///
    /// # Panics
    ///
    /// Panics if the registered instance is not this delegate, as the C++
    /// `CHECK_EQ` does.
    fn drop(&mut self) {
        INSTANCE.with(|instance| {
            let mut slot = instance.borrow_mut();
            let current = slot.as_ref().and_then(Weak::upgrade);
            assert!(
                current.is_some_and(|current| Rc::ptr_eq(&current, &self.delegate)),
                "the registered LinuxUiDelegate is not this one"
            );
            *slot = None;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct StubDelegate;

    impl LinuxUiDelegate for StubDelegate {
        fn get_backend(&self) -> LinuxUiBackend {
            LinuxUiBackend::Stub
        }

        fn export_window_handle(
            &mut self,
            _window_id: AcceleratedWidget,
            callback: Box<dyn FnOnce(String)>,
        ) {
            callback(String::new());
        }
    }

    #[test]
    fn registration_is_the_instance_until_dropped() {
        assert!(get_instance().is_none());
        let delegate: SharedLinuxUiDelegate = Rc::new(RefCell::new(StubDelegate));
        let registration = LinuxUiDelegateRegistration::register(delegate);
        let instance = get_instance();
        assert!(instance.is_some());
        assert_eq!(
            instance.map(|d| d.borrow().get_backend()),
            Some(LinuxUiBackend::Stub)
        );
        assert_eq!(registration.delegate().borrow().get_x11_screen_number(), 0);
        drop(registration);
        assert!(get_instance().is_none());
    }

    #[test]
    fn export_reports_an_empty_handle() {
        let mut delegate = StubDelegate;
        let result = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&result);
        delegate.export_window_handle(1, Box::new(move |handle| *sink.borrow_mut() = Some(handle)));
        assert_eq!(result.borrow().as_deref(), Some(""));
    }
}
