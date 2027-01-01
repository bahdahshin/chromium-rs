// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ttc/core/voice_focused_contents_tracker_desktop.h`
//! and `voice_focused_contents_tracker_desktop.cc`, and of the static
//! `VoiceFocusedContentsTracker::Create(Profile&)` that picks this desktop
//! subclass (`voice_focused_contents_tracker_desktop.cc`, line 12).
//!
//! The desktop tracker binds to one browser window, the last activated tabbed
//! window of the profile, and follows its active tab. It also follows the
//! profile's browser collection, so that it binds to another window when the
//! bound one closes.
//!
//! The C++ class is the tracker and the collection observer at once. Here the
//! platform part of the base tracker is [`DesktopSource`], the collection
//! observer is [`CollectionObserver`], and both share [`DesktopState`].
//!
//! What no crate has is a trait here, with the calls that the desktop tracker
//! makes:
//!
//! - [`ProfileBrowserCollection`] is `chrome/browser/ui/browser_window/public/profile_browser_collection.h`.
//!   Its `BrowserCollection` base is the observer list of
//!   [`BrowserCollectionObserver`].
//! - [`DesktopBrowserWindow`] holds the three calls of
//!   `BrowserWindowInterface` that the tracker makes:
//!   `RegisterActiveTabDidChange`, `GetActiveTabInterface` and `GetType`. A
//!   blanket impl gives them for chrome-browser-s8's `BrowserWindowInterface`.
//! - [`DesktopTab`] is `tabs::TabInterface::GetContents()`.
//!
//! Differences from the C++:
//!
//! - The C++ holds the bound browser as a raw pointer. Here it is a `Weak`,
//!   which is what [`DesktopBrowserWindow::get_weak_ptr`] gives.
//! - The C++ `ScopedObservation` and `CallbackListSubscription` are the
//!   [`Subscription`] values that the traits return. Dropping the tracker drops
//!   them, which removes the observation and the active tab callback.
//! - The active tab callback holds a `Weak` to the shared state, so that the
//!   browser window does not keep the tracker alive.
//! - The C++ `CHECK_EQ(browser, bound_browser_)` is an `assert!`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chrome_browser_s8::ui::browser_window::public::browser_window_interface::{
    ActiveTabChangeCallback, BrowserWindowInterface, BrowserWindowType,
};
use chromium_base::observers::Subscription;
use chromium_base::task::TaskQueue;

use crate::ttc_core_voice_focused_contents_tracker::{
    ActiveTabSource, VoiceFocusedContentsTracker,
};

/// `tabs::TabInterface`, the calls that the desktop tracker makes.
pub trait DesktopTab {
    /// `content::WebContents`.
    type WebContents: ?Sized;

    /// `GetContents()`. `None` is the null pointer.
    fn get_contents(&self) -> Option<Rc<Self::WebContents>>;
}

/// The calls of `BrowserWindowInterface` that the desktop tracker makes.
pub trait DesktopBrowserWindow: Sized {
    /// `tabs::TabInterface`.
    type Tab: DesktopTab + ?Sized;

    /// `RegisterActiveTabDidChange(callback)`. The callback is removed when the
    /// returned subscription is dropped.
    fn register_active_tab_did_change(
        &self,
        callback: ActiveTabChangeCallback<Self>,
    ) -> Subscription;

    /// `GetActiveTabInterface()`. `None` is the null pointer.
    fn get_active_tab_interface(&self) -> Option<&Self::Tab>;

    /// `GetType()`.
    fn get_type(&self) -> BrowserWindowType;

    /// `GetWeakPtr()`.
    fn get_weak_ptr(&self) -> Weak<Self>;
}

