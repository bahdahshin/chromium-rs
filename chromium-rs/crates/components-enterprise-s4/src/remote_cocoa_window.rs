// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/remote_cocoa/browser/window.h`: the mapping from a
//! browser-side native window to the objects that drive it.
//!
//! The header has no preprocessor condition. The directory is built for macOS
//! only, and its objects are Cocoa objects, so the pointers are generic here.
//! The registry that the constructor and destructor update is defined in
//! `window.mm`, which is not in this slice, so it is not ported. The three free
//! functions that the header declares are the trait [`NativeWindowRegistry`],
//! which that registry implements.

/// `gfx::NativeWindow`: the address of the native window. It is opaque here.
pub type NativeWindow = usize;

/// The three free functions of `remote_cocoa/browser/window.h`, whose bodies
/// are in `window.mm`.
pub trait NativeWindowRegistry {
    /// The application host of the window, or `None`. The header says it is
    /// non-null for every `views::Widget`-backed NSWindow.
    type ApplicationHost: ?Sized;
    /// The mojo interface of the window, or `None`. Also non-null for every
    /// `views::Widget`-backed NSWindow.
    type MojoInterface: ?Sized;

    /// `GetWindowApplicationHost`.
    fn get_window_application_host(&self, window: NativeWindow) -> Option<&Self::ApplicationHost>;

    /// `GetWindowMojoInterface`.
    fn get_window_mojo_interface(&self, window: NativeWindow) -> Option<&Self::MojoInterface>;

    /// `IsWindowRemote`: true if the window is viewed in a remote process.
    fn is_window_remote(&self, window: NativeWindow) -> bool;
}

/// `remote_cocoa::ScopedNativeWindowMapping`. The three objects are generic:
/// `A` is the application host, `B` the in-process window bridge, and `M` the
/// mojo interface of the window. Each may be absent, as a C++ pointer may be
/// null.
#[derive(Clone, Copy, Debug)]
pub struct ScopedNativeWindowMapping<'a, A: ?Sized, B: ?Sized, M: ?Sized> {
    native_window: NativeWindow,
    application_host: Option<&'a A>,
    in_process_window_bridge: Option<&'a B>,
    mojo_interface: Option<&'a M>,
}

impl<'a, A: ?Sized, B: ?Sized, M: ?Sized> ScopedNativeWindowMapping<'a, A, B, M> {
    pub fn new(
        native_window: NativeWindow,
        application_host: Option<&'a A>,
        in_process_window_bridge: Option<&'a B>,
        mojo_interface: Option<&'a M>,
    ) -> Self {
        Self {
            native_window,
            application_host,
            in_process_window_bridge,
            mojo_interface,
        }
    }

    /// The window that this mapping is for.
    pub fn native_window(&self) -> NativeWindow {
        self.native_window
    }

    pub fn application_host(&self) -> Option<&'a A> {
        self.application_host
    }

    pub fn in_process_window_bridge(&self) -> Option<&'a B> {
        self.in_process_window_bridge
    }

    pub fn mojo_interface(&self) -> Option<&'a M> {
        self.mojo_interface
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accessors_return_what_was_given() {
        let host = 1_u8;
        let mapping: ScopedNativeWindowMapping<'_, u8, u8, u8> =
            ScopedNativeWindowMapping::new(7, Some(&host), None, None);
        assert_eq!(7, mapping.native_window());
        assert_eq!(Some(&1), mapping.application_host());
        assert_eq!(None, mapping.in_process_window_bridge());
        assert_eq!(None, mapping.mojo_interface());
    }
}
