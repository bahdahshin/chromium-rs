// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/download/content/public/download_navigation_observer.{h,cc}`.
//!
//! Forwards the loading of a foreground page to the navigation monitor of the
//! download service. A navigation starts when the page is loading and visible,
//! and completes when it stops loading or is hidden. Every start is balanced
//! by a completion, also when the observer is dropped while loading.
//!
//! Differences from the C++: the `WebContentsObserver` base class is not
//! ported. The embedder calls [`DownloadNavigationObserver::did_start_loading`],
//! [`DownloadNavigationObserver::did_stop_loading`] and
//! [`DownloadNavigationObserver::on_visibility_changed`] where Chromium calls
//! the overrides. The web contents are read through
//! [`WebContentsLoadState`], and the monitor is reached through a `Weak`
//! reference to [`NavigationEventSink`], whose only call is
//! `OnNavigationEvent`. The monitor trait of the download service takes
//! `&mut self`, which a shared `Weak` cannot call.

use std::rc::Weak;

use components_signin_s13::navigation_monitor::NavigationEvent;
use content_public_s2::visibility::Visibility;

/// The two reads of `content::WebContents` that the observer makes.
pub trait WebContentsLoadState {
    /// `WebContents::IsLoading()`.
    fn is_loading(&self) -> bool;
    /// `WebContents::GetVisibility()`.
    fn visibility(&self) -> Visibility;
}

/// The call of `NavigationMonitor` that the observer makes:
/// `OnNavigationEvent(event)`. The monitor is owned elsewhere, and the observer
/// holds a `Weak` reference to it.
pub trait NavigationEventSink {
    /// `NavigationMonitor::OnNavigationEvent`.
    fn on_navigation_event(&self, navigation_event: NavigationEvent);
}

/// `download::DownloadNavigationObserver`.
pub struct DownloadNavigationObserver {
    /// Used to inform the navigation events to download systems. The weak
    /// reference prevents a use after free if the monitor shuts down before
    /// this observer is destroyed.
    navigation_monitor: Option<Weak<dyn NavigationEventSink>>,
    is_loading: bool,
    is_visible: bool,
    /// Whether this observer has reported an unmatched `START_NAVIGATION`, so
    /// that destruction always balances it with `NAVIGATION_COMPLETE`.
    is_reported_loading: bool,
}

impl DownloadNavigationObserver {
    /// `DownloadNavigationObserver(web_contents, navigation_monitor)`.
    /// `navigation_monitor` is the weak reference of the monitor, or `None`.
    /// `web_contents` is `None` when there is no web contents, as in C++.
    pub fn new(
        web_contents: Option<&dyn WebContentsLoadState>,
        navigation_monitor: Option<Weak<dyn NavigationEventSink>>,
    ) -> Self {
        let mut observer = Self {
            navigation_monitor,
            is_loading: web_contents.is_some_and(|contents| contents.is_loading()),
            is_visible: web_contents
                .is_some_and(|contents| contents.visibility() != Visibility::HIDDEN),
            is_reported_loading: false,
        };
        observer.update_reported_loading();
        observer
    }

    /// `WebContentsObserver::DidStartLoading()`.
    pub fn did_start_loading(&mut self) {
        self.is_loading = true;
        self.update_reported_loading();
    }

    /// `WebContentsObserver::DidStopLoading()`.
    pub fn did_stop_loading(&mut self) {
        self.is_loading = false;
        self.update_reported_loading();
    }

    /// `WebContentsObserver::OnVisibilityChanged(visibility)`.
    pub fn on_visibility_changed(&mut self, visibility: Visibility) {
        self.is_visible = visibility != Visibility::HIDDEN;
        self.update_reported_loading();
    }

    /// `UpdateReportedLoading()`: makes `is_reported_loading` equal to
    /// `is_loading && is_visible`, and notifies the monitor of each change.
    fn update_reported_loading(&mut self) {
        let should_report = self.is_loading && self.is_visible;
        if should_report == self.is_reported_loading {
            return;
        }
        self.is_reported_loading = should_report;
        self.notify_navigation_event(if should_report {
            NavigationEvent::StartNavigation
        } else {
            NavigationEvent::NavigationComplete
        });
    }

