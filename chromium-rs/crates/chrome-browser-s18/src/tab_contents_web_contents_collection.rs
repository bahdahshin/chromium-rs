// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/tab_contents/web_contents_collection.h` and
//! `web_contents_collection.cc`.
//!
//! [`WebContentsCollection`] forwards the events of many `WebContents` to one
//! [`WebContentsCollectionObserver`], and tells which contents each event came
//! from. For every watched contents it keeps one [`ForwardingWebContentsObserver`],
//! which observes that contents through [`WebContentsObserverBase`].
//!
//! Differences from the C++:
//!
//! - The C++ `ForwardingWebContentsObserver` is a `content::WebContentsObserver`
//!   subclass that the contents call. Here its event methods are plain methods,
//!   which the event dispatcher of the contents calls with the forwarder that
//!   [`WebContentsCollection::forwarder`] returns. The forwarder stays in the
//!   contents' observer list through [`WebContentsObserverBase`], so the
//!   registration and removal are the same as in C++.
//! - The forwarder reaches the collection through a `Weak` pointer, and the
//!   collection reaches its observer through a `Weak` pointer too. The C++
//!   observer "must outlive" the collection. If it is dropped earlier, the Rust
//!   collection makes no more calls to it.
//! - The `destroyed` event removes the forwarder from the map. A caller that
//!   runs an event must therefore hold an `Rc` to the forwarder while the event
//!   runs, as the C++ `this` pointer keeps the object alive.
//! - The map is keyed by the address of the contents, as in the C++ map. A
//!   forwarder holds a `Weak` to its contents, so that address is not reused
//!   while the forwarder exists.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use content_public_s2::navigation_handle::NavigationHandle;
use content_public_s3::web_contents::WebContents;
use content_public_s3::web_contents_observer::{ObservableWebContents, WebContentsObserverBase};

/// `WebContentsCollection::Observer`. Every method has an empty default, as in
/// the C++ class.
pub trait WebContentsCollectionObserver<W: WebContents + ObservableWebContents + ?Sized> {
    /// `WebContentsDestroyed(content::WebContents*)`.
    fn web_contents_destroyed(&self, _web_contents: &W) {}

    /// `RenderProcessGone(content::WebContents*, base::TerminationStatus)`.
    fn render_process_gone(&self, _web_contents: &W, _status: W::TerminationStatus) {}

    /// `DidFinishNavigation(content::WebContents*, content::NavigationHandle*)`.
    fn did_finish_navigation(
        &self,
        _web_contents: &W,
        _navigation_handle: &mut dyn NavigationHandle,
    ) {
    }

    /// `DidStartLoading(content::WebContents*)`.
    fn did_start_loading(&self, _web_contents: &W) {}
}

/// The state that the collection and its forwarders share: the observer and
/// the map of forwarders. The C++ collection holds these as members.
struct Shared<W: WebContents + ObservableWebContents + ?Sized> {
    observer: Weak<dyn WebContentsCollectionObserver<W>>,
    /// `web_contents_observers_`: the forwarders, by the address of their
    /// contents.
    forwarders: RefCell<BTreeMap<usize, Rc<ForwardingWebContentsObserver<W>>>>,
}

/// `WebContentsCollection::ForwardingWebContentsObserver`: observes one
/// contents and forwards its events to the collection's observer.
pub struct ForwardingWebContentsObserver<W: WebContents + ObservableWebContents + ?Sized> {
    /// The observed contents, and the registration with them.
    base: WebContentsObserverBase<W>,
    /// `observer_` and `collection_` of the C++ class.
    shared: Weak<Shared<W>>,
}

impl<W: WebContents + ObservableWebContents + ?Sized> ForwardingWebContentsObserver<W> {
    /// `ForwardingWebContentsObserver(web_contents, observer, collection)`.
    fn new(web_contents: &Rc<W>, shared: &Rc<Shared<W>>) -> Rc<Self> {
        Rc::new(Self {
            base: WebContentsObserverBase::with_web_contents(web_contents),
            shared: Rc::downgrade(shared),
        })
    }

    /// `web_contents()`: the contents this forwarder observes, or `None` once
    /// they are gone.
    pub fn web_contents(&self) -> Option<Rc<W>> {
        self.base.web_contents()
    }

