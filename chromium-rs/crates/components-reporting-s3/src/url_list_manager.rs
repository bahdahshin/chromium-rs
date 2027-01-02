// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/blocked_content/url_list_manager.{h,cc}`.
//!
//! The C++ observers are raw pointers that are added and removed by the
//! caller. Here the manager holds [`Weak`] references to the observers, which
//! are compared by address on removal. An observer that has been dropped is
//! skipped, as the C++ `ObserverList` skips the observers that are removed.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use url_s2::gurl::GURL;

/// `UrlListManager::Observer`.
pub trait UrlListManagerObserver {
    /// `BlockedUrlAdded`: a URL was blocked with `id`.
    fn blocked_url_added(&mut self, id: i32, url: &GURL);

    /// `OnUrlListManagerDestroying`: called when the manager is destroyed. The
    /// observer must stop observing, and must not use the manager afterwards.
    /// The default does nothing.
    fn on_url_list_manager_destroying(&mut self, _manager: &UrlListManager) {}
}

/// An observer as the manager holds it.
pub type ObserverRef = Rc<RefCell<dyn UrlListManagerObserver>>;

/// `blocked_content::UrlListManager`: the lists of blocked URLs that drive the
/// UI surfaces.
#[derive(Default)]
pub struct UrlListManager {
    observers: Vec<Weak<RefCell<dyn UrlListManagerObserver>>>,
}

impl UrlListManager {
    /// `UrlListManager()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `AddObserver`.
    pub fn add_observer(&mut self, observer: &ObserverRef) {
        self.observers.push(Rc::downgrade(observer));
    }

    /// `RemoveObserver`: removes the observer that is `observer`, by address.
    pub fn remove_observer(&mut self, observer: &ObserverRef) {
        let target = Rc::as_ptr(observer) as *const ();
        self.observers.retain(|registered| {
            registered
                .upgrade()
                .is_some_and(|live| Rc::as_ptr(&live) as *const () != target)
        });
    }

    /// `NotifyObservers`: tells every observer that `url` was blocked with `id`.
    pub fn notify_observers(&self, id: i32, url: &GURL) {
        for observer in self.live_observers() {
            observer.borrow_mut().blocked_url_added(id, url);
        }
    }

    fn live_observers(&self) -> Vec<ObserverRef> {
        self.observers.iter().filter_map(Weak::upgrade).collect()
    }
}

impl Drop for UrlListManager {
    fn drop(&mut self) {
        for observer in self.live_observers() {
            observer.borrow_mut().on_url_list_manager_destroying(self);
        }
    }
}
