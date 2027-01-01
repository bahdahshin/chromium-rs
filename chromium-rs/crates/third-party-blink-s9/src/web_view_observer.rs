// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `third_party/blink/public/web/web_view_observer.h`, and the
//! registration of `third_party/blink/renderer/core/exported/web_view_observer.cc`.
//!
//! The C++ class is a base class of the observers of a `WebView`. Its
//! registration (the constructor, `GetWebView`, `Observe` and
//! `WebViewDestroyed`) is [`WebViewObservation`], which an observer keeps as a
//! field. The view itself (`WebViewImpl`) is in no crate: it is the trait
//! [`ObservedWebView`], which keeps the `ObserverList` of its observers.
//!
//! The trait takes `&self`, because an observer is called through a shared
//! reference from an observer list. An observer that changes state keeps it in
//! a `Cell` or a `RefCell`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;
use chromium_mojom::third_party::blink::public::mojom::page::page_visibility_state::PageVisibilityState;
use chromium_mojom::third_party::blink::public::mojom::renderer_preferences::RendererPreferences;

/// The view that an observer watches: `WebView` (`WebViewImpl`) of the C++,
/// which is in no crate. The view keeps the list of its observers, an
/// `ObserverList` of `chromium_base`, which holds `Weak` references: a
/// destroyed observer is skipped.
pub trait ObservedWebView {
    /// The observers of the view, in the order they were added.
    fn observers(&self) -> &ObserverList<dyn WebViewObserver>;
}

/// The registration of a `WebViewObserver` with its view: the `raw_ptr` to the
/// view of the C++ class, and the calls that attach and detach it.
///
/// The C++ constructor attaches the observer to the view it is given, if any.
/// Here an observer starts with [`WebViewObservation::default`] and calls
/// [`WebViewObservation::observe`] with its own `Rc` once it is in one.
#[derive(Default)]
pub struct WebViewObservation {
    /// The view, which is not owned. `None` if the observer watches no view.
    web_view: RefCell<Option<Weak<dyn ObservedWebView>>>,
}

impl WebViewObservation {
    /// `GetWebView`: the view that is observed, if it is still alive.
    pub fn get_web_view(&self) -> Option<Rc<dyn ObservedWebView>> {
        self.web_view
            .borrow()
            .as_ref()
            .and_then(|weak| weak.upgrade())
    }

    /// `Observe`: stops observing the current view, then observes `web_view`
    /// if it is given. `observer` is the observer that owns this registration.
    pub fn observe(
        &self,
        web_view: Option<&Rc<dyn ObservedWebView>>,
        observer: &Rc<dyn WebViewObserver>,
    ) {
        let old = self
            .web_view
            .borrow_mut()
            .take()
            .and_then(|weak| weak.upgrade());
        if let Some(old) = old {
            old.observers().remove(observer);
        }

        *self.web_view.borrow_mut() = web_view.map(Rc::downgrade);
        if let Some(new) = web_view {
            // Remove first: an expired entry of an earlier observer at the same
            // address would otherwise make `add` skip this observer.
            new.observers().remove(observer);
            new.observers().add(observer);
        }
    }

    /// `WebViewDestroyed`: stops observing the view, then calls `on_destruct`.
    pub fn web_view_destroyed(&self, observer: &Rc<dyn WebViewObserver>) {
        self.observe(None, observer);
        observer.on_destruct();
    }
}

impl Drop for WebViewObservation {
    /// `~WebViewObserver`. The observer is being destroyed, so its `Rc` cannot
    /// be passed to the view's list to remove it. The list keeps an expired
    /// `Weak` instead, which `ObserverList::is_empty` and `notify` skip.
    fn drop(&mut self) {
        self.web_view.get_mut().take();
    }
}

/// `blink::WebViewObserver`: told about changes to a view.
pub trait WebViewObserver {
    /// `OnDestruct`: the view is being destroyed. A subclass can use this to
    /// delete itself.
    fn on_destruct(&self);

    /// `DidCommitCompositorFrame`: the output of a BeginMainFrame was committed
    /// to the compositor. This is called only for local main frames.
    fn did_commit_compositor_frame(&self) {}

    /// `DidUpdateMainFrameLayout`: the view may have a new layout, and the
    /// layout is up to date.
    fn did_update_main_frame_layout(&self) {}

    /// `OnZoomLevelChanged`: the zoom of the view has changed.
    fn on_zoom_level_changed(&self) {}

    /// `OnPageVisibilityChanged`: the visibility of the view has changed.
    fn on_page_visibility_changed(&self, _visibility_state: PageVisibilityState) {}

    /// `OnRendererPreferencesUpdated`: the renderer preferences have changed.
    fn on_renderer_preferences_updated(&self, _preferences: &RendererPreferences) {}
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    /// A view with its observer list, as `WebViewImpl` has.
    #[derive(Default)]
    struct FakeView {
        observers: ObserverList<dyn WebViewObserver>,
    }

