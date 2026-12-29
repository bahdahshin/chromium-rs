// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/content/browser/password_protection/request_canceler_content.{h,cc}`,
//! and of the `RequestCanceler::CreateRequestCanceler` overload that takes a
//! `content::WebContents`.
//!
//! The C++ `RequestCancelerContent` is a `RequestCanceler` and a
//! `content::WebContentsObserver`. Here it holds both. The factory returns the
//! type itself, not a `unique_ptr<RequestCanceler>`: a Rust struct cannot be
//! a base class.
//!
//! The observer handles only `WebContentsDestroyed`. The other events of
//! `WebContentsObserver` keep their empty default bodies, so every associated
//! type of the trait is `()`.

use std::rc::Rc;

use content_public_s3::web_contents::WebContents;
use content_public_s3::web_contents_observer::{
    ObservableWebContents, WebContentsObserver, WebContentsObserverBase,
};

use crate::request_canceler::{RequestCanceler, WeakCancelableRequest};

/// `RequestCancelerContent`: cancels the request when the contents are
/// destroyed.
pub struct RequestCancelerContent<W: WebContents + ObservableWebContents + ?Sized> {
    canceler: RequestCanceler,
    observer: WebContentsObserverBase<W>,
}

impl<W: WebContents + ObservableWebContents + ?Sized> RequestCancelerContent<W> {
    /// `RequestCancelerContent(request, web_contents)`. A null `web_contents`
    /// (`None`) observes nothing.
    pub fn new(request: WeakCancelableRequest, web_contents: Option<&Rc<W>>) -> Self {
        let mut observer = WebContentsObserverBase::new();
        observer.observe(web_contents);
        Self {
            canceler: RequestCanceler::new(request),
            observer,
        }
    }

    /// The `RequestCanceler` base of the C++ class.
    pub fn canceler(&self) -> &RequestCanceler {
        &self.canceler
    }
}

/// The body of `RequestCancelerContent::WebContentsDestroyed`: cancels the
/// request if it still exists, not because of a timeout.
fn cancel_on_web_contents_destroyed(canceler: &RequestCanceler) {
    if let Some(request) = canceler.request().upgrade() {
        request.borrow_mut().cancel(false);
    }
}

/// `RequestCanceler::CreateRequestCanceler(base::WeakPtr<CancelableRequest>,
/// content::WebContents*)`.
pub fn create_request_canceler<W: WebContents + ObservableWebContents + ?Sized>(
    request: WeakCancelableRequest,
    web_contents: Option<&Rc<W>>,
) -> RequestCancelerContent<W> {
    RequestCancelerContent::new(request, web_contents)
}

impl<W: WebContents + ObservableWebContents + ?Sized> WebContentsObserver<W>
    for RequestCancelerContent<W>
{
    type RenderProcessHost = ();
    type MediaSession = ();
    type MediaPlayerId = ();
    type LifecycleState = ();
    type RequestDestination = ();
    type CookieAccessDetails = ();
    type TrustTokenAccessDetails = ();
    type SharedDictionaryAccessDetails = ();
    type DeviceBoundSessionAccess = ();
    type StorageTypeAccessed = ();
    type LoadCommittedDetails = ();
    type PrunedDetails = ();
    type EntryChangedDetails = ();
    type FocusedNodeDetails = ();
    type ResourceLoadInfo = ();
    type ViewportFit = ();
    type VirtualKeyboardMode = ();
    type AxUpdatesAndEvents = ();
    type AxLocationAndScrollUpdates = ();
    type PreferredColorScheme = ();
    type ResourceRequest = ();

    fn base(&self) -> &WebContentsObserverBase<W> {
        &self.observer
    }

    /// `WebContentsDestroyed()`: cancels the request, not because of a timeout.
    fn web_contents_destroyed(&self) {
        cancel_on_web_contents_destroyed(&self.canceler);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::request_canceler::CancelableRequest;
    use std::cell::RefCell;

    struct Recorder {
        canceled_with: Option<bool>,
    }

    impl CancelableRequest for Recorder {
        fn cancel(&mut self, timed_out: bool) {
            self.canceled_with = Some(timed_out);
        }
    }

    // The tests call `cancel_on_web_contents_destroyed`, the body of
    // `WebContentsDestroyed`. The trait impl needs a full `WebContents`, which
    // a test cannot build.

    #[test]
    fn destroyed_cancels_the_request_without_timeout() {
        let concrete = Rc::new(RefCell::new(Recorder {
            canceled_with: None,
        }));
        let request: Rc<RefCell<dyn CancelableRequest>> = concrete.clone();
        let canceler = RequestCanceler::new(Rc::downgrade(&request));
        cancel_on_web_contents_destroyed(&canceler);
        assert_eq!(concrete.borrow().canceled_with, Some(false));
    }

    #[test]
    fn destroyed_does_nothing_when_the_request_is_gone() {
        let canceler = {
            let concrete = Rc::new(RefCell::new(Recorder {
                canceled_with: None,
            }));
            let request: Rc<RefCell<dyn CancelableRequest>> = concrete;
            RequestCanceler::new(Rc::downgrade(&request))
        };
        assert!(canceler.request().upgrade().is_none());
        // Nothing is left to cancel, and the event must not panic.
        cancel_on_web_contents_destroyed(&canceler);
    }
}
