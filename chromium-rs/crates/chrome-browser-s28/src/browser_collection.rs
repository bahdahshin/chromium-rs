// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/browser_window/public/browser_collection.h`, and of
//! the methods that its `.cc` defines in
//! `chrome/browser/ui/browser_window/internal/browser_collection.cc`.
//!
//! The pure virtual methods and the `observers()` accessor are the trait
//! [`BrowserCollection`]. The observer list is [`BrowserCollectionObserverList`],
//! which holds the observers as `Weak` references, as C++ holds them as raw
//! pointers. The accessors that C++ reads from `BrowserWindowInterface`,
//! `BaseWindow` and `tabs::TabInterface` are trait methods of the implementing
//! type, since those classes are not ported in this crate.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// `BrowserCollection::Order`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// The order of creation.
    Creation,
    /// The order of activation.
    Activation,
}

/// `BrowserCollectionObserver`. Each method does nothing unless it is overridden.
pub trait BrowserCollectionObserver<B> {
    /// `OnBrowserCreated()`.
    fn on_browser_created(&self, _browser: &B) {}
    /// `OnBrowserClosed()`.
    fn on_browser_closed(&self, _browser: &B) {}
    /// `OnBrowserActivated()`.
    fn on_browser_activated(&self, _browser: &B) {}
    /// `OnBrowserDeactivated()`.
    fn on_browser_deactivated(&self, _browser: &B) {}
}

/// The observers of a collection (`observers_`). They are not owned: the list
/// holds `Weak` references, and an observer that has been dropped is skipped.
pub struct BrowserCollectionObserverList<B> {
    observers: RefCell<Vec<Weak<dyn BrowserCollectionObserver<B>>>>,
}

impl<B> Default for BrowserCollectionObserverList<B> {
    fn default() -> Self {
        Self {
            observers: RefCell::new(Vec::new()),
        }
    }
}

impl<B> BrowserCollectionObserverList<B> {
    /// `AddObserver()`.
    pub fn add(&self, observer: &Rc<dyn BrowserCollectionObserver<B>>) {
        self.observers.borrow_mut().push(Rc::downgrade(observer));
    }

    /// `RemoveObserver()`. Does nothing if the observer was not added.
    pub fn remove(&self, observer: &Rc<dyn BrowserCollectionObserver<B>>) {
        let target = Rc::downgrade(observer);
        self.observers
            .borrow_mut()
            .retain(|weak| !Weak::ptr_eq(weak, &target));
    }

    /// The observers that are alive, in the order they were added. They are
    /// collected before any is called, so that a callback may add or remove
    /// observers.
    pub fn snapshot(&self) -> Vec<Rc<dyn BrowserCollectionObserver<B>>> {
        self.observers
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .collect()
    }
}

/// `BrowserCollection`: the pure virtual methods, `observers()`, and the
/// non-virtual methods of the `.cc` file.
pub trait BrowserCollection {
    /// `BrowserWindowInterface`. Its identity is the pointer identity of C++.
    type Browser: Clone + PartialEq + 'static;
    /// `gfx::NativeWindow`.
    type NativeWindow: PartialEq;
    /// `SessionID`.
    type SessionId: PartialEq;
    /// `content::WebContents`.
    type WebContents: ?Sized;

    /// `observers()`: the observer list of the collection.
    fn observers(&self) -> &BrowserCollectionObserverList<Self::Browser>;

    /// `IsEmpty()`: true if there are no browsers in this collection.
    fn is_empty(&self) -> bool;

    /// `GetSize()`: the number of browsers in this collection.
    fn get_size(&self) -> usize;

    /// `GetBrowsers()`: the browsers in `order`.
    fn get_browsers(&self, order: Order) -> Vec<Self::Browser>;

    /// `browser->GetWindow()->GetNativeWindow()`, or `None` if the browser has
    /// no window.
    fn get_native_window(&self, browser: &Self::Browser) -> Option<Self::NativeWindow>;

    /// `browser->GetSessionID()`.
    fn get_session_id(&self, browser: &Self::Browser) -> Self::SessionId;

    /// The browser that hosts the tab of `web_contents`: the C++
    /// `TabInterface::MaybeGetFromContents()`, then `GetBrowserWindowInterface()`.
    /// `None` if there is no tab or no host browser.
    fn host_browser_of_tab(&self, web_contents: &Self::WebContents) -> Option<Self::Browser>;

