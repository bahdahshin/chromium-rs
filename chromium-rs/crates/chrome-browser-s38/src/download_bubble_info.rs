// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/download/download_bubble_info.{h,cc}`.

use std::rc::Rc;

use chromium_base::observers::ObserverList;

/// `DownloadBubbleInfo<ObserverType>`: the observers of a download bubble info
/// class. The info classes hold the information of one view and keep it up to
/// date. The observers are held weakly, as `base::ObserverList` holds them.
pub struct DownloadBubbleInfo<O: ?Sized> {
    observers: ObserverList<O>,
}

impl<O: ?Sized> Default for DownloadBubbleInfo<O> {
    fn default() -> Self {
        Self {
            observers: ObserverList::default(),
        }
    }
}

impl<O: ?Sized> DownloadBubbleInfo<O> {
    /// `DownloadBubbleInfo()`.
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_observer(&self, observer: &Rc<O>) {
        self.observers.add(observer);
    }

    pub fn remove_observer(&self, observer: &Rc<O>) {
        self.observers.remove(observer);
    }

    /// `NotifyObservers(method, args...)`: calls `method` on each observer, in
    /// the order they were added. `method` gets each observer in turn, so the
    /// arguments are cloned for each call.
    pub fn notify_observers(&self, method: impl FnMut(&O)) {
        self.observers.notify(method);
    }
}

/// `DownloadBubbleInfoChangeObserver`: a simple observer for views that do not
/// need any kind of incremental updating.
///
/// The C++ destructor checks that the observer is no longer in an
/// `ObserverList`. Here the lists hold `Weak` references, so an observer that
/// is dropped is no longer called, and the check is not made.
pub trait DownloadBubbleInfoChangeObserver {
    fn on_info_changed(&self) {}
}
