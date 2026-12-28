// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mantis/media_app/mantis_untrusted_service.{h,cc}`.
//!
//! [`MantisUntrustedService`] is the mojo implementation, in the Chrome OS
//! side, of the `MantisUntrustedService` interface of the media app. It
//! forwards each call to the Mantis processor. The processor is a
//! `MantisProcessor` pipe, and the media app's receiver is a pipe of the same
//! queue.
//!
//! The C++ class is both the implementation and the receiver. Here the
//! implementation is the private [`Inner`], which holds the processor. The
//! receiver's target is a [`Target`] that holds `Inner` only by a `Weak`, so
//! the pipe does not keep the service alive.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_mojom::ash::webui::media_app_ui::media_app_ui_untrusted::MantisUntrustedService as MediaAppMantisUntrustedService;
use chromium_mojom::bindings::{pipe, PendingRemote, Receiver, Remote};
use chromium_mojom::chromeos::ash::components::mantis::mojom::mantis_processor::{
    MantisProcessor, MantisResult, SafetyClassifierVerdict, SegmentationMode, TouchPoint,
};

/// The processor's callback for a result image.
type ResultCallback = Box<dyn FnOnce(MantisResult)>;

/// The implementation of the interface: forwards the calls to the processor.
struct Inner {
    processor: Remote<dyn MantisProcessor>,
}

impl MediaAppMantisUntrustedService for Inner {
    /// `SegmentImage`: `Segmentation(image, selection)` of the processor.
    fn segment_image(&self, image: Vec<u8>, selection: Vec<u8>, callback: ResultCallback) {
        self.processor
            .call(move |processor| processor.segmentation(image, selection, callback));
    }

    /// `GenerativeFillImage`: `GenerativeFill(image, mask, seed, text)` of the
    /// processor.
    fn generative_fill_image(
        &self,
        image: Vec<u8>,
        mask: Vec<u8>,
        text: String,
        seed: u32,
        callback: ResultCallback,
    ) {
        self.processor
            .call(move |processor| processor.generative_fill(image, mask, seed, text, callback));
    }

    /// `InpaintImage`: `Inpainting(image, mask, seed)` of the processor.
    fn inpaint_image(&self, image: Vec<u8>, mask: Vec<u8>, seed: u32, callback: ResultCallback) {
        self.processor
            .call(move |processor| processor.inpainting(image, mask, seed, callback));
    }

    /// `OutpaintImage`: `Outpainting(image, mask, seed)` of the processor.
    fn outpaint_image(&self, image: Vec<u8>, mask: Vec<u8>, seed: u32, callback: ResultCallback) {
        self.processor
            .call(move |processor| processor.outpainting(image, mask, seed, callback));
    }

    /// `ClassifyImageSafety`: `ClassifyImageSafety(image)` of the processor.
    fn classify_image_safety(
        &self,
        image: Vec<u8>,
        callback: Box<dyn FnOnce(SafetyClassifierVerdict)>,
    ) {
        self.processor
            .call(move |processor| processor.classify_image_safety(image, callback));
    }

    /// `InferSegmentationMode`: `InferSegmentationMode(gesture)` of the
    /// processor.
    fn infer_segmentation_mode(
        &self,
        gesture: Vec<TouchPoint>,
        callback: Box<dyn FnOnce(SegmentationMode)>,
    ) {
        self.processor
            .call(move |processor| processor.infer_segmentation_mode(gesture, callback));
    }
}

/// The target of the receiver. It forwards to the service while the service
/// is alive.
struct Target {
    inner: Weak<Inner>,
}

impl MediaAppMantisUntrustedService for Target {
    fn segment_image(&self, image: Vec<u8>, selection: Vec<u8>, callback: ResultCallback) {
        if let Some(inner) = self.inner.upgrade() {
            inner.segment_image(image, selection, callback);
        }
    }

    fn generative_fill_image(
        &self,
        image: Vec<u8>,
        mask: Vec<u8>,
        text: String,
        seed: u32,
        callback: ResultCallback,
    ) {
        if let Some(inner) = self.inner.upgrade() {
            inner.generative_fill_image(image, mask, text, seed, callback);
        }
    }

