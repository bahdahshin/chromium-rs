// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/platform/weak_wrapper_resource_load_info_notifier.h`
//! and `third_party/blink/renderer/platform/exported/weak_wrapper_resource_load_info_notifier.cc`.
//!
//! The C++ class is a `ResourceLoadInfoNotifier` that forwards every call to a
//! raw pointer, which its owner keeps alive, and hands out weak pointers to
//! itself. The port holds the notifier through an `Rc` instead, so the notifier
//! lives at least as long as the wrapper does. That is a difference from the
//! C++, where the wrapper does not keep the notifier alive. Because `AsWeakPtr`
//! needs the wrapper to be shared, [`WeakWrapperResourceLoadInfoNotifier::new`]
//! returns an `Rc`.
//!
//! The `THREAD_CHECKER` of the C++ is not ported: the type is single-threaded
//! by construction of `Rc`.

use std::rc::{Rc, Weak};

/// The methods of `blink::mojom::ResourceLoadInfoNotifier` that the wrapper
/// forwards. The arguments are the ones of the C++ declarations; the mojom
/// types have no port, so they are associated types.
pub trait ResourceLoadInfoNotifier {
    /// `net::RedirectInfo`.
    type RedirectInfo;
    /// `network::mojom::URLResponseHead` (`URLResponseHeadPtr`).
    type UrlResponseHead;
    /// `url::SchemeHostPort`.
    type SchemeHostPort;
    /// `network::mojom::RequestDestination`.
    type RequestDestination;
    /// `base::ByteSize`.
    type ByteSize;
    /// `blink::mojom::ResourceLoadInfo` (`ResourceLoadInfoPtr`).
    type ResourceLoadInfo;
    /// `network::URLLoaderCompletionStatus`.
    type UrlLoaderCompletionStatus;
    /// `mojo::PendingReceiver<blink::mojom::ResourceLoadInfoNotifier>`.
    type PendingReceiver;

    /// `NotifyUpdateUserGestureCarryoverInfo()`, which exists on Android only.
    #[cfg(target_os = "android")]
    fn notify_update_user_gesture_carryover_info(&self);

    /// `NotifyResourceRedirectReceived`.
    fn notify_resource_redirect_received(
        &self,
        redirect_info: Self::RedirectInfo,
        redirect_response: Self::UrlResponseHead,
    );

    /// `NotifyResourceResponseReceived`.
    fn notify_resource_response_received(
        &self,
        request_id: i64,
        final_response_url: Self::SchemeHostPort,
        response_head: Self::UrlResponseHead,
        request_destination: Self::RequestDestination,
        is_ad_resource: bool,
    );

    /// `NotifyResourceTransferSizeUpdated`.
    fn notify_resource_transfer_size_updated(
        &self,
        request_id: i64,
        transfer_size_diff: Self::ByteSize,
    );

    /// `NotifyResourceLoadCompleted`.
    fn notify_resource_load_completed(
        &self,
        resource_load_info: Self::ResourceLoadInfo,
        status: Self::UrlLoaderCompletionStatus,
    );

    /// `NotifyResourceLoadCanceled`.
    fn notify_resource_load_canceled(&self, request_id: i64);

    /// `Clone`.
    fn clone_notifier(&self, pending_resource_load_info_notifier: Self::PendingReceiver);
}

/// `blink::WeakWrapperResourceLoadInfoNotifier`.
pub struct WeakWrapperResourceLoadInfoNotifier<N: ResourceLoadInfoNotifier> {
    resource_load_info_notifier: Rc<N>,
}

impl<N: ResourceLoadInfoNotifier> WeakWrapperResourceLoadInfoNotifier<N> {
    /// The constructor. The C++ has `DCHECK(resource_load_info_notifier_)`,
    /// which holds for any `Rc`.
    pub fn new(resource_load_info_notifier: Rc<N>) -> Rc<Self> {
        Rc::new(Self {
            resource_load_info_notifier,
        })
    }

    /// `AsWeakPtr()`.
    pub fn as_weak_ptr(this: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(this)
    }

    /// `NotifyResourceRedirectReceived`.
    pub fn notify_resource_redirect_received(
        &self,
        redirect_info: N::RedirectInfo,
        redirect_response: N::UrlResponseHead,
    ) {
        self.resource_load_info_notifier
            .notify_resource_redirect_received(redirect_info, redirect_response);
    }