impl<B: BrowserWindowInterface> DesktopBrowserWindow for B
where
    B::TabInterface: DesktopTab,
{
    type Tab = B::TabInterface;

    fn register_active_tab_did_change(
        &self,
        callback: ActiveTabChangeCallback<Self>,
    ) -> Subscription {
        BrowserWindowInterface::register_active_tab_did_change(self, callback)
    }

    fn get_active_tab_interface(&self) -> Option<&Self::Tab> {
        BrowserWindowInterface::get_active_tab_interface(self)
    }

    fn get_type(&self) -> BrowserWindowType {
        BrowserWindowInterface::get_type(self)
    }

    fn get_weak_ptr(&self) -> Weak<Self> {
        BrowserWindowInterface::get_weak_ptr(self)
    }
}

/// `BrowserCollectionObserver`. The methods have empty defaults, as in the C++
/// class.
pub trait BrowserCollectionObserver<B> {
    /// `OnBrowserActivated(BrowserWindowInterface*)`.
    fn on_browser_activated(&self, _browser: &B) {}

    /// `OnBrowserClosed(BrowserWindowInterface*)`.
    fn on_browser_closed(&self, _browser: &B) {}
}

/// `ProfileBrowserCollection`: the calls that the desktop tracker makes on it.
pub trait ProfileBrowserCollection: Sized + 'static {
    /// `Profile`.
    type Profile: ?Sized;

    /// `BrowserWindowInterface`.
    type Browser: DesktopBrowserWindow;

    /// `ProfileBrowserCollection::GetForProfile(profile)`. `None` is the null
    /// pointer. The collection is owned by the profile, so it is held weakly.
    fn get_for_profile(profile: &Self::Profile) -> Option<Weak<Self>>;

    /// `FindTabbedBrowser()`: the most recently activated tabbed browser, or
    /// `None`.
    fn find_tabbed_browser(&self) -> Option<Weak<Self::Browser>>;

    /// `ScopedObservation::Observe(this)`. The observer is removed when the
    /// returned subscription is dropped.
    fn observe(&self, observer: Weak<dyn BrowserCollectionObserver<Self::Browser>>)
        -> Subscription;
}

/// The collection observer of the desktop tracker, and its observation of the
/// collection.
type CollectionObservation<C> = (
    Rc<dyn BrowserCollectionObserver<<C as ProfileBrowserCollection>::Browser>>,
    Subscription,
);

/// The contents type of the desktop tracker for the collection `C`.
type Contents<C> = <<<C as ProfileBrowserCollection>::Browser as DesktopBrowserWindow>::Tab as DesktopTab>::WebContents;

/// The state that the desktop tracker, its platform part and its collection
/// observer share. The C++ class holds these members.
struct DesktopState<C: ProfileBrowserCollection> {
    /// `bound_browser_`: the browser window the tracker is bound to.
    bound_browser: RefCell<Option<Weak<C::Browser>>>,
    /// `active_tab_subscription_`.
    active_tab_subscription: RefCell<Option<Subscription>>,
    /// The collection of the profile, which the C++ class observes. `None` when
    /// the profile has none.
    collection: Option<Weak<C>>,
    /// `browser_collection_observation_`: the collection observer and its
    /// observation. The state holds the observer, which holds the state weakly.
    observation: RefCell<Option<CollectionObservation<C>>>,
    /// The base tracker, which the desktop tracker notifies.
    tracker: RefCell<Weak<VoiceFocusedContentsTracker<DesktopSource<C>>>>,
}

impl<C: ProfileBrowserCollection> DesktopState<C> {
    /// `BindToBrowser(browser)`.
    fn bind_to_browser(self: &Rc<Self>, browser: Option<Weak<C::Browser>>) {
        let current = self.bound_browser.borrow().clone();
        let same = match (&current, &browser) {
            (None, None) => true,
            (Some(current), Some(browser)) => Weak::ptr_eq(current, browser),
            _ => false,
        };
        if same {
            return;
        }
        let had_active_contents = current.is_some();
        // The C++ assigns `{}` to the subscription first, which removes the
        // callback from the old browser. The old subscription is dropped
        // outside of the borrow.
        let old_subscription = self.active_tab_subscription.borrow_mut().take();
        drop(old_subscription);
        *self.bound_browser.borrow_mut() = browser.clone();
        let bound = browser.as_ref().and_then(Weak::upgrade);
        if let Some(bound) = bound {
            let state = Rc::downgrade(self);
            let callback: ActiveTabChangeCallback<C::Browser> =
                Rc::new(move |changed: &C::Browser| {
                    if let Some(state) = state.upgrade() {
                        state.on_bound_browser_active_tab_changed(changed);
                    }
                });
            let subscription = bound.register_active_tab_did_change(callback);
            *self.active_tab_subscription.borrow_mut() = Some(subscription);
        }
        if had_active_contents || self.active_web_contents().is_some() {
            self.notify_voice_focused_contents_changed();
        }
    }

