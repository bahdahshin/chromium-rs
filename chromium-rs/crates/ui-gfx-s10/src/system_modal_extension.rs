// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/platform_window/extensions/system_modal_extension.h` and `.cc`: the
//! extension that makes a platform window system modal.
//!
//! The C++ class is pure virtual apart from the destructor, so it is a trait.
//! The extension is stored as a property of the window, as a non-owning
//! handle: see `ui-gfx-s9`'s `platform_window_properties`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use ui_base_s1::class_property::OwnedClassProperty;
use ui_gfx_s9::platform_window_properties::PlatformWindowProperties;

/// `ui::SystemModalExtension`.
pub trait SystemModalExtension {
    /// `SetSystemModal(modal)`.
    fn set_system_modal(&mut self, modal: bool);
}

/// The key of the `SystemModalExtension` property of a window.
static SYSTEM_MODAL_EXTENSION_KEY: OwnedClassProperty<Weak<RefCell<dyn SystemModalExtension>>> =
    OwnedClassProperty::new("SystemModalExtension");

/// `SystemModalExtension::SetSystemModalExtension(window, extension)`: the
/// window keeps a non-owning handle. `None` removes it.
pub fn set_system_modal_extension(
    window: &mut impl PlatformWindowProperties,
    extension: Option<&Rc<RefCell<dyn SystemModalExtension>>>,
) {
    let value = extension.map(|extension| Box::new(Rc::downgrade(extension)));
    window
        .properties_mut()
        .set_owned_property(&SYSTEM_MODAL_EXTENSION_KEY, value);
}

/// `GetSystemModalExtension(window)`. `None` if none is set, or if the
/// extension has been dropped.
pub fn get_system_modal_extension(
    window: &impl PlatformWindowProperties,
) -> Option<Rc<RefCell<dyn SystemModalExtension>>> {
    window
        .properties()
        .get_owned_property(&SYSTEM_MODAL_EXTENSION_KEY)
        .and_then(Weak::upgrade)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ui_base_s1::class_property::PropertyHandler;

    #[derive(Default)]
    struct FakeWindow {
        properties: PropertyHandler,
    }

    impl PlatformWindowProperties for FakeWindow {
        fn properties(&self) -> &PropertyHandler {
            &self.properties
        }

        fn properties_mut(&mut self) -> &mut PropertyHandler {
            &mut self.properties
        }
    }

    /// Records the last value that `set_system_modal` was given.
    struct FakeExtension {
        modal: Rc<RefCell<Option<bool>>>,
    }

    impl SystemModalExtension for FakeExtension {
        fn set_system_modal(&mut self, modal: bool) {
            *self.modal.borrow_mut() = Some(modal);
        }
    }

    fn fake_extension(modal: &Rc<RefCell<Option<bool>>>) -> Rc<RefCell<dyn SystemModalExtension>> {
        Rc::new(RefCell::new(FakeExtension {
            modal: Rc::clone(modal),
        }))
    }

    #[test]
    fn no_extension_is_set_by_default() {
        let window = FakeWindow::default();
        assert!(get_system_modal_extension(&window).is_none());
    }

    #[test]
    fn extension_set_on_window_is_returned_and_works() {
        let mut window = FakeWindow::default();
        let modal = Rc::new(RefCell::new(None));
        let extension = fake_extension(&modal);
        set_system_modal_extension(&mut window, Some(&extension));

        let found = get_system_modal_extension(&window).expect("extension is set");
        assert!(Rc::ptr_eq(&found, &extension));
        found.borrow_mut().set_system_modal(true);
        assert_eq!(*modal.borrow(), Some(true));
    }

    #[test]
    fn setting_none_removes_the_extension() {
        let mut window = FakeWindow::default();
        let extension = fake_extension(&Rc::new(RefCell::new(None)));
        set_system_modal_extension(&mut window, Some(&extension));
        set_system_modal_extension(&mut window, None);
        assert!(get_system_modal_extension(&window).is_none());
    }

    #[test]
    fn dropped_extension_is_not_returned() {
        let mut window = FakeWindow::default();
        {
            let extension = fake_extension(&Rc::new(RefCell::new(None)));
            set_system_modal_extension(&mut window, Some(&extension));
        }
        assert!(get_system_modal_extension(&window).is_none());
    }
}
