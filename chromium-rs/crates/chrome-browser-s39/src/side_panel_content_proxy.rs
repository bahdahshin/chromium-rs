// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/side_panel/side_panel_content_proxy.{h,cc}`.
//!
//! The C++ class is stored on a view as a `ui::ClassProperty`, with
//! `kSidePanelContentProxyKey`. The key is ported as an owned class property of
//! `ui-base-s1`. The view owner calls `set_owned_property` with the proxy.

use ui_base_s1::class_property::OwnedClassProperty;

/// `kSidePanelContentProxyKey`: the property under which a view owns its
/// `SidePanelContentProxy`.
pub static SIDE_PANEL_CONTENT_PROXY_KEY: OwnedClassProperty<SidePanelContentProxy> =
    OwnedClassProperty::new("SidePanelContentProxy");

/// `SidePanelContentProxy`: whether the side panel content is available, and a
/// callback that runs once it becomes available.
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
}

impl Default for SidePanelContentProxy {
    /// The C++ default argument: the content is available.
    fn default() -> Self {
        Self::new(true)
    }
}

impl SidePanelContentProxy {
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

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::SidePanelContentProxy;

    #[test]
    fn default_is_available() {
        assert!(SidePanelContentProxy::default().is_available());
        assert!(!SidePanelContentProxy::new(false).is_available());
    }

    #[test]
    fn callback_runs_once_when_available() {
        let mut proxy = SidePanelContentProxy::new(false);
        let calls = Rc::new(Cell::new(0));
        let counter = Rc::clone(&calls);
        proxy.set_available_callback(move || counter.set(counter.get() + 1));
        proxy.set_available(false);
        assert_eq!(calls.get(), 0);
        proxy.set_available(true);
        assert!(proxy.is_available());
        assert_eq!(calls.get(), 1);
        proxy.set_available(true);
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn reset_callback_prevents_it_from_running() {
        let mut proxy = SidePanelContentProxy::new(false);
        let calls = Rc::new(Cell::new(0));
        let counter = Rc::clone(&calls);
        proxy.set_available_callback(move || counter.set(counter.get() + 1));
        proxy.reset_available_callback();
        proxy.set_available(true);
        assert_eq!(calls.get(), 0);
    }
}