    /// `AddObserver()`. It is protected in C++, and public here.
    fn add_observer(&self, observer: &Rc<dyn BrowserCollectionObserver<Self::Browser>>) {
        self.observers().add(observer);
    }

    /// `RemoveObserver()`. It is protected in C++, and public here.
    fn remove_observer(&self, observer: &Rc<dyn BrowserCollectionObserver<Self::Browser>>) {
        self.observers().remove(observer);
    }

    /// Calls `OnBrowserCreated()` of the observers. The subclasses call it after
    /// they add a browser to their list.
    fn notify_browser_created(&self, browser: &Self::Browser) {
        for observer in self.observers().snapshot() {
            observer.on_browser_created(browser);
        }
    }

    /// Calls `OnBrowserClosed()` of the observers. The subclasses call it after
    /// they remove a browser from their list.
    fn notify_browser_closed(&self, browser: &Self::Browser) {
        for observer in self.observers().snapshot() {
            observer.on_browser_closed(browser);
        }
    }

    /// `ForEach()`: calls `on_browser` for each browser present when it was
    /// invoked, in `order`. If `enumerate_new_browsers` is set, the browsers
    /// created during the iteration are visited too, at the end. A browser closed
    /// during the iteration is skipped. Iteration stops when `on_browser`
    /// returns false.
    fn for_each(
        &self,
        on_browser: &mut dyn FnMut(&Self::Browser) -> bool,
        order: Order,
        enumerate_new_browsers: bool,
    ) {
        let enumerator = Rc::new(BrowserCollectionEnumerator {
            enumerate_new_browsers,
            browsers: RefCell::new(self.get_browsers(order).into_iter().map(Some).collect()),
        });
        let observer: Rc<dyn BrowserCollectionObserver<Self::Browser>> = enumerator.clone();
        self.add_observer(&observer);
        let mut index = 0;
        loop {
            // No borrow is held while `on_browser` runs, as it may change the list.
            let entry = match enumerator.browsers.borrow().get(index) {
                Some(entry) => entry.clone(),
                None => break,
            };
            index += 1;
            if let Some(browser) = entry {
                if !on_browser(&browser) {
                    break;
                }
            }
        }
        self.remove_observer(&observer);
    }

    /// `GetLastActiveBrowser()`: the most recently activated browser, if any.
    fn get_last_active_browser(&self) -> Option<Self::Browser> {
        self.get_browsers(Order::Activation).into_iter().next()
    }

    /// `FindBrowserWithWindow()`: the browser whose window is `window`. `None`
    /// if no such browser exists, or if `window` is `None`.
    fn find_browser_with_window(
        &self,
        window: Option<Self::NativeWindow>,
    ) -> Option<Self::Browser> {
        let window = window?;
        let mut found = None;
        self.for_each(
            &mut |browser| {
                if self
                    .get_native_window(browser)
                    .is_some_and(|native| native == window)
                {
                    found = Some(browser.clone());
                    return false;
                }
                true
            },
            Order::Creation,
            false,
        );
        found
    }

    /// `FindBrowserWithID()`: the browser with the session id `desired_id`, in
    /// activation order. `None` if no such browser exists.
    fn find_browser_with_id(&self, desired_id: Self::SessionId) -> Option<Self::Browser> {
        let mut found = None;
        self.for_each(
            &mut |browser| {
                if self.get_session_id(browser) == desired_id {
                    found = Some(browser.clone());
                    return false;
                }
                true
            },
            Order::Activation,
            false,
        );
        found
    }

    /// `FindBrowserWithTab()`: the browser that hosts the tab of `web_contents`,
    /// if that browser belongs to this collection. `web_contents` must not be
    /// null, as the C++ `CHECK` requires; the type makes it non-null here.
    fn find_browser_with_tab(&self, web_contents: &Self::WebContents) -> Option<Self::Browser> {
        let host = self.host_browser_of_tab(web_contents)?;
        let mut found = false;
        self.for_each(
            &mut |browser| {
                if *browser == host {
                    found = true;
                }
                !found
            },
            Order::Creation,
            false,
        );
        if found {
            Some(host)
        } else {
            None
        }
    }
}