    /// `OnBoundBrowserActiveTabChanged(browser)`.
    fn on_bound_browser_active_tab_changed(&self, browser: &C::Browser) {
        let bound = self.bound_browser.borrow().clone();
        assert!(
            bound.is_some_and(|bound| Weak::ptr_eq(&bound, &browser.get_weak_ptr())),
            "the active tab of a browser that is not bound changed"
        );
        self.notify_voice_focused_contents_changed();
    }

    /// `GetActiveWebContents()` of the desktop tracker, with the bound browser.
    fn active_web_contents(&self) -> Option<Rc<Contents<C>>> {
        let bound = self.bound_browser.borrow().clone()?;
        let browser = bound.upgrade()?;
        let active_tab = browser.get_active_tab_interface()?;
        active_tab.get_contents()
    }

    /// `NotifyVoiceFocusedContentsChanged()` of the base tracker, if it exists.
    fn notify_voice_focused_contents_changed(&self) {
        let tracker = self.tracker.borrow().upgrade();
        if let Some(tracker) = tracker {
            tracker.notify_voice_focused_contents_changed();
        }
    }
}

/// The platform part of the base tracker for the desktop: `GetActiveWebContents`
/// and `GetActiveBrowserWindow` of `VoiceFocusedContentsTrackerDesktop`.
pub struct DesktopSource<C: ProfileBrowserCollection> {
    state: Rc<DesktopState<C>>,
}

impl<C: ProfileBrowserCollection> ActiveTabSource for DesktopSource<C> {
    type WebContents = Contents<C>;
    type BrowserWindow = C::Browser;

    /// `GetActiveWebContents()`: the contents of the active tab of the bound
    /// browser, or `None`.
    fn get_active_web_contents(&self) -> Option<Rc<Contents<C>>> {
        self.state.active_web_contents()
    }

    /// `GetActiveBrowserWindow()`: the bound browser, or `None`.
    fn get_active_browser_window(&self) -> Option<Rc<C::Browser>> {
        let bound = self.state.bound_browser.borrow().clone()?;
        bound.upgrade()
    }
}

/// The collection observer of the desktop tracker. It holds the state weakly.
struct CollectionObserver<C: ProfileBrowserCollection> {
    state: Weak<DesktopState<C>>,
}

impl<C: ProfileBrowserCollection> BrowserCollectionObserver<C::Browser> for CollectionObserver<C> {
    /// `OnBrowserActivated(browser)`.
    fn on_browser_activated(&self, browser: &C::Browser) {
        // Tools and page context act on tabs, so app and popup windows don't
        // take over from the last tabbed window.
        if browser.get_type() != BrowserWindowType::Normal {
            return;
        }
        if let Some(state) = self.state.upgrade() {
            state.bind_to_browser(Some(browser.get_weak_ptr()));
        }
    }

    /// `OnBrowserClosed(browser)`.
    fn on_browser_closed(&self, browser: &C::Browser) {
        let Some(state) = self.state.upgrade() else {
            return;
        };
        let bound = state.bound_browser.borrow().clone();
        let Some(bound) = bound else {
            return;
        };
        if !Weak::ptr_eq(&bound, &browser.get_weak_ptr()) {
            return;
        }
        let next = state
            .collection
            .as_ref()
            .and_then(Weak::upgrade)
            .and_then(|collection| collection.find_tabbed_browser());
        state.bind_to_browser(next);
    }
}

