// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/shape_detection/face_detection_provider_impl.h` and `.cc`:
//! the face detection provider of a platform that has no face detection. It
//! accepts a request for a detector and drops it, so that its pipe closes.
//!
//! The C++ `MakeSelfOwnedReceiver` keeps the implementation alive until its
//! pipe closes. Here [`FaceDetectionProviderImpl::create`] returns the
//! receiver, and the caller keeps it for as long as the provider is needed.
//! The C++ `DLOG(ERROR)` is not written, since no logging is in the tree.

use chromium_mojom::bindings::{PendingReceiver, Receiver};
use chromium_mojom::services::shape_detection::public::mojom::facedetection::{
    FaceDetection, FaceDetectorOptions,
};
use chromium_mojom::services::shape_detection::public::mojom::facedetection_provider::FaceDetectionProvider;

/// `shape_detection::FaceDetectionProviderImpl`: a provider on which no
/// platform detector exists.
#[derive(Debug, Default)]
pub struct FaceDetectionProviderImpl;

impl FaceDetectionProviderImpl {
    /// `FaceDetectionProviderImpl::Create`: binds the provider to the receiver.
    pub fn create(
        receiver: PendingReceiver<dyn FaceDetectionProvider>,
    ) -> Receiver<dyn FaceDetectionProvider> {
        receiver.bind(std::rc::Rc::new(Self))
    }
}

impl FaceDetectionProvider for FaceDetectionProviderImpl {
    /// `CreateFaceDetection`: the request is refused, so the receiver is dropped
    /// and its pipe closes.
    fn create_face_detection(
        &self,
        receiver: PendingReceiver<dyn FaceDetection>,
        _options: FaceDetectorOptions,
    ) {
        drop(receiver);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::pipe;
    use std::cell::Cell;
    use std::rc::Rc;

    #[test]
    fn create_face_detection_closes_the_request_pipe() {
        let queue = TaskQueue::default();
        let (provider_remote, provider_receiver) = pipe::<dyn FaceDetectionProvider>(&queue);
        let _provider = FaceDetectionProviderImpl::create(provider_receiver);
        let provider = provider_remote.bind();

        let (detection_remote, detection_receiver) = pipe::<dyn FaceDetection>(&queue);
        let closed = Rc::new(Cell::new(false));
        let closed_flag = closed.clone();
        let detection_remote = detection_remote.bind();
        detection_remote.set_disconnect_handler(move || closed_flag.set(true));
        provider.call(move |p| {
            p.create_face_detection(detection_receiver, FaceDetectorOptions::default());
        });
        queue.run_until_idle();
        assert!(closed.get());
    }
}