/// `BrowserCollectionEnumerator`: a copy of the browsers at construction time,
/// which follows the browsers created and closed during the iteration.
struct BrowserCollectionEnumerator<B> {
    enumerate_new_browsers: bool,
    /// `browsers_`. A closed browser becomes `None`, and is skipped.
    browsers: RefCell<Vec<Option<B>>>,
}

impl<B: Clone + PartialEq> BrowserCollectionObserver<B> for BrowserCollectionEnumerator<B> {
    fn on_browser_created(&self, browser: &B) {
        if self.enumerate_new_browsers {
            // The browsers created during the iteration are visited at the end.
            self.browsers.borrow_mut().push(Some(browser.clone()));
        }
    }

    fn on_browser_closed(&self, browser: &B) {
        // Nullify the first entry of the closed browser, to skip it.
        let mut browsers = self.browsers.borrow_mut();
        if let Some(entry) = browsers
            .iter_mut()
            .find(|entry| entry.as_ref() == Some(browser))
        {
            *entry = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq)]
    struct FakeBrowser {
        name: &'static str,
        session_id: u32,
        window: Option<u32>,
    }

    fn browser(name: &'static str, session_id: u32, window: Option<u32>) -> FakeBrowser {
        FakeBrowser {
            name,
            session_id,
            window,
        }
    }

    #[derive(Default)]
    struct Collection {
        /// In the order of creation.
        creation: RefCell<Vec<FakeBrowser>>,
        /// In the order of activation, the most recent first.
        activation: RefCell<Vec<FakeBrowser>>,
        /// The web contents (by name) and the browser that hosts each tab.
        tabs: Vec<(&'static str, Option<FakeBrowser>)>,
        observers: BrowserCollectionObserverList<FakeBrowser>,
    }

    impl Collection {
        fn add(&self, browser: FakeBrowser) {
            self.creation.borrow_mut().push(browser.clone());
            self.activation.borrow_mut().insert(0, browser);
        }
    }

    impl BrowserCollection for Collection {
        type Browser = FakeBrowser;
        type NativeWindow = u32;
        type SessionId = u32;
        type WebContents = str;

        fn observers(&self) -> &BrowserCollectionObserverList<FakeBrowser> {
            &self.observers
        }

        fn is_empty(&self) -> bool {
            self.creation.borrow().is_empty()
        }

        fn get_size(&self) -> usize {
            self.creation.borrow().len()
        }

        fn get_browsers(&self, order: Order) -> Vec<FakeBrowser> {
            match order {
                Order::Creation => self.creation.borrow().clone(),
                Order::Activation => self.activation.borrow().clone(),
            }
        }

        fn get_native_window(&self, browser: &FakeBrowser) -> Option<u32> {
            browser.window
        }

        fn get_session_id(&self, browser: &FakeBrowser) -> u32 {
            browser.session_id
        }

        fn host_browser_of_tab(&self, web_contents: &str) -> Option<FakeBrowser> {
            self.tabs
                .iter()
                .find(|(name, _)| *name == web_contents)
                .and_then(|(_, host)| host.clone())
        }
    }

    #[derive(Default)]
    struct Recorder {
        events: RefCell<Vec<String>>,
    }

    impl BrowserCollectionObserver<FakeBrowser> for Recorder {
        fn on_browser_created(&self, browser: &FakeBrowser) {
            self.events
                .borrow_mut()
                .push(format!("created {}", browser.name));
        }

        fn on_browser_closed(&self, browser: &FakeBrowser) {
            self.events
                .borrow_mut()
                .push(format!("closed {}", browser.name));
        }
    }

    #[test]
    fn order_variants_differ() {
        assert_ne!(Order::Creation, Order::Activation);
    }

    #[test]
    fn for_each_visits_in_order_and_stops_when_told() {
        let collection = Collection::default();
        collection.add(browser("a", 1, None));
        collection.add(browser("b", 2, None));
        collection.add(browser("c", 3, None));
        assert!(!collection.is_empty());
        assert_eq!(collection.get_size(), 3);

        let mut seen = Vec::new();
        collection.for_each(
            &mut |b| {
                seen.push(b.name);
                b.name != "b"
            },
            Order::Creation,
            false,
        );
        assert_eq!(seen, vec!["a", "b"]);

        let mut activated = Vec::new();
        collection.for_each(
            &mut |b| {
                activated.push(b.name);
                true
            },
            Order::Activation,
            false,
        );
        assert_eq!(activated, vec!["c", "b", "a"]);
    }