/// `VoiceFocusedContentsTracker::Create(Profile& profile)` on the desktop: the
/// tracker of `profile`, which is bound to its last activated tabbed browser.
/// The first notification is posted to `queue`.
pub fn create<C>(
    profile: &C::Profile,
    queue: &TaskQueue,
) -> Rc<VoiceFocusedContentsTracker<DesktopSource<C>>>
where
    C: ProfileBrowserCollection,
{
    let collection = C::get_for_profile(profile);
    let state = Rc::new(DesktopState {
        bound_browser: RefCell::new(None),
        active_tab_subscription: RefCell::new(None),
        collection: collection.clone(),
        observation: RefCell::new(None),
        tracker: RefCell::new(Weak::new()),
    });
    let tracker = VoiceFocusedContentsTracker::new(
        DesktopSource {
            state: Rc::clone(&state),
        },
        queue,
    );
    *state.tracker.borrow_mut() = Rc::downgrade(&tracker);
    // Without a collection, the C++ constructor returns here: nothing is
    // observed and nothing is bound.
    let Some(live) = collection.as_ref().and_then(Weak::upgrade) else {
        return tracker;
    };
    let observer: Rc<dyn BrowserCollectionObserver<C::Browser>> = Rc::new(CollectionObserver {
        state: Rc::downgrade(&state),
    });
    let subscription = live.observe(Rc::downgrade(&observer));
    *state.observation.borrow_mut() = Some((observer, subscription));
    state.bind_to_browser(live.find_tabbed_browser());
    tracker
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::observers::CallbackList;

    /// A tab whose contents the test changes.
    struct FakeTab {
        contents: RefCell<Option<Rc<u32>>>,
    }

    impl DesktopTab for FakeTab {
        type WebContents = u32;

        fn get_contents(&self) -> Option<Rc<u32>> {
            self.contents.borrow().clone()
        }
    }

    /// A browser window. Its active tab changes when the test says so, and the
    /// callbacks registered with it are removed when their subscriptions drop.
    struct FakeBrowser {
        me: Weak<FakeBrowser>,
        kind: BrowserWindowType,
        tab: FakeTab,
        active_tab_callbacks: CallbackList<FakeBrowser>,
    }

    impl FakeBrowser {
        fn new(kind: BrowserWindowType, contents: Option<u32>) -> Rc<Self> {
            Rc::new_cyclic(|me| Self {
                me: me.clone(),
                kind,
                tab: FakeTab {
                    contents: RefCell::new(contents.map(Rc::new)),
                },
                active_tab_callbacks: CallbackList::default(),
            })
        }

        fn set_contents(&self, contents: Option<u32>) {
            *self.tab.contents.borrow_mut() = contents.map(Rc::new);
        }

        /// The active tab of this window changed.
        fn change_active_tab(&self) {
            self.active_tab_callbacks.notify(self);
        }

        fn has_active_tab_callback(&self) -> bool {
            !self.active_tab_callbacks.is_empty()
        }
    }

    impl DesktopBrowserWindow for FakeBrowser {
        type Tab = FakeTab;

        fn register_active_tab_did_change(
            &self,
            callback: ActiveTabChangeCallback<Self>,
        ) -> Subscription {
            self.active_tab_callbacks
                .add(move |browser: &FakeBrowser| (*callback)(browser))
        }

        fn get_active_tab_interface(&self) -> Option<&FakeTab> {
            Some(&self.tab)
        }

        fn get_type(&self) -> BrowserWindowType {
            self.kind
        }

        fn get_weak_ptr(&self) -> Weak<Self> {
            self.me.clone()
        }
    }

    /// The events of the fake collection.
    enum Lifecycle {
        Activated(Rc<FakeBrowser>),
        Closed(Rc<FakeBrowser>),
    }

    /// A browser collection. Its observers are kept by the callback list, so
    /// the subscriptions remove them.
    struct FakeCollection {
        tabbed: RefCell<Option<Weak<FakeBrowser>>>,
        lifecycle: CallbackList<Lifecycle>,
    }

    impl FakeCollection {
        fn new(tabbed: Option<&Rc<FakeBrowser>>) -> Rc<Self> {
            Rc::new(Self {
                tabbed: RefCell::new(tabbed.map(Rc::downgrade)),
                lifecycle: CallbackList::default(),
            })
        }

        fn activate(&self, browser: &Rc<FakeBrowser>) {
            self.lifecycle
                .notify(&Lifecycle::Activated(Rc::clone(browser)));
        }

        fn close(&self, browser: &Rc<FakeBrowser>) {
            self.lifecycle
                .notify(&Lifecycle::Closed(Rc::clone(browser)));
        }

        fn has_observer(&self) -> bool {
            !self.lifecycle.is_empty()
        }
    }

    /// The profile. It has a collection unless the test removes it.
    struct FakeProfile {
        collection: Option<Weak<FakeCollection>>,
    }

    impl ProfileBrowserCollection for FakeCollection {
        type Profile = FakeProfile;
        type Browser = FakeBrowser;

        fn get_for_profile(profile: &FakeProfile) -> Option<Weak<Self>> {
            profile.collection.clone()
        }

        fn find_tabbed_browser(&self) -> Option<Weak<FakeBrowser>> {
            self.tabbed.borrow().clone()
        }

        fn observe(
            &self,
            observer: Weak<dyn BrowserCollectionObserver<FakeBrowser>>,
        ) -> Subscription {
            self.lifecycle.add(move |event: &Lifecycle| {
                let Some(observer) = observer.upgrade() else {
                    return;
                };
                match event {
                    Lifecycle::Activated(browser) => observer.on_browser_activated(browser),
                    Lifecycle::Closed(browser) => observer.on_browser_closed(browser),
                }
            })
        }
    }

    /// Records every notification of the base tracker.
    #[derive(Default)]
    struct Recorder {
        calls: RefCell<Vec<Option<u32>>>,
    }

    impl crate::ttc_core_voice_focused_contents_tracker::VoiceFocusedContentsObserver<u32>
        for Recorder
    {
        fn on_voice_focused_contents_changed(&self, web_contents: Option<&u32>) {
            self.calls.borrow_mut().push(web_contents.copied());
        }
    }

    struct Setup {
        queue: TaskQueue,
        tracker: Rc<VoiceFocusedContentsTracker<DesktopSource<FakeCollection>>>,
        recorder: Rc<Recorder>,
        _keep_observer: Rc<
            dyn crate::ttc_core_voice_focused_contents_tracker::VoiceFocusedContentsObserver<u32>,
        >,
    }

    /// Creates the tracker for a profile whose collection has `tabbed` as its
    /// tabbed browser, and observes the tracker.
    fn setup(collection: &Rc<FakeCollection>) -> Setup {
        let profile = FakeProfile {
            collection: Some(Rc::downgrade(collection)),
        };
        let queue = TaskQueue::default();
        let tracker = create::<FakeCollection>(&profile, &queue);
        let recorder = Rc::new(Recorder::default());
        let keep_observer: Rc<
            dyn crate::ttc_core_voice_focused_contents_tracker::VoiceFocusedContentsObserver<u32>,
        > = recorder.clone();
        tracker.add_observer(&keep_observer);
        Setup {
            queue,
            tracker,
            recorder,
            _keep_observer: keep_observer,
        }
    }

    #[test]
    fn without_a_collection_nothing_is_bound() {
        let profile = FakeProfile { collection: None };
        let queue = TaskQueue::default();
        let tracker = create::<FakeCollection>(&profile, &queue);
        assert!(tracker.get_active_browser_window().is_none());
        assert!(tracker.get_active_web_contents().is_none());
        let recorder = Rc::new(Recorder::default());
        let keep_observer: Rc<
            dyn crate::ttc_core_voice_focused_contents_tracker::VoiceFocusedContentsObserver<u32>,
        > = recorder.clone();
        tracker.add_observer(&keep_observer);
        queue.run_until_idle();
        assert_eq!(*recorder.calls.borrow(), vec![None]);
    }

    #[test]
    fn binds_to_the_tabbed_browser_at_creation() {
        let browser = FakeBrowser::new(BrowserWindowType::Normal, Some(7));
        let collection = FakeCollection::new(Some(&browser));
        let setup = setup(&collection);
        let bound = setup.tracker.get_active_browser_window().expect("bound");
        assert!(Rc::ptr_eq(&bound, &browser));
        assert_eq!(setup.tracker.get_active_web_contents().as_deref(), Some(&7));
        // The first notification is posted, so the observer gets the contents
        // when the queue runs.
        assert!(setup.recorder.calls.borrow().is_empty());
        setup.queue.run_until_idle();
        assert_eq!(*setup.recorder.calls.borrow(), vec![Some(7)]);
    }

    #[test]
    fn a_tab_without_contents_gives_none() {
        let browser = FakeBrowser::new(BrowserWindowType::Normal, None);
        let collection = FakeCollection::new(Some(&browser));
        let setup = setup(&collection);
        assert!(setup.tracker.get_active_browser_window().is_some());
        assert!(setup.tracker.get_active_web_contents().is_none());
    }

    #[test]
    fn no_tabbed_browser_at_creation_binds_on_activation() {
        let collection = FakeCollection::new(None);
        let setup = setup(&collection);
        assert!(setup.tracker.get_active_browser_window().is_none());
        let browser = FakeBrowser::new(BrowserWindowType::Normal, Some(5));
        collection.activate(&browser);
        assert!(Rc::ptr_eq(
            &setup.tracker.get_active_browser_window().expect("bound"),
            &browser
        ));
        // The binding had no contents before and has some now, so the
        // observer is notified at once. That also cancels the first
        // notification that was posted at creation.
        assert_eq!(*setup.recorder.calls.borrow(), vec![Some(5)]);
        setup.queue.run_until_idle();
        assert_eq!(*setup.recorder.calls.borrow(), vec![Some(5)]);
    }

    #[test]
    fn activating_a_normal_browser_rebinds_and_notifies() {
        let first = FakeBrowser::new(BrowserWindowType::Normal, Some(7));
        let collection = FakeCollection::new(Some(&first));
        let setup = setup(&collection);
        setup.queue.run_until_idle();
        let second = FakeBrowser::new(BrowserWindowType::Normal, Some(9));
        collection.activate(&second);
        assert!(Rc::ptr_eq(
            &setup.tracker.get_active_browser_window().expect("bound"),
            &second
        ));
        assert_eq!(*setup.recorder.calls.borrow(), vec![Some(7), Some(9)]);
    }

    #[test]
    fn activating_an_app_or_popup_window_does_not_rebind() {
        let first = FakeBrowser::new(BrowserWindowType::Normal, Some(7));
        let collection = FakeCollection::new(Some(&first));
        let setup = setup(&collection);
        setup.queue.run_until_idle();
        for kind in [
            BrowserWindowType::Popup,
            BrowserWindowType::App,
            BrowserWindowType::AppPopup,
        ] {
            let other = FakeBrowser::new(kind, Some(9));
            collection.activate(&other);
        }
        assert!(Rc::ptr_eq(
            &setup.tracker.get_active_browser_window().expect("bound"),
            &first
        ));
        assert_eq!(*setup.recorder.calls.borrow(), vec![Some(7)]);
    }

    #[test]
    fn active_tab_change_of_the_bound_browser_notifies() {
        let browser = FakeBrowser::new(BrowserWindowType::Normal, Some(7));
        let collection = FakeCollection::new(Some(&browser));
        let setup = setup(&collection);
        setup.queue.run_until_idle();
        browser.set_contents(Some(11));
        browser.change_active_tab();
        assert_eq!(*setup.recorder.calls.borrow(), vec![Some(7), Some(11)]);
    }

    #[test]
    fn closing_the_bound_browser_binds_to_the_tabbed_browser() {
        let first = FakeBrowser::new(BrowserWindowType::Normal, Some(7));
        let collection = FakeCollection::new(Some(&first));
        let setup = setup(&collection);
        setup.queue.run_until_idle();
        let second = FakeBrowser::new(BrowserWindowType::Normal, Some(9));
        collection.activate(&second);
        // The tabbed browser is now the first one again.
        *collection.tabbed.borrow_mut() = Some(Rc::downgrade(&first));
        collection.close(&second);
        assert!(Rc::ptr_eq(
            &setup.tracker.get_active_browser_window().expect("bound"),
            &first
        ));
        assert_eq!(
            *setup.recorder.calls.borrow(),
            vec![Some(7), Some(9), Some(7)]
        );
        // The second browser's active tab callback was removed with its
        // subscription when the binding moved.
        assert!(!second.has_active_tab_callback());
    }

    #[test]
    fn closing_another_browser_does_nothing() {
        let first = FakeBrowser::new(BrowserWindowType::Normal, Some(7));
        let collection = FakeCollection::new(Some(&first));
        let setup = setup(&collection);
        setup.queue.run_until_idle();
        let other = FakeBrowser::new(BrowserWindowType::Normal, Some(9));
        collection.close(&other);
        assert!(Rc::ptr_eq(
            &setup.tracker.get_active_browser_window().expect("bound"),
            &first
        ));
        assert_eq!(*setup.recorder.calls.borrow(), vec![Some(7)]);
    }

    #[test]
    fn closing_the_bound_browser_with_no_other_tabbed_browser_unbinds() {
        let first = FakeBrowser::new(BrowserWindowType::Normal, Some(7));
        let collection = FakeCollection::new(Some(&first));
        let setup = setup(&collection);
        setup.queue.run_until_idle();
        *collection.tabbed.borrow_mut() = None;
        collection.close(&first);
        assert!(setup.tracker.get_active_browser_window().is_none());
        assert!(setup.tracker.get_active_web_contents().is_none());
        assert_eq!(*setup.recorder.calls.borrow(), vec![Some(7), None]);
    }

    #[test]
    fn a_browser_that_is_no_longer_bound_does_not_notify() {
        let first = FakeBrowser::new(BrowserWindowType::Normal, Some(7));
        let collection = FakeCollection::new(Some(&first));
        let setup = setup(&collection);
        setup.queue.run_until_idle();
        let second = FakeBrowser::new(BrowserWindowType::Normal, Some(9));
        collection.activate(&second);
        first.change_active_tab();
        assert_eq!(*setup.recorder.calls.borrow(), vec![Some(7), Some(9)]);
    }

    #[test]
    fn dropping_the_tracker_removes_the_observation() {
        let browser = FakeBrowser::new(BrowserWindowType::Normal, Some(7));
        let collection = FakeCollection::new(Some(&browser));
        let setup = setup(&collection);
        assert!(collection.has_observer());
        assert!(browser.has_active_tab_callback());
        let Setup {
            queue: _,
            tracker,
            recorder: _,
            _keep_observer: _,
        } = setup;
        drop(tracker);
        assert!(!collection.has_observer());
        assert!(!browser.has_active_tab_callback());
    }

    #[test]
    fn the_profile_without_a_live_collection_binds_nothing() {
        let browser = FakeBrowser::new(BrowserWindowType::Normal, Some(7));
        let collection = FakeCollection::new(Some(&browser));
        let profile = FakeProfile {
            collection: Some(Rc::downgrade(&collection)),
        };
        drop(collection);
        let queue = TaskQueue::default();
        let tracker = create::<FakeCollection>(&profile, &queue);
        assert!(tracker.get_active_browser_window().is_none());
    }
}