    /// `NotifyUpdateUserGestureCarryoverInfo`, which exists on Android only.
    #[cfg(target_os = "android")]
    pub fn notify_update_user_gesture_carryover_info(&self) {
        self.resource_load_info_notifier
            .notify_update_user_gesture_carryover_info();
    }

    /// `NotifyResourceResponseReceived`.
    pub fn notify_resource_response_received(
        &self,
        request_id: i64,
        final_response_url: N::SchemeHostPort,
        response_head: N::UrlResponseHead,
        request_destination: N::RequestDestination,
        is_ad_resource: bool,
    ) {
        self.resource_load_info_notifier
            .notify_resource_response_received(
                request_id,
                final_response_url,
                response_head,
                request_destination,
                is_ad_resource,
            );
    }

    /// `NotifyResourceTransferSizeUpdated`.
    pub fn notify_resource_transfer_size_updated(
        &self,
        request_id: i64,
        transfer_size_diff: N::ByteSize,
    ) {
        self.resource_load_info_notifier
            .notify_resource_transfer_size_updated(request_id, transfer_size_diff);
    }

    /// `NotifyResourceLoadCompleted`.
    pub fn notify_resource_load_completed(
        &self,
        resource_load_info: N::ResourceLoadInfo,
        status: N::UrlLoaderCompletionStatus,
    ) {
        self.resource_load_info_notifier
            .notify_resource_load_completed(resource_load_info, status);
    }

    /// `NotifyResourceLoadCanceled`.
    pub fn notify_resource_load_canceled(&self, request_id: i64) {
        self.resource_load_info_notifier
            .notify_resource_load_canceled(request_id);
    }

    /// `Clone`.
    pub fn clone_notifier(&self, pending_resource_load_info_notifier: N::PendingReceiver) {
        self.resource_load_info_notifier
            .clone_notifier(pending_resource_load_info_notifier);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A notifier that records the name and the request id of each call.
    #[derive(Default)]
    struct Recorder {
        calls: RefCell<Vec<(&'static str, i64)>>,
    }

    impl ResourceLoadInfoNotifier for Recorder {
        type RedirectInfo = ();
        type UrlResponseHead = ();
        type SchemeHostPort = ();
        type RequestDestination = ();
        type ByteSize = i64;
        type ResourceLoadInfo = ();
        type UrlLoaderCompletionStatus = ();
        type PendingReceiver = ();

        fn notify_resource_redirect_received(&self, _: (), _: ()) {
            self.calls.borrow_mut().push(("redirect", 0));
        }

        fn notify_resource_response_received(&self, request_id: i64, _: (), _: (), _: (), _: bool) {
            self.calls.borrow_mut().push(("response", request_id));
        }

        fn notify_resource_transfer_size_updated(&self, request_id: i64, _: i64) {
            self.calls.borrow_mut().push(("transfer", request_id));
        }

        fn notify_resource_load_completed(&self, _: (), _: ()) {
            self.calls.borrow_mut().push(("completed", 0));
        }

        fn notify_resource_load_canceled(&self, request_id: i64) {
            self.calls.borrow_mut().push(("canceled", request_id));
        }

        fn clone_notifier(&self, _: ()) {
            self.calls.borrow_mut().push(("clone", 0));
        }
    }

    #[test]
    fn calls_are_forwarded_in_order() {
        let recorder = Rc::new(Recorder::default());
        let wrapper = WeakWrapperResourceLoadInfoNotifier::new(recorder.clone());
        wrapper.notify_resource_response_received(7, (), (), (), false);
        wrapper.notify_resource_transfer_size_updated(7, 10);
        wrapper.notify_resource_load_canceled(8);
        wrapper.clone_notifier(());
        assert_eq!(
            *recorder.calls.borrow(),
            vec![
                ("response", 7),
                ("transfer", 7),
                ("canceled", 8),
                ("clone", 0)
            ]
        );
    }

    #[test]
    fn weak_pointer_follows_the_wrapper() {
        let recorder = Rc::new(Recorder::default());
        let wrapper = WeakWrapperResourceLoadInfoNotifier::new(recorder);
        let weak = WeakWrapperResourceLoadInfoNotifier::as_weak_ptr(&wrapper);
        assert!(weak.upgrade().is_some());
        drop(wrapper);
        assert!(weak.upgrade().is_none());
    }
}