    /// `WebContentsDestroyed()`. Removes this forwarder from the collection,
    /// then notifies the observer. The forwarder may be dropped by the removal,
    /// so the caller holds an `Rc` to it while this runs.
    pub fn web_contents_destroyed(&self) {
        let (Some(web_contents), Some(shared)) = (self.web_contents(), self.shared.upgrade())
        else {
            return;
        };
        shared.web_contents_destroyed(&web_contents);
    }

    /// `PrimaryMainFrameRenderProcessGone(base::TerminationStatus)`.
    pub fn primary_main_frame_render_process_gone(&self, status: W::TerminationStatus) {
        if let Some((web_contents, observer)) = self.observed() {
            observer.render_process_gone(&web_contents, status);
        }
    }

    /// `DidFinishNavigation(content::NavigationHandle*)`.
    pub fn did_finish_navigation(&self, navigation_handle: &mut dyn NavigationHandle) {
        if let Some((web_contents, observer)) = self.observed() {
            observer.did_finish_navigation(&web_contents, navigation_handle);
        }
    }

    /// `DidStartLoading()`.
    pub fn did_start_loading(&self) {
        if let Some((web_contents, observer)) = self.observed() {
            observer.did_start_loading(&web_contents);
        }
    }

    /// The contents and the live observer, for one event. `None` when the
    /// contents are gone, the collection is gone, or the observer is gone.
    fn observed(&self) -> Option<(Rc<W>, Rc<dyn WebContentsCollectionObserver<W>>)> {
        let web_contents = self.web_contents()?;
        let shared = self.shared.upgrade()?;
        let observer = shared.observer.upgrade()?;
        Some((web_contents, observer))
    }
}

impl<W: WebContents + ObservableWebContents + ?Sized> Shared<W> {
    /// `WebContentsCollection::WebContentsDestroyed`. The forwarder is removed
    /// before the observer is called, so that `RemoveObserver()` in the
    /// observer's callback does not use the removed forwarder.
    fn web_contents_destroyed(&self, web_contents: &Rc<W>) {
        // The removed forwarder is dropped at the end of this statement, after
        // the map borrow has ended.
        let removed = self.forwarders.borrow_mut().remove(&key(web_contents));
        drop(removed);
        if let Some(observer) = self.observer.upgrade() {
            observer.web_contents_destroyed(web_contents);
        }
    }
}

/// `WebContentsCollection`: watches many contents and forwards their events to
/// one observer.
pub struct WebContentsCollection<W: WebContents + ObservableWebContents + ?Sized> {
    shared: Rc<Shared<W>>,
}

/// The address of the contents, used as the key of the map.
fn key<W: ?Sized>(web_contents: &Rc<W>) -> usize {
    Rc::as_ptr(web_contents).cast::<()>() as usize
}

impl<W: WebContents + ObservableWebContents + ?Sized> WebContentsCollection<W> {
    /// `WebContentsCollection(Observer* observer)`. The observer must outlive
    /// the collection; it is held weakly.
    pub fn new(observer: &Rc<dyn WebContentsCollectionObserver<W>>) -> Self {
        Self {
            shared: Rc::new(Shared {
                observer: Rc::downgrade(observer),
                forwarders: RefCell::new(BTreeMap::new()),
            }),
        }
    }

    /// `StartObserving(content::WebContents*)`: starts forwarding the events of
    /// `web_contents` to the observer. Does nothing if it is already observed.
    pub fn start_observing(&self, web_contents: &Rc<W>) {
        let key = key(web_contents);
        if self.shared.forwarders.borrow().contains_key(&key) {
            return;
        }
        // The C++ CHECKs that the emplace inserted the element. The key was
        // absent just above, so the insert adds it.
        let forwarder = ForwardingWebContentsObserver::new(web_contents, &self.shared);
        self.shared.forwarders.borrow_mut().insert(key, forwarder);
    }

    /// `StopObserving(content::WebContents*)`: the observer receives no more
    /// events from `web_contents`.
    pub fn stop_observing(&self, web_contents: &Rc<W>) {
        // Dropped after the map borrow has ended, as dropping a forwarder
        // unregisters it from its contents.
        let removed = self
            .shared
            .forwarders
            .borrow_mut()
            .remove(&key(web_contents));
        drop(removed);
    }

    /// The forwarder of `web_contents`, if it is observed. The event dispatcher
    /// of the contents calls the events of the forwarder through this.
    pub fn forwarder(&self, web_contents: &Rc<W>) -> Option<Rc<ForwardingWebContentsObserver<W>>> {
        self.shared
            .forwarders
            .borrow()
            .get(&key(web_contents))
            .cloned()
    }
}
