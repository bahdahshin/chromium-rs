// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/browser_tabs_model_provider.h` and `.cc`:
//! tells the observers about the browser tabs of the connected phone.

use std::rc::Rc;

use chromeos_ash_s8::phonehub::browser_tabs_model::BrowserTabMetadata;
use chromium_base::observers::ObserverList;

/// `BrowserTabsModelProvider::Observer`.
pub trait Observer {
    fn on_browser_tabs_updated(
        &self,
        is_sync_enabled: bool,
        browser_tabs_metadata: &[BrowserTabMetadata],
    );
}

/// `phonehub::BrowserTabsModelProvider`. The observers are kept in the list that
/// [`Self::observer_list`] returns.
pub trait BrowserTabsModelProvider {
    /// The observers of this provider.
    fn observer_list(&self) -> &ObserverList<dyn Observer>;

    /// Requests the latest browser tab metadata now, instead of waiting for an update
    /// to occur on its own.
    fn trigger_refresh(&self);

    fn is_browser_tab_sync_enabled(&self) -> bool;

    /// `AddObserver`.
    fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.observer_list().add(observer);
    }

    /// `RemoveObserver`.
    fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.observer_list().remove(observer);
    }

    /// `NotifyBrowserTabsUpdated`.
    fn notify_browser_tabs_updated(
        &self,
        is_sync_enabled: bool,
        browser_tabs_metadata: &[BrowserTabMetadata],
    ) {
        self.observer_list().notify(|observer| {
            observer.on_browser_tabs_updated(is_sync_enabled, browser_tabs_metadata);
        });
    }
}
