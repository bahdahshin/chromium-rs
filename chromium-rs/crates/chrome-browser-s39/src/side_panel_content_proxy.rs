// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/side_panel/side_panel_content_proxy.{h,cc}`.
//!
//! The C++ class is stored on a view as a `ui::ClassProperty`, with
//! `kSidePanelContentProxyKey`. That property system is not in this tree, so
//! the key is not ported. The owner keeps the proxy in its own field instead.

/// `SidePanelContentProxy`: whether the side panel content is available, and a
/// callback that runs once it becomes available.
#[derive(Default)]
pub struct SidePanelContentProxy {
    available: bool,
    available_callback: Option<Box<dyn FnOnce()>>,
}

impl SidePanelContentProxy {
    /// `SidePanelContentProxy(bool available = true)`.
    pub fn new(available: bool) -> Self {
        Self {
            available,
            available_callback: None,
        }
    }

    /// `IsAvailable()`.
    pub fn is_available(&self) -> bool {
        self.available
    }

    /// `SetAvailable(bool)`. When the content becomes available and a callback
    /// is set, the callback runs once, and is then cleared.
    pub fn set_available(&mut self, available: bool) {
        self.available = available;
        if available {
            if let Some(callback) = self.available_callback.take() {
                callback();
            }
        }
    }

    /// `SetAvailableCallback(base::OnceCallback<void()>)`.
    pub fn set_available_callback(&mut self, callback: impl FnOnce() + 'static) {
        self.available_callback = Some(Box::new(callback));
    }

    /// `ResetAvailableCallback()`.
    pub fn reset_available_callback(&mut self) {
        self.available_callback = None;
    }
}
