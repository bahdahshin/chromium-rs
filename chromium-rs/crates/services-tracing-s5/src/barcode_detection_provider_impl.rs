// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/shape_detection/barcode_detection_provider_impl.{h,cc}`.
//!
//! No platform supports barcode detection in this port, as in the C++ build
//! for Linux. The implementation logs an error and does not detect anything.
//! This crate has no logging, so the `DLOG(ERROR)` line is not written.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_mojom::bindings::{PendingReceiver, Receiver};
use chromium_mojom::services::shape_detection::public::mojom::barcodedetection::{
    BarcodeDetection, BarcodeFormat,
};
use chromium_mojom::services::shape_detection::public::mojom::barcodedetection_provider::{
    BarcodeDetectionProvider, BarcodeDetectorOptions,
};

thread_local! {
    /// The receivers of the self-owned implementations, by id. A receiver
    /// that is dropped closes the pipe and drops its implementation.
    static SELF_OWNED: RefCell<BTreeMap<u64, Receiver<dyn BarcodeDetectionProvider>>> =
        const { RefCell::new(BTreeMap::new()) };
    static NEXT_SELF_OWNED_ID: Cell<u64> = const { Cell::new(1) };
}

/// `BarcodeDetectionProviderImpl`.
#[derive(Debug, Default)]
pub struct BarcodeDetectionProviderImpl;

impl BarcodeDetectionProviderImpl {
    /// `BarcodeDetectionProviderImpl::Create()`: serves the provider on
    /// `receiver` until the other end closes (`MakeSelfOwnedReceiver`).
    pub fn create(receiver: PendingReceiver<dyn BarcodeDetectionProvider>) {
        let target: Rc<dyn BarcodeDetectionProvider> = Rc::new(Self);
        let bound = receiver.bind(target);
        let id = NEXT_SELF_OWNED_ID.with(|next| {
            let id = next.get();
            next.set(id + 1);
            id
        });
        // When the client disconnects, the registry drops the receiver, which
        // drops the implementation.
        bound.set_disconnect_handler(move || {
            let removed = SELF_OWNED.with(|owned| owned.borrow_mut().remove(&id));
            drop(removed);
        });
        SELF_OWNED.with(|owned| {
            owned.borrow_mut().insert(id, bound);
        });
    }

    /// The number of self-owned implementations that are alive on this thread.
    pub fn self_owned_count() -> usize {
        SELF_OWNED.with(|owned| owned.borrow().len())
    }
}

impl BarcodeDetectionProvider for BarcodeDetectionProviderImpl {
    /// `CreateBarcodeDetection()`: the detector is not created. The receiver
    /// is dropped at the end of this call, so the pipe closes.
    fn create_barcode_detection(
        &self,
        _receiver: PendingReceiver<dyn BarcodeDetection>,
        _options: BarcodeDetectorOptions,
    ) {
    }

    /// `EnumerateSupportedFormats()`: replies with no formats.
    fn enumerate_supported_formats(&self, callback: Box<dyn FnOnce(Vec<BarcodeFormat>)>) {
        callback(Vec::new());
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::{pipe, Remote};

    use super::*;

    /// A provider served on a pipe, with a `Remote` on the client side.
    struct Fixture {
        tasks: TaskQueue,
        provider: Remote<dyn BarcodeDetectionProvider>,
    }

    impl Fixture {
        fn new() -> Self {
            let tasks = TaskQueue::default();
            let (remote, pending) = pipe::<dyn BarcodeDetectionProvider>(&tasks);
            BarcodeDetectionProviderImpl::create(pending);
            Self {
                tasks,
                provider: remote.bind(),
            }
        }
    }

    #[test]
    fn enumerate_replies_with_no_formats() {
        let fixture = Fixture::new();
        let replies: Rc<RefCell<Vec<Vec<BarcodeFormat>>>> = Rc::new(RefCell::new(Vec::new()));
        let replies_for_callback = replies.clone();
        fixture.provider.call(move |provider| {
            provider.enumerate_supported_formats(Box::new(move |formats| {
                replies_for_callback.borrow_mut().push(formats);
            }));
        });
        fixture.tasks.run_until_idle();
        assert_eq!(replies.borrow().len(), 1);
        assert!(replies.borrow()[0].is_empty());
    }

    #[test]
    fn create_barcode_detection_does_not_bind_the_receiver() {
        let fixture = Fixture::new();
        let (detection_remote, detection_pending) = pipe::<dyn BarcodeDetection>(&fixture.tasks);
        let detection = detection_remote.bind();
        fixture.provider.call(move |provider| {
            provider.create_barcode_detection(detection_pending, BarcodeDetectorOptions::default());
        });
        fixture.tasks.run_until_idle();
        // The receiver was dropped, so the other end sees the pipe close.
        assert!(!detection.is_connected());
    }

    #[test]
    fn the_implementation_lives_until_the_client_disconnects() {
        let before = BarcodeDetectionProviderImpl::self_owned_count();
        let fixture = Fixture::new();
        assert_eq!(BarcodeDetectionProviderImpl::self_owned_count(), before + 1);
        drop(fixture.provider);
        fixture.tasks.run_until_idle();
        assert_eq!(BarcodeDetectionProviderImpl::self_owned_count(), before);
    }
}