    /// `NotifyNavigationEvent(navigation_event)`. Does nothing when the monitor
    /// is gone.
    fn notify_navigation_event(&self, navigation_event: NavigationEvent) {
        let Some(monitor) = self.navigation_monitor.as_ref().and_then(Weak::upgrade) else {
            return;
        };
        monitor.on_navigation_event(navigation_event);
    }
}

impl Drop for DownloadNavigationObserver {
    /// `~DownloadNavigationObserver()`: stops loading, which completes a
    /// reported navigation.
    fn drop(&mut self) {
        self.is_loading = false;
        self.update_reported_loading();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use super::*;

    /// `content::WebContents` with the loading state and the visibility that
    /// the tests set.
    struct FakeWebContents {
        loading: Cell<bool>,
        visibility: Cell<Visibility>,
    }

    impl FakeWebContents {
        fn new() -> Self {
            Self {
                loading: Cell::new(false),
                visibility: Cell::new(Visibility::VISIBLE),
            }
        }
    }

    impl WebContentsLoadState for FakeWebContents {
        fn is_loading(&self) -> bool {
            self.loading.get()
        }

        fn visibility(&self) -> Visibility {
            self.visibility.get()
        }
    }

    /// `MockNavigationMonitor` with a strict sequence of the calls it gets.
    #[derive(Default)]
    struct MockNavigationMonitor {
        events: RefCell<Vec<NavigationEvent>>,
    }

    impl NavigationEventSink for MockNavigationMonitor {
        fn on_navigation_event(&self, navigation_event: NavigationEvent) {
            self.events.borrow_mut().push(navigation_event);
        }
    }

    /// The fixture: the web contents, the monitor, and the observer that the
    /// tests drive. The tests call the `WebContentsObserver` methods as the
    /// page does.
    struct Fixture {
        web_contents: Rc<FakeWebContents>,
        navigation_monitor: Option<Rc<MockNavigationMonitor>>,
        observer: Option<DownloadNavigationObserver>,
    }

    impl Fixture {
        /// `SetUp()`: a visible web contents with a monitor, and an observer.
        fn new() -> Self {
            let web_contents = Rc::new(FakeWebContents::new());
            let navigation_monitor = Rc::new(MockNavigationMonitor::default());
            let observer = Self::make_observer(&web_contents, &navigation_monitor);
            Self {
                web_contents,
                navigation_monitor: Some(navigation_monitor),
                observer: Some(observer),
            }
        }

        fn make_observer(
            web_contents: &Rc<FakeWebContents>,
            navigation_monitor: &Rc<MockNavigationMonitor>,
        ) -> DownloadNavigationObserver {
            let sink: Rc<dyn NavigationEventSink> = navigation_monitor.clone();
            DownloadNavigationObserver::new(Some(web_contents.as_ref()), Some(Rc::downgrade(&sink)))
        }

        /// The events that the monitor got, then cleared. The mock is checked
        /// at each step of the C++ tests.
        fn take_events(&self) -> Vec<NavigationEvent> {
            self.navigation_monitor
                .as_ref()
                .map(|monitor| std::mem::take(&mut *monitor.events.borrow_mut()))
                .unwrap_or_default()
        }

        /// `NavigationSimulator::CreateBrowserInitiated(...)->SetKeepLoading(true)
        /// ->Commit()`: the page starts loading.
        fn commit_keep_loading(&mut self) {
            self.web_contents.loading.set(true);
            if let Some(observer) = self.observer.as_mut() {
                observer.did_start_loading();
            }
        }

        /// `navigation->StopLoading()`.
        fn stop_loading(&mut self) {
            self.web_contents.loading.set(false);
            if let Some(observer) = self.observer.as_mut() {
                observer.did_stop_loading();
            }
        }

        /// `WebContents::WasShown()`.
        fn was_shown(&mut self) {
            self.web_contents.visibility.set(Visibility::VISIBLE);
            if let Some(observer) = self.observer.as_mut() {
                observer.on_visibility_changed(Visibility::VISIBLE);
            }
        }

        /// `WebContents::WasHidden()`.
        fn was_hidden(&mut self) {
            self.web_contents.visibility.set(Visibility::HIDDEN);
            if let Some(observer) = self.observer.as_mut() {
                observer.on_visibility_changed(Visibility::HIDDEN);
            }
        }

        /// `observer_.reset()`.
        fn reset_observer(&mut self) {
            self.observer = None;
        }

        /// `observer_ = std::make_unique<DownloadNavigationObserver>(...)`.
        fn recreate_observer(&mut self) {
            if let Some(monitor) = self.navigation_monitor.clone() {
                self.observer = Some(Self::make_observer(&self.web_contents, &monitor));
            }
        }
    }

    use NavigationEvent::{NavigationComplete, StartNavigation};

    #[test]
    fn balanced_load_events() {
        let mut fixture = Fixture::new();
        fixture.commit_keep_loading();
        assert_eq!(fixture.take_events(), vec![StartNavigation]);

        // Duplicate DidStartLoading while already loading is ignored.
        if let Some(observer) = fixture.observer.as_mut() {
            observer.did_start_loading();
        }
        assert_eq!(fixture.take_events(), vec![]);

        fixture.stop_loading();
        assert_eq!(fixture.take_events(), vec![NavigationComplete]);
    }

    #[test]
    fn observer_destroyed_while_idle_does_not_notify() {
        let mut fixture = Fixture::new();
        fixture.reset_observer();
        assert_eq!(fixture.take_events(), vec![]);
    }

    #[test]
    fn observer_destroyed_while_loading_completes_navigation() {
        let mut fixture = Fixture::new();
        fixture.commit_keep_loading();
        assert_eq!(fixture.take_events(), vec![StartNavigation]);
        fixture.reset_observer();
        assert_eq!(fixture.take_events(), vec![NavigationComplete]);
    }

    #[test]
    fn navigation_monitor_destroyed_before_observer_does_not_crash() {
        let mut fixture = Fixture::new();
        fixture.commit_keep_loading();
        assert_eq!(fixture.take_events(), vec![StartNavigation]);
        // The monitor goes first, so the observer has nothing to notify.
        fixture.navigation_monitor = None;
        fixture.reset_observer();
        assert_eq!(fixture.take_events(), vec![]);
    }

    #[test]
    fn hidden_web_contents_does_not_report_loading_until_visible() {
        let mut fixture = Fixture::new();
        fixture.was_hidden();
        fixture.commit_keep_loading();
        assert_eq!(fixture.take_events(), vec![]);

        fixture.was_shown();
        assert_eq!(fixture.take_events(), vec![StartNavigation]);

        fixture.stop_loading();
        assert_eq!(fixture.take_events(), vec![NavigationComplete]);
    }

    #[test]
    fn hiding_loading_web_contents_completes_navigation() {
        let mut fixture = Fixture::new();
        fixture.commit_keep_loading();
        assert_eq!(fixture.take_events(), vec![StartNavigation]);

        fixture.was_hidden();
        assert_eq!(fixture.take_events(), vec![NavigationComplete]);

        fixture.stop_loading();
        assert_eq!(fixture.take_events(), vec![]);
    }

    #[test]
    fn constructed_while_already_visible_and_loading_reports_start_and_stop() {
        let mut fixture = Fixture::new();
        fixture.reset_observer();
        fixture.web_contents.loading.set(true);

        fixture.recreate_observer();
        assert_eq!(fixture.take_events(), vec![StartNavigation]);

        fixture.stop_loading();
        assert_eq!(fixture.take_events(), vec![NavigationComplete]);
    }
}
