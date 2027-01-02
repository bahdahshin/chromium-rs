// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/viz/service/frame_sinks/video_capture/in_flight_frame_delivery.{h,cc}`.

use chromium_mojom::media::capture::mojom::video_capture_types::VideoCaptureFeedback;
use chromium_mojom::services::viz::privileged::mojom::compositing::frame_sink_video_capture::FrameSinkVideoConsumerFrameCallbacks;
use std::cell::RefCell;

/// `viz::InFlightFrameDelivery`: one frame that is being delivered to the
/// consumer. It proxies the consumer's callbacks back to the capturer. Each
/// callback runs at most once, and `Done` also runs when the delivery is
/// dropped.
/// A callback that runs once.
type DeliveryCallback = Box<dyn FnOnce()>;

/// A callback that runs once with the feedback.
type FeedbackCallback = Box<dyn FnOnce(&VideoCaptureFeedback)>;

pub struct InFlightFrameDelivery {
    post_delivery_callback: RefCell<Option<DeliveryCallback>>,
    feedback_callback: RefCell<Option<FeedbackCallback>>,
}

impl InFlightFrameDelivery {
    pub fn new(
        post_delivery_callback: DeliveryCallback,
        feedback_callback: FeedbackCallback,
    ) -> Self {
        Self {
            post_delivery_callback: RefCell::new(Some(post_delivery_callback)),
            feedback_callback: RefCell::new(Some(feedback_callback)),
        }
    }
}

impl FrameSinkVideoConsumerFrameCallbacks for InFlightFrameDelivery {
    /// `Done()`. The borrow ends before the callback runs, so that a callback
    /// can call back into this delivery.
    fn done(&self) {
        let callback = self.post_delivery_callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback();
        }
    }

    fn provide_feedback(&self, feedback: VideoCaptureFeedback) {
        let callback = self.feedback_callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback(&feedback);
        }
    }
}

impl Drop for InFlightFrameDelivery {
    fn drop(&mut self) {
        self.done();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    #[test]
    fn done_runs_the_post_delivery_callback_once() {
        let count = Rc::new(RefCell::new(0));
        let c = Rc::clone(&count);
        let delivery =
            InFlightFrameDelivery::new(Box::new(move || *c.borrow_mut() += 1), Box::new(|_| {}));
        delivery.done();
        delivery.done();
        assert_eq!(*count.borrow(), 1);
    }

    #[test]
    fn dropping_runs_done() {
        let count = Rc::new(RefCell::new(0));
        let c = Rc::clone(&count);
        {
            let _delivery = InFlightFrameDelivery::new(
                Box::new(move || *c.borrow_mut() += 1),
                Box::new(|_| {}),
            );
        }
        assert_eq!(*count.borrow(), 1);
    }

    #[test]
    fn provide_feedback_passes_the_feedback_once() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let s = Rc::clone(&seen);
        let delivery = InFlightFrameDelivery::new(
            Box::new(|| {}),
            Box::new(move |feedback: &VideoCaptureFeedback| {
                s.borrow_mut().push(feedback.resource_utilization);
            }),
        );
        delivery.provide_feedback(VideoCaptureFeedback {
            resource_utilization: 0.5,
            ..Default::default()
        });
        delivery.provide_feedback(VideoCaptureFeedback {
            resource_utilization: 0.9,
            ..Default::default()
        });
        assert_eq!(*seen.borrow(), vec![0.5]);
    }
}
