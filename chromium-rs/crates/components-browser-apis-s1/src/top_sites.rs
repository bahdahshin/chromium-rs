// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history/core/browser/top_sites.h` and `top_sites.cc`.
//!
//! [`TopSites`] is the interface of the most visited pages. The C++ class is
//! pure virtual, so it is a trait, and it is a refcounted keyed service, so it
//! has [`RefcountedKeyedService`] as a supertrait.
//!
//! The observers are not owned, as in C++. [`TopSitesObserverList`] keeps weak
//! references to them, and the notifications are sent in the order of the
//! registration.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use components_history_s2::history_types::{MostVisitedURL, MostVisitedURLList};
use components_offline_pages_s1::refcounted_keyed_service::RefcountedKeyedService;
use components_optimization_guide_s4::top_sites_observer::{
    ChangeReason, TopSites as ObservedTopSites, TopSitesObserver,
};
use third_party_api::skia::Color;
use url_s2::gurl::GURL;

/// `history::PrepopulatedPage`: a page that is shown before the history has
/// any visits.
#[derive(Clone, Debug)]
pub struct PrepopulatedPage {
    /// `most_visited`: the prepopulated page URL and title.
    pub most_visited: MostVisitedURL,
    /// `favicon_id`: the raw data resource of the favicon. `-1` by default.
    pub favicon_id: i32,
    /// `color`: the best color to highlight the page.
    pub color: Color,
}

impl PrepopulatedPage {
    /// `PrepopulatedPage(url, title, favicon_id, color)`.
    pub fn new(url: GURL, title: Vec<u16>, favicon_id: i32, color: Color) -> Self {
        Self {
            most_visited: MostVisitedURL::new(url, title),
            favicon_id,
            color,
        }
    }
}

impl PrepopulatedPage {
    /// `PrepopulatedPage()`: `favicon_id` is -1 and `color` is 0, as in C++.
    pub fn empty() -> Self {
        Self {
            most_visited: MostVisitedURL::default(),
            favicon_id: -1,
            color: 0,
        }
    }
}

impl Default for PrepopulatedPage {
    /// `PrepopulatedPage()`, the default constructor of C++.
    fn default() -> Self {
        Self::empty()
    }
}

/// `history::PrepopulatedPageList`.
pub type PrepopulatedPageList = Vec<PrepopulatedPage>;

/// The callback of `GetMostVisitedURLs`.
pub type GetMostVisitedUrlsCallback = Box<dyn FnOnce(&MostVisitedURLList)>;

/// The observers of a `TopSites`. They are held weakly, as the C++ observer
/// list holds raw pointers that the observers own.
#[derive(Default)]
pub struct TopSitesObserverList {
    observers: RefCell<Vec<Weak<dyn TopSitesObserver>>>,
}

impl TopSitesObserverList {
    /// `TopSites::AddObserver(observer)`.
    pub fn add_observer(&self, observer: &Rc<dyn TopSitesObserver>) {
        self.observers.borrow_mut().push(Rc::downgrade(observer));
    }

    /// `TopSites::RemoveObserver(observer)`.
    pub fn remove_observer(&self, observer: &Rc<dyn TopSitesObserver>) {
        self.observers
            .borrow_mut()
            .retain(|entry| !Weak::ptr_eq(entry, &Rc::downgrade(observer)));
    }

    /// Calls `notify` for each observer that is alive, in order, as the C++
    /// `ObserverList` does. Observers added during the notification are not
    /// called, and an observer removed during it is not called after that.
    /// The list is not borrowed while `notify` runs.
    fn notify_each(&self, notify: impl Fn(&dyn TopSitesObserver)) {
        let snapshot: Vec<Weak<dyn TopSitesObserver>> = self.observers.borrow().clone();
        for entry in snapshot {
            let still_registered = self
                .observers
                .borrow()
                .iter()
                .any(|registered| Weak::ptr_eq(registered, &entry));
            if !still_registered {
                continue;
            }
            if let Some(observer) = entry.upgrade() {
                notify(observer.as_ref());
            }
        }
    }

    /// `TopSites::NotifyTopSitesLoaded()`.
    pub fn notify_top_sites_loaded(&self, top_sites: &dyn ObservedTopSites) {
        self.notify_each(|observer| observer.top_sites_loaded(top_sites));
    }

    /// `TopSites::NotifyTopSitesChanged(reason)`.
    pub fn notify_top_sites_changed(&self, top_sites: &dyn ObservedTopSites, reason: ChangeReason) {
        self.notify_each(|observer| observer.top_sites_changed(top_sites, reason));
    }
}

/// `history::TopSites`.
pub trait TopSites: RefcountedKeyedService {
    /// `GetMostVisitedURLs(callback)`.
    fn get_most_visited_urls(&mut self, callback: GetMostVisitedUrlsCallback);
    /// `SyncWithHistory()`.
    fn sync_with_history(&mut self);
    /// `HasBlockedUrls()`.
    fn has_blocked_urls(&self) -> bool;
    /// `AddBlockedUrl(url)`.
    fn add_blocked_url(&mut self, url: &GURL);
    /// `RemoveBlockedUrl(url)`.
    fn remove_blocked_url(&mut self, url: &GURL);
    /// `IsBlocked(url)`.
    fn is_blocked(&mut self, url: &GURL) -> bool;
    /// `ClearBlockedUrls()`.
    fn clear_blocked_urls(&mut self);
    /// `NumBlockedSites()`.
    fn num_blocked_sites(&self) -> i32;
    /// `IsFull()`.
    fn is_full(&mut self) -> bool;
    /// `loaded()`.
    fn loaded(&self) -> bool;
    /// `GetPrepopulatedPages()`.
    fn get_prepopulated_pages(&mut self) -> PrepopulatedPageList;
    /// `OnNavigationCommitted(url)`.
    fn on_navigation_committed(&mut self, url: &GURL);
    /// `AddObserver(observer)`.
    fn add_observer(&mut self, observer: &Rc<dyn TopSitesObserver>);
    /// `RemoveObserver(observer)`.
    fn remove_observer(&mut self, observer: &Rc<dyn TopSitesObserver>);
}
