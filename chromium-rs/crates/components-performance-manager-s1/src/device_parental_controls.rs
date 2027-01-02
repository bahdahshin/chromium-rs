// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/supervised_user/core/browser/device_parental_controls.h`
//! and `.cc`.

use chromium_base::observers::{CallbackList, Subscription};

/// `DeviceParentalControls`: device-level parental control state. Implementors
/// hold a [`CallbackList`] and return it from [`Self::subscriber_list`].
pub trait DeviceParentalControls {
    /// Any platform-specific initialization. Does nothing by default.
    fn init(&mut self) {}

    /// Returns true if web filtering (url classification) is enabled for the
    /// user.
    fn is_web_filtering_enabled(&self) -> bool;

    /// Returns true if incognito mode is disabled for the user.
    fn is_incognito_mode_disabled(&self) -> bool;

    /// Returns true if safe search is forced for the user client-side.
    fn is_safe_search_forced(&self) -> bool;

    /// Returns true if device-level parental controls are enabled.
    fn is_enabled(&self) -> bool;

    /// The subscribers of this object.
    fn subscriber_list(&self) -> &CallbackList<dyn DeviceParentalControls>;

    /// `Subscribe(callback)`: calls `callback` with the current state, then
    /// keeps it until the returned subscription is dropped.
    fn subscribe(
        &self,
        callback: impl Fn(&(dyn DeviceParentalControls + 'static)) + 'static,
    ) -> Subscription
    where
        Self: Sized + 'static,
    {
        callback(self);
        self.subscriber_list().add(callback)
    }

    /// `NotifySubscribers()`.
    fn notify_subscribers(&self)
    where
        Self: Sized + 'static,
    {
        self.subscriber_list().notify(self);
    }
}