    #[test]
    fn for_each_skips_closed_browsers_and_visits_new_ones_only_when_asked() {
        let collection = Collection::default();
        collection.add(browser("a", 1, None));
        collection.add(browser("b", 2, None));

        // Closing "b" while iterating skips it.
        let mut seen = Vec::new();
        collection.for_each(
            &mut |b| {
                seen.push(b.name);
                if b.name == "a" {
                    collection.notify_browser_closed(&browser("b", 2, None));
                }
                true
            },
            Order::Creation,
            false,
        );
        assert_eq!(seen, vec!["a"]);

        // A browser created during the iteration is visited only when asked.
        let mut without = Vec::new();
        collection.for_each(
            &mut |b| {
                without.push(b.name);
                if b.name == "a" {
                    collection.notify_browser_created(&browser("n", 9, None));
                }
                true
            },
            Order::Creation,
            false,
        );
        assert_eq!(without, vec!["a", "b"]);

        let mut with = Vec::new();
        collection.for_each(
            &mut |b| {
                with.push(b.name);
                if b.name == "a" {
                    collection.notify_browser_created(&browser("n", 9, None));
                }
                true
            },
            Order::Creation,
            true,
        );
        assert_eq!(with, vec!["a", "b", "n"]);
    }

    #[test]
    fn last_active_browser_is_the_most_recently_activated() {
        let collection = Collection::default();
        assert_eq!(collection.get_last_active_browser(), None);
        collection.add(browser("a", 1, None));
        collection.add(browser("b", 2, None));
        assert_eq!(
            collection.get_last_active_browser().map(|b| b.name),
            Some("b")
        );
    }

    #[test]
    fn find_browser_with_window_and_id() {
        let collection = Collection::default();
        collection.add(browser("a", 1, Some(10)));
        collection.add(browser("b", 2, Some(20)));
        assert_eq!(collection.find_browser_with_window(None), None);
        assert_eq!(
            collection
                .find_browser_with_window(Some(20))
                .map(|b| b.name),
            Some("b")
        );
        assert_eq!(collection.find_browser_with_window(Some(99)), None);
        assert_eq!(
            collection.find_browser_with_id(1).map(|b| b.name),
            Some("a")
        );
        assert_eq!(collection.find_browser_with_id(7), None);
    }

    #[test]
    fn find_browser_with_tab_needs_a_host_in_the_collection() {
        let host_a = browser("a", 1, None);
        let host_other = browser("other", 5, None);
        let collection = Collection {
            tabs: vec![
                ("tab-in-a", Some(host_a.clone())),
                ("tab-in-other", Some(host_other)),
                ("tab-without-host", None),
            ],
            ..Collection::default()
        };
        collection.add(host_a.clone());
        assert_eq!(collection.find_browser_with_tab("tab-in-a"), Some(host_a));
        // The host exists, but it is not in this collection.
        assert_eq!(collection.find_browser_with_tab("tab-in-other"), None);
        assert_eq!(collection.find_browser_with_tab("tab-without-host"), None);
        assert_eq!(collection.find_browser_with_tab("unknown"), None);
    }

    #[test]
    fn observers_are_notified_until_removed_or_dropped() {
        let collection = Collection::default();
        let recorder = Rc::new(Recorder::default());
        let as_observer: Rc<dyn BrowserCollectionObserver<FakeBrowser>> = recorder.clone();
        collection.add_observer(&as_observer);
        collection.notify_browser_created(&browser("a", 1, None));
        collection.remove_observer(&as_observer);
        collection.notify_browser_closed(&browser("a", 1, None));
        assert_eq!(*recorder.events.borrow(), vec!["created a".to_owned()]);

        // A dropped observer is skipped without a failure.
        let dropped = Rc::new(Recorder::default());
        let dropped_dyn: Rc<dyn BrowserCollectionObserver<FakeBrowser>> = dropped.clone();
        collection.add_observer(&dropped_dyn);
        drop(dropped_dyn);
        drop(dropped);
        collection.notify_browser_created(&browser("b", 2, None));
    }
}
