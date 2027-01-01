// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/linux/status_icon_linux.h` and `.cc`.
//!
//! `StatusIconLinux` is an interface with a base class. The base class keeps
//! the delegate, which the C++ holds as a non-owning raw pointer. Here the
//! delegate is a `Weak` pointer, so that neither side keeps the other alive.

use std::rc::{Rc, Weak};

use ui_gfx_s1::image_skia::ImageSkia;

/// `ui::StatusIconLinux::Delegate`.
///
/// The C++ methods that are not `const` are called through a non-const pointer,
/// and the delegate keeps its own state. Here every method takes `&self`, so
/// an implementation uses interior mutability when it needs state.
pub trait StatusIconLinuxDelegate {
    /// `gfx::VectorIcon`.
    type VectorIcon;
    /// `ui::MenuModel`.
    type MenuModel: ?Sized;

    /// `OnClick()`.
    fn on_click(&self);

    /// `HasClickAction()`.
    fn has_click_action(&self) -> bool;

    /// `GetImage()`.
    fn get_image(&self) -> &ImageSkia;

    /// `GetIcon()`: `None` where the C++ returns a null pointer.
    fn get_icon(&self) -> Option<&Self::VectorIcon>;

    /// `GetToolTip()`: UTF-16 text, as in the C++ `std::u16string`.
    fn get_tool_tip(&self) -> &[u16];

    /// `GetMenuModel()`: `None` where the C++ returns a null pointer.
    fn get_menu_model(&self) -> Option<&Self::MenuModel>;

    /// `OnImplInitializationFailed()`. The implementation calls it at most once.
    fn on_impl_initialization_failed(&self);

    /// `OnImplInitializationDelayed()`. It is called at most once by an
    /// implementation that waits until the icon can be shown, for example while
    /// no StatusNotifierWatcher is running. The delegate may show a fallback
    /// icon until `on_impl_initialized` is called.
    fn on_impl_initialization_delayed(&self);

    /// `OnImplInitialized()`. It is called each time the icon is registered.
    fn on_impl_initialized(&self);
}

/// `ui::StatusIconLinux`: the interface that each platform implements.
pub trait StatusIconLinux {
    /// `gfx::VectorIcon`.
    type VectorIcon;
    /// `ui::MenuModel`.
    type MenuModel: ?Sized;
    /// The delegate type, which is the `Delegate` of the icon.
    type Delegate: StatusIconLinuxDelegate<VectorIcon = Self::VectorIcon, MenuModel = Self::MenuModel>
        + ?Sized;

    /// The base class data, which holds the delegate.
    fn base(&self) -> &StatusIconLinuxBase<Self::Delegate>;

    /// The base class data, with the mutable reference.
    fn base_mut(&mut self) -> &mut StatusIconLinuxBase<Self::Delegate>;

    /// `SetImage(image)`.
    fn set_image(&mut self, image: &ImageSkia);

    /// `SetIcon(icon)`.
    fn set_icon(&mut self, icon: &Self::VectorIcon);

    /// `SetToolTip(tool_tip)`.
    fn set_tool_tip(&mut self, tool_tip: &[u16]);

    /// `UpdatePlatformContextMenu(model)`. It is called after `SetContextMenu`,
    /// and the implementation destroys the native context menu first.
    fn update_platform_context_menu(&mut self, model: Option<&Self::MenuModel>);

    /// `RefreshPlatformContextMenu()`: updates the enabled and checked states,
    /// and the dynamic labels. The default does nothing.
    fn refresh_platform_context_menu(&mut self) {}

    /// `OnSetDelegate()`: called after the delegate is set. The default does
    /// nothing.
    fn on_set_delegate(&mut self) {}

    /// `SetDelegate(delegate)`.
    fn set_delegate(&mut self, delegate: Option<Weak<Self::Delegate>>) {
        self.base_mut().delegate = delegate;
        self.on_set_delegate();
    }

    /// `delegate()`: the delegate, if it is still alive.
    fn delegate(&self) -> Option<Rc<Self::Delegate>> {
        self.base().delegate.as_ref().and_then(Weak::upgrade)
    }
}

/// The data of `ui::StatusIconLinux`: `delegate_`.
#[derive(Debug)]
pub struct StatusIconLinuxBase<D: ?Sized> {
    delegate: Option<Weak<D>>,
}

impl<D: ?Sized> Default for StatusIconLinuxBase<D> {
    fn default() -> Self {
        Self { delegate: None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct Delegate {
        clicks: Cell<u32>,
        image: ImageSkia,
        tool_tip: Vec<u16>,
    }

    impl StatusIconLinuxDelegate for Delegate {
        type VectorIcon = u8;
        type MenuModel = str;

        fn on_click(&self) {
            self.clicks.set(self.clicks.get() + 1);
        }
        fn has_click_action(&self) -> bool {
            true
        }
        fn get_image(&self) -> &ImageSkia {
            &self.image
        }
        fn get_icon(&self) -> Option<&u8> {
            None
        }
        fn get_tool_tip(&self) -> &[u16] {
            &self.tool_tip
        }
        fn get_menu_model(&self) -> Option<&str> {
            None
        }
        fn on_impl_initialization_failed(&self) {}
        fn on_impl_initialization_delayed(&self) {}
        fn on_impl_initialized(&self) {}
    }

    struct Icon {
        base: StatusIconLinuxBase<Delegate>,
        set_delegate_calls: u32,
        tool_tip: Vec<u16>,
    }

    impl StatusIconLinux for Icon {
        type VectorIcon = u8;
        type MenuModel = str;
        type Delegate = Delegate;

        fn base(&self) -> &StatusIconLinuxBase<Delegate> {
            &self.base
        }
        fn base_mut(&mut self) -> &mut StatusIconLinuxBase<Delegate> {
            &mut self.base
        }
        fn set_image(&mut self, _image: &ImageSkia) {}
        fn set_icon(&mut self, _icon: &u8) {}
        fn set_tool_tip(&mut self, tool_tip: &[u16]) {
            self.tool_tip = tool_tip.to_vec();
        }
        fn update_platform_context_menu(&mut self, _model: Option<&str>) {}
        fn on_set_delegate(&mut self) {
            self.set_delegate_calls += 1;
        }
    }

    #[test]
    fn delegate_is_not_kept_alive_and_hook_runs() {
        let mut icon = Icon {
            base: StatusIconLinuxBase::default(),
            set_delegate_calls: 0,
            tool_tip: Vec::new(),
        };
        let delegate = Rc::new(Delegate {
            clicks: Cell::new(0),
            image: ImageSkia::default(),
            tool_tip: vec![b'h' as u16],
        });
        icon.set_delegate(Some(Rc::downgrade(&delegate)));
        assert_eq!(icon.set_delegate_calls, 1);
        assert!(icon.delegate().is_some());
        if let Some(current) = icon.delegate() {
            current.on_click();
            assert_eq!(current.clicks.get(), 1);
        }
        icon.set_tool_tip(&delegate.tool_tip);
        assert_eq!(icon.tool_tip, vec![b'h' as u16]);
        drop(delegate);
        assert!(icon.delegate().is_none());
        icon.refresh_platform_context_menu();
    }
}
