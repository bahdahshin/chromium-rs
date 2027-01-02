// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/extensions/extension_view.h`.
//!
//! [`ExtensionView`] is an interface for the platform views that show an
//! extension. The C++ types of the view (`gfx::NativeView`,
//! `content::WebContents`, `content::RenderFrameHost` and
//! `input::NativeWebKeyboardEvent`) are associated types here, so that the trait
//! does not depend on the UI and content layers.
//!
//! The C++ `static_assert(BUILDFLAG(ENABLE_EXTENSIONS_CORE))` is a build-time
//! check, and is not ported.

use ui_gfx_s1::geometry::size::Size;

/// `extensions::ExtensionView`: a view that shows an extension.
pub trait ExtensionView {
    /// `gfx::NativeView`. The method is not declared on Android.
    type NativeView;
    /// `content::WebContents`.
    type WebContents: ?Sized;
    /// `content::RenderFrameHost`.
    type RenderFrameHost: ?Sized;
    /// `input::NativeWebKeyboardEvent`.
    type NativeWebKeyboardEvent: ?Sized;

    /// `GetNativeView()`: the extension's native view. The C++ method is
    /// declared only when `!BUILDFLAG(IS_ANDROID)`, and so is this one.
    fn get_native_view(&self) -> Self::NativeView;

    /// `ResizeDueToAutoResize(web_contents, new_size)`: the extension host asks
    /// for the size of the contents.
    fn resize_due_to_auto_resize(&self, web_contents: &Self::WebContents, new_size: Size);

    /// `RenderFrameCreated(render_frame_host)`: a renderer frame connection was
    /// created.
    fn render_frame_created(&self, render_frame_host: &Self::RenderFrameHost);

    /// `HandleKeyboardEvent(source, event)`: handles a keyboard event that the
    /// renderer did not handle. Returns true if it was handled.
    fn handle_keyboard_event(
        &self,
        source: &Self::WebContents,
        event: &Self::NativeWebKeyboardEvent,
    ) -> bool;

    /// `OnLoaded()`: the extension page has loaded.
    fn on_loaded(&self);
}