    fn inpaint_image(&self, image: Vec<u8>, mask: Vec<u8>, seed: u32, callback: ResultCallback) {
        if let Some(inner) = self.inner.upgrade() {
            inner.inpaint_image(image, mask, seed, callback);
        }
    }

    fn outpaint_image(&self, image: Vec<u8>, mask: Vec<u8>, seed: u32, callback: ResultCallback) {
        if let Some(inner) = self.inner.upgrade() {
            inner.outpaint_image(image, mask, seed, callback);
        }
    }

    fn classify_image_safety(
        &self,
        image: Vec<u8>,
        callback: Box<dyn FnOnce(SafetyClassifierVerdict)>,
    ) {
        if let Some(inner) = self.inner.upgrade() {
            inner.classify_image_safety(image, callback);
        }
    }

    fn infer_segmentation_mode(
        &self,
        gesture: Vec<TouchPoint>,
        callback: Box<dyn FnOnce(SegmentationMode)>,
    ) {
        if let Some(inner) = self.inner.upgrade() {
            inner.infer_segmentation_mode(gesture, callback);
        }
    }
}

/// `MantisUntrustedService`.
///
/// The C++ methods run on one sequence (`DCHECK_CALLED_ON_VALID_SEQUENCE`).
/// Here the calls run on the thread of the pipes, and no check is made.
pub struct MantisUntrustedService {
    /// The queue of the pipes. C++ takes it from the current sequence.
    queue: TaskQueue,
    inner: Rc<Inner>,
    /// `receiver_`: bound by [`Self::bind_new_pipe_and_pass_remote`].
    receiver: RefCell<Option<Receiver<dyn MediaAppMantisUntrustedService>>>,
}

impl MantisUntrustedService {
    /// The constructor: `processor` is the Mantis processor, and `queue` is the
    /// queue of the pipes.
    pub fn new(queue: TaskQueue, processor: PendingRemote<dyn MantisProcessor>) -> Self {
        Self {
            queue,
            inner: Rc::new(Inner {
                processor: processor.bind(),
            }),
            receiver: RefCell::new(None),
        }
    }

    /// `BindNewPipeAndPassRemote`: binds the receiver to a new pipe, and returns
    /// the remote end for the media app. `disconnect_handler` runs when the
    /// remote end is dropped.
    ///
    /// # Panics
    ///
    /// Panics when the receiver is already bound, as the C++ receiver is.
    pub fn bind_new_pipe_and_pass_remote(
        &self,
        disconnect_handler: impl FnOnce() + 'static,
    ) -> PendingRemote<dyn MediaAppMantisUntrustedService> {
        let (remote, pending_receiver) = pipe::<dyn MediaAppMantisUntrustedService>(&self.queue);
        let target: Rc<dyn MediaAppMantisUntrustedService> = Rc::new(Target {
            inner: Rc::downgrade(&self.inner),
        });
        let receiver = pending_receiver.bind(target);
        receiver.set_disconnect_handler(disconnect_handler);
        let mut slot = self.receiver.borrow_mut();
        assert!(
            slot.is_none(),
            "the receiver of the service is already bound"
        );
        *slot = Some(receiver);
        remote
    }

    /// `SegmentImage`.
    pub fn segment_image(&self, image: Vec<u8>, selection: Vec<u8>, callback: ResultCallback) {
        self.inner.segment_image(image, selection, callback);
    }

    /// `GenerativeFillImage`.
    pub fn generative_fill_image(
        &self,
        image: Vec<u8>,
        mask: Vec<u8>,
        text: String,
        seed: u32,
        callback: ResultCallback,
    ) {
        self.inner
            .generative_fill_image(image, mask, text, seed, callback);
    }

    /// `InpaintImage`.
    pub fn inpaint_image(
        &self,
        image: Vec<u8>,
        mask: Vec<u8>,
        seed: u32,
        callback: ResultCallback,
    ) {
        self.inner.inpaint_image(image, mask, seed, callback);
    }

    /// `OutpaintImage`.
    pub fn outpaint_image(
        &self,
        image: Vec<u8>,
        mask: Vec<u8>,
        seed: u32,
        callback: ResultCallback,
    ) {
        self.inner.outpaint_image(image, mask, seed, callback);
    }