    impl ObservedWebView for FakeView {
        fn observers(&self) -> &ObserverList<dyn WebViewObserver> {
            &self.observers
        }
    }

    /// An observer that counts the calls of `on_destruct`.
    #[derive(Default)]
    struct FakeObserver {
        observation: WebViewObservation,
        destructs: Cell<u32>,
    }

    impl WebViewObserver for FakeObserver {
        fn on_destruct(&self) {
            self.destructs.set(self.destructs.get() + 1);
        }
    }

    fn observer_as_dyn(observer: &Rc<FakeObserver>) -> Rc<dyn WebViewObserver> {
        Rc::clone(observer) as Rc<dyn WebViewObserver>
    }

    fn view_as_dyn(view: &Rc<FakeView>) -> Rc<dyn ObservedWebView> {
        Rc::clone(view) as Rc<dyn ObservedWebView>
    }

    /// The observers of `view` that are alive.
    fn is_observed(view: &FakeView, observer: &Rc<dyn WebViewObserver>) -> bool {
        view.observers.has(observer)
    }

    #[test]
    fn observe_attaches_and_get_web_view_returns_the_view() {
        let view = Rc::new(FakeView::default());
        let view_dyn = view_as_dyn(&view);
        let observer = Rc::new(FakeObserver::default());
        let observer_dyn = observer_as_dyn(&observer);

        assert!(observer.observation.get_web_view().is_none());
        observer.observation.observe(Some(&view_dyn), &observer_dyn);

        assert!(is_observed(&view, &observer_dyn));
        let got = observer
            .observation
            .get_web_view()
            .expect("the view is set");
        assert!(std::ptr::addr_eq(Rc::as_ptr(&got), Rc::as_ptr(&view_dyn)));
    }

    #[test]
    fn observe_again_moves_the_observer_to_the_new_view() {
        let first = Rc::new(FakeView::default());
        let second = Rc::new(FakeView::default());
        let first_dyn = view_as_dyn(&first);
        let second_dyn = view_as_dyn(&second);
        let observer = Rc::new(FakeObserver::default());
        let observer_dyn = observer_as_dyn(&observer);

        observer
            .observation
            .observe(Some(&first_dyn), &observer_dyn);
        observer
            .observation
            .observe(Some(&second_dyn), &observer_dyn);

        assert!(!is_observed(&first, &observer_dyn));
        assert!(is_observed(&second, &observer_dyn));
        // Observing the same view again keeps one registration.
        observer
            .observation
            .observe(Some(&second_dyn), &observer_dyn);
        assert!(is_observed(&second, &observer_dyn));
    }

    #[test]
    fn observe_none_detaches_from_the_view() {
        let view = Rc::new(FakeView::default());
        let view_dyn = view_as_dyn(&view);
        let observer = Rc::new(FakeObserver::default());
        let observer_dyn = observer_as_dyn(&observer);

        observer.observation.observe(Some(&view_dyn), &observer_dyn);
        observer.observation.observe(None, &observer_dyn);

        assert!(!is_observed(&view, &observer_dyn));
        assert!(observer.observation.get_web_view().is_none());
        assert_eq!(observer.destructs.get(), 0);
    }

    #[test]
    fn web_view_destroyed_detaches_and_calls_on_destruct_once() {
        let view = Rc::new(FakeView::default());
        let view_dyn = view_as_dyn(&view);
        let observer = Rc::new(FakeObserver::default());
        let observer_dyn = observer_as_dyn(&observer);

        observer.observation.observe(Some(&view_dyn), &observer_dyn);
        observer.observation.web_view_destroyed(&observer_dyn);

        assert!(!is_observed(&view, &observer_dyn));
        assert!(observer.observation.get_web_view().is_none());
        assert_eq!(observer.destructs.get(), 1);
    }

    #[test]
    fn a_dropped_view_is_not_returned() {
        let observer = Rc::new(FakeObserver::default());
        let observer_dyn = observer_as_dyn(&observer);
        {
            let view = Rc::new(FakeView::default());
            let view_dyn = view_as_dyn(&view);
            observer.observation.observe(Some(&view_dyn), &observer_dyn);
            assert!(observer.observation.get_web_view().is_some());
        }
        assert!(observer.observation.get_web_view().is_none());
    }

    #[test]
    fn a_dropped_observer_is_skipped_by_the_view() {
        let view = Rc::new(FakeView::default());
        let view_dyn = view_as_dyn(&view);
        {
            let observer = Rc::new(FakeObserver::default());
            let observer_dyn = observer_as_dyn(&observer);
            observer.observation.observe(Some(&view_dyn), &observer_dyn);
        }
        assert!(view.observers.is_empty());
    }
}
