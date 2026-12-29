// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/app_stream_manager.{h,cc}`: tells the
//! observers about updates of the app stream state from the phone.
//!
//! ## Differences from the C++
//! - The C++ passes a copy of the `AppStreamUpdate` to each observer. Here each
//!   observer gets a shared reference to the same update. An observer cannot
//!   change it either way.
//! - `NotifyAppStreamUpdate` is `protected` in the C++, for `PhoneStatusProcessor`.
//!   Rust has no friend declarations, so it is `pub`.
//! - Observers are held weakly, as `ObserverList` holds them.

use std::rc::Rc;

use chromium_base::observers::ObserverList;
use chromium_proto::chromeos::ash::components::phonehub::proto::phonehub_api::AppStreamUpdate;

/// `AppStreamManager::Observer`.
pub trait Observer {
    /// `OnAppStreamUpdate(app_stream_update)`.
    fn on_app_stream_update(&self, app_stream_update: &AppStreamUpdate);
}

/// `ash::phonehub::AppStreamManager`.
#[derive(Default)]
pub struct AppStreamManager {
    observer_list: ObserverList<dyn Observer>,
}

impl AppStreamManager {
    /// The C++ default constructor.
    pub fn new() -> Self {
        Self::default()
    }

    /// `AddObserver(observer)`. Adding an observer again has no effect.
    pub fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.observer_list.add(observer);
    }

    /// `RemoveObserver(observer)`.
    pub fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.observer_list.remove(observer);
    }

    /// `NotifyAppStreamUpdate(app_stream_update)`: calls every observer, in the
    /// order they were added.
    pub fn notify_app_stream_update(&self, app_stream_update: &AppStreamUpdate) {
        self.observer_list
            .notify(|observer| observer.on_app_stream_update(app_stream_update));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[derive(Default)]
    struct CountingObserver {
        calls: Cell<u32>,
    }

    impl Observer for CountingObserver {
        fn on_app_stream_update(&self, _app_stream_update: &AppStreamUpdate) {
            self.calls.set(self.calls.get() + 1);
        }
    }

    #[test]
    fn notify_reaches_added_observers_only() {
        let manager = AppStreamManager::new();
        let first = Rc::new(CountingObserver::default());
        let second = Rc::new(CountingObserver::default());
        let first_dyn: Rc<dyn Observer> = first.clone();
        let second_dyn: Rc<dyn Observer> = second.clone();
        manager.add_observer(&first_dyn);
        manager.add_observer(&second_dyn);
        manager.add_observer(&first_dyn);

        manager.notify_app_stream_update(&AppStreamUpdate::default());
        assert_eq!(first.calls.get(), 1);
        assert_eq!(second.calls.get(), 1);

        manager.remove_observer(&first_dyn);
        manager.notify_app_stream_update(&AppStreamUpdate::default());
        assert_eq!(first.calls.get(), 1);
        assert_eq!(second.calls.get(), 2);
    }
}