    /// `ClassifyImageSafety`.
    pub fn classify_image_safety(
        &self,
        image: Vec<u8>,
        callback: Box<dyn FnOnce(SafetyClassifierVerdict)>,
    ) {
        self.inner.classify_image_safety(image, callback);
    }

    /// `InferSegmentationMode`.
    pub fn infer_segmentation_mode(
        &self,
        gesture: Vec<TouchPoint>,
        callback: Box<dyn FnOnce(SegmentationMode)>,
    ) {
        self.inner.infer_segmentation_mode(gesture, callback);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    use chromium_mojom::chromeos::ash::components::mantis::mojom::mantis_processor::MantisError;

    /// A processor that answers every call with the values it was given.
    struct FakeProcessor {
        result: MantisResult,
        verdict: SafetyClassifierVerdict,
        mode: SegmentationMode,
    }

    impl MantisProcessor for FakeProcessor {
        fn inpainting(
            &self,
            _image: Vec<u8>,
            _mask: Vec<u8>,
            _seed: u32,
            callback: ResultCallback,
        ) {
            callback(self.result.clone());
        }

        fn generative_fill(
            &self,
            _image: Vec<u8>,
            _mask: Vec<u8>,
            _seed: u32,
            _prompt: String,
            callback: ResultCallback,
        ) {
            callback(self.result.clone());
        }

        fn segmentation(&self, _image: Vec<u8>, _prior: Vec<u8>, callback: ResultCallback) {
            callback(self.result.clone());
        }

        fn classify_image_safety(
            &self,
            _image: Vec<u8>,
            callback: Box<dyn FnOnce(SafetyClassifierVerdict)>,
        ) {
            callback(self.verdict);
        }

        fn outpainting(
            &self,
            _image: Vec<u8>,
            _mask: Vec<u8>,
            _seed: u32,
            callback: ResultCallback,
        ) {
            callback(self.result.clone());
        }

        fn infer_segmentation_mode(
            &self,
            _gesture: Vec<TouchPoint>,
            callback: Box<dyn FnOnce(SegmentationMode)>,
        ) {
            callback(self.mode);
        }
    }

    /// The fake image, mask and seed of the C++ test.
    fn fake_image() -> Vec<u8> {
        vec![0x00, 0x7F, 0xFF, 0x10, 0x50, 0x90, 0x20, 0x60, 0xA0]
    }

    fn fake_mask() -> Vec<u8> {
        vec![0x10, 0x50, 0x90, 0x20, 0x60, 0xA0, 0x00, 0x7F, 0xFF]
    }

    const FAKE_SEED: u32 = 10;
    const FAKE_PROMPT: &str = "a cute cat";

    fn fake_result_image() -> Vec<u8> {
        vec![0x20, 0x23, 0x39, 0x30, 0x70, 0x30, 0xA0, 0x5B, 0xFA]
    }

    /// The results of `ImageInferenceTest`: five errors and one image.
    fn image_inference_cases() -> Vec<MantisResult> {
        vec![
            MantisResult::Error(MantisError::kUnknownError),
            MantisResult::Error(MantisError::kProcessorNotInitialized),
            MantisResult::Error(MantisError::kInputError),
            MantisResult::Error(MantisError::kProcessFailed),
            MantisResult::Error(MantisError::kMissingSegmenter),
            MantisResult::ResultImage(fake_result_image()),
        ]
    }

    /// A service on a new queue, with a processor that answers with the given
    /// values. The receiver of the processor is returned too, so that the
    /// pipe stays open.
    fn new_service(
        result: MantisResult,
        verdict: SafetyClassifierVerdict,
        mode: SegmentationMode,
    ) -> (
        TaskQueue,
        MantisUntrustedService,
        Receiver<dyn MantisProcessor>,
    ) {
        let queue = TaskQueue::default();
        let (processor_remote, processor_receiver) = pipe::<dyn MantisProcessor>(&queue);
        let fake: Rc<dyn MantisProcessor> = Rc::new(FakeProcessor {
            result,
            verdict,
            mode,
        });
        let receiver = processor_receiver.bind(fake);
        let service = MantisUntrustedService::new(queue.clone(), processor_remote);
        (queue, service, receiver)
    }

    type Slot<T> = Rc<RefCell<Option<T>>>;

    /// `CallDisconnectHandler`: dropping the media app's remote runs the
    /// disconnect handler.
    #[test]
    fn call_disconnect_handler() {
        let (queue, service, _receiver) = new_service(
            MantisResult::Error(MantisError::kUnknownError),
            SafetyClassifierVerdict::kPass,
            SegmentationMode::kLasso,
        );
        let fired = Rc::new(Cell::new(false));
        let fired_in_handler = fired.clone();
        let pending = service.bind_new_pipe_and_pass_remote(move || {
            fired_in_handler.set(true);
        });
        let remote: Remote<dyn MediaAppMantisUntrustedService> = pending.bind();
        assert!(remote.is_connected());
        drop(remote);
        queue.run_until_idle();
        assert!(fired.get());
    }

    /// `SegmentImage`, `GenerativeFillImage`, `InpaintImage` and
    /// `OutpaintImage`, with each of the results of `ImageInferenceTest`.
    #[test]
    fn image_inference() {
        for expected in image_inference_cases() {
            let (queue, service, _receiver) = new_service(
                expected.clone(),
                SafetyClassifierVerdict::kPass,
                SegmentationMode::kLasso,
            );

            let result: Slot<MantisResult> = Rc::new(RefCell::new(None));
            let sink = result.clone();
            service.segment_image(
                fake_image(),
                fake_mask(),
                Box::new(move |value| *sink.borrow_mut() = Some(value)),
            );
            queue.run_until_idle();
            assert_eq!(result.borrow().as_ref(), Some(&expected));

            let result: Slot<MantisResult> = Rc::new(RefCell::new(None));
            let sink = result.clone();
            service.generative_fill_image(
                fake_image(),
                fake_mask(),
                FAKE_PROMPT.to_string(),
                FAKE_SEED,
                Box::new(move |value| *sink.borrow_mut() = Some(value)),
            );
            queue.run_until_idle();
            assert_eq!(result.borrow().as_ref(), Some(&expected));

            let result: Slot<MantisResult> = Rc::new(RefCell::new(None));
            let sink = result.clone();
            service.inpaint_image(
                fake_image(),
                fake_mask(),
                FAKE_SEED,
                Box::new(move |value| *sink.borrow_mut() = Some(value)),
            );
            queue.run_until_idle();
            assert_eq!(result.borrow().as_ref(), Some(&expected));

            let result: Slot<MantisResult> = Rc::new(RefCell::new(None));
            let sink = result.clone();
            service.outpaint_image(
                fake_image(),
                fake_mask(),
                FAKE_SEED,
                Box::new(move |value| *sink.borrow_mut() = Some(value)),
            );
            queue.run_until_idle();
            assert_eq!(result.borrow().as_ref(), Some(&expected));
        }
    }

    /// `ClassifyImageSafety`, with each verdict.
    #[test]
    fn classify_image_safety() {
        for verdict in [
            SafetyClassifierVerdict::kPass,
            SafetyClassifierVerdict::kFail,
        ] {
            let (queue, service, _receiver) = new_service(
                MantisResult::Error(MantisError::kUnknownError),
                verdict,
                SegmentationMode::kLasso,
            );
            let result: Slot<SafetyClassifierVerdict> = Rc::new(RefCell::new(None));
            let sink = result.clone();
            service.classify_image_safety(
                fake_image(),
                Box::new(move |value| *sink.borrow_mut() = Some(value)),
            );
            queue.run_until_idle();
            assert_eq!(*result.borrow(), Some(verdict));
        }
    }

    /// `InferSegmentationMode`, with each mode.
    #[test]
    fn infer_segmentation_mode() {
        for mode in [SegmentationMode::kScribble, SegmentationMode::kLasso] {
            let (queue, service, _receiver) = new_service(
                MantisResult::Error(MantisError::kUnknownError),
                SafetyClassifierVerdict::kPass,
                mode,
            );
            let result: Slot<SegmentationMode> = Rc::new(RefCell::new(None));
            let sink = result.clone();
            service.infer_segmentation_mode(
                vec![TouchPoint { x: 0.1, y: 0.2 }],
                Box::new(move |value| *sink.borrow_mut() = Some(value)),
            );
            queue.run_until_idle();
            assert_eq!(*result.borrow(), Some(mode));
        }
    }
}
