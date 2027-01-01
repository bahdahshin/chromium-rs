// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/renderer/accessibility/read_anything/read_anything_readability_distiller.h`
//! and `read_anything_readability_distiller.cc`.
//!
//! Readability distillation runs in the browser process. This distiller asks
//! the browser for it and turns the reply into a [`DistillationResult`].
//!
//! The C++ `WeakPtrFactory` is a token here: the reply callback holds a `Weak`
//! reference to it, and [`ReadabilityDistiller::distill`] replaces the token,
//! which makes the replies of a superseded request do nothing.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use crate::read_anything_distiller::{
    DistillationCompleteCallback, DistillationMethod, DistillationRequest, DistillationResult,
    DistillationResultType, ReadAnythingDistiller, ReadabilityDistillationReason,
    ReadabilityDistillationResult,
};

/// `ReadabilityDistiller::ReadabilityResultCallback`: the reply from the
/// browser process, as (result, title, html_content).
pub type ReadabilityResultCallback = Box<dyn FnOnce(ReadabilityDistillationResult, &str, &str)>;

/// `ReadabilityDistiller::RequestDistillationCallback`: forwards a request,
/// and the reason for it, to the browser process.
pub type RequestDistillationCallback =
    Rc<dyn Fn(ReadabilityDistillationReason, ReadabilityResultCallback)>;

/// The state that the reply callback of a request needs.
struct SharedState {
    is_distillation_in_progress: Cell<bool>,
    on_distillation_complete_callback: DistillationCompleteCallback,
}

/// `ReadabilityDistiller`: a [`ReadAnythingDistiller`] backed by the
/// DOM-based Readability distillation.
pub struct ReadabilityDistiller {
    request_distillation_callback: RequestDistillationCallback,
    shared: Rc<SharedState>,
    /// `weak_ptr_factory_`: replies hold a `Weak` to this token.
    weak_token: Rc<()>,
}

impl ReadabilityDistiller {
    /// `ReadabilityDistiller::ReadabilityDistiller`.
    pub fn new(
        request_distillation_callback: RequestDistillationCallback,
        on_distillation_complete_callback: DistillationCompleteCallback,
    ) -> Self {
        Self {
            request_distillation_callback,
            shared: Rc::new(SharedState {
                is_distillation_in_progress: Cell::new(false),
                on_distillation_complete_callback,
            }),
            weak_token: Rc::new(()),
        }
    }

    /// `ReadabilityDistiller::OnContentReceived`.
    fn on_content_received(
        shared: &SharedState,
        result: ReadabilityDistillationResult,
        title: &str,
        content: &str,
    ) {
        shared.is_distillation_in_progress.set(false);
        // A cancelled request has empty content. Ignoring it stops a spurious
        // fallback to Screen2x.
        if result == ReadabilityDistillationResult::Cancelled {
            return;
        }
        let distillation_result = DistillationResult {
            result_type: DistillationResultType::Html,
            title: title.to_owned(),
            html_content: content.to_owned(),
            ..Default::default()
        };
        // Copy the callback before running it, as the callback can replace this
        // distiller and destroy it.
        let callback = Rc::clone(&shared.on_distillation_complete_callback);
        callback(&distillation_result);
    }
}

impl<Tree: ?Sized> ReadAnythingDistiller<Tree> for ReadabilityDistiller {
    /// `ReadabilityDistiller::Distill`. Only `request.reason` is used, because
    /// Readability runs on the DOM in the browser process.
    ///
    /// # Panics
    ///
    /// Panics when `request.reason` is not set, as the C++ `CHECK` does.
    fn distill(&mut self, request: &DistillationRequest<'_, Tree>) {
        // Readability requests must state why they were made, so that the
        // browser can decide whether to record tree-change latency metrics.
        let reason = match request.reason {
            Some(reason) => reason,
            None => panic!("ReadabilityDistiller::distill requires a reason"),
        };
        // Invalidates the replies of a superseded request, so that they cannot
        // clear the in-progress flag or deliver content while the new request
        // is in flight.
        self.weak_token = Rc::new(());
        self.shared.is_distillation_in_progress.set(true);
        let weak: Weak<()> = Rc::downgrade(&self.weak_token);
        let shared = Rc::clone(&self.shared);
        (self.request_distillation_callback)(
            reason,
            Box::new(move |result, title, content| {
                // The distiller was destroyed or the request superseded.
                if weak.upgrade().is_some() {
                    Self::on_content_received(&shared, result, title, content);
                }
            }),
        );
    }

    /// `ReadabilityDistiller::Reset`. Cancelling a distillation in flight is not
    /// implemented yet, so this does nothing.
    fn reset(&mut self) {}

    fn is_distillation_in_progress(&self) -> bool {
        self.shared.is_distillation_in_progress.get()
    }

    fn get_distillation_method(&self) -> DistillationMethod {
        DistillationMethod::Readability
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// The replies that the browser has not answered yet, and the results of
    /// the completed distillations.
    struct Harness {
        pending: Rc<RefCell<Vec<(ReadabilityDistillationReason, ReadabilityResultCallback)>>>,
        completed: Rc<RefCell<Vec<DistillationResult>>>,
        distiller: ReadabilityDistiller,
    }

    fn harness() -> Harness {
        let pending: Rc<RefCell<Vec<(ReadabilityDistillationReason, ReadabilityResultCallback)>>> =
            Rc::new(RefCell::new(Vec::new()));
        let completed = Rc::new(RefCell::new(Vec::new()));
        let request_pending = Rc::clone(&pending);
        let request: RequestDistillationCallback = Rc::new(move |reason, reply| {
            request_pending.borrow_mut().push((reason, reply));
        });
        let complete_sink = Rc::clone(&completed);
        let on_complete: DistillationCompleteCallback = Rc::new(move |result| {
            complete_sink.borrow_mut().push(result.clone());
        });
        Harness {
            pending,
            completed,
            distiller: ReadabilityDistiller::new(request, on_complete),
        }
    }

    fn distill(distiller: &mut ReadabilityDistiller, request: &DistillationRequest<'_, ()>) {
        <ReadabilityDistiller as ReadAnythingDistiller<()>>::distill(distiller, request);
    }

    fn in_progress(distiller: &ReadabilityDistiller) -> bool {
        <ReadabilityDistiller as ReadAnythingDistiller<()>>::is_distillation_in_progress(distiller)
    }

    fn request(reason: ReadabilityDistillationReason) -> DistillationRequest<'static, ()> {
        DistillationRequest {
            reason: Some(reason),
            ..Default::default()
        }
    }

    /// Answers the first pending request.
    fn reply(harness: &Harness, result: ReadabilityDistillationResult, title: &str, content: &str) {
        let next = harness.pending.borrow_mut().remove(0);
        (next.1)(result, title, content);
    }

    #[test]
    fn distill_forwards_the_reason_and_reports_progress() {
        let mut h = harness();
        assert!(!in_progress(&h.distiller));
        distill(
            &mut h.distiller,
            &request(ReadabilityDistillationReason::TreeChanged),
        );
        assert!(in_progress(&h.distiller));
        assert_eq!(
            h.pending.borrow().first().map(|pending| pending.0),
            Some(ReadabilityDistillationReason::TreeChanged)
        );
        assert_eq!(
            <ReadabilityDistiller as ReadAnythingDistiller<()>>::get_distillation_method(
                &h.distiller
            ),
            DistillationMethod::Readability
        );
    }

    #[test]
    fn success_delivers_html_and_clears_progress() {
        let mut h = harness();
        distill(
            &mut h.distiller,
            &request(ReadabilityDistillationReason::Redistill),
        );
        reply(
            &h,
            ReadabilityDistillationResult::Success,
            "Title",
            "<p>x</p>",
        );
        assert!(!in_progress(&h.distiller));
        let completed = h.completed.borrow();
        assert_eq!(completed.len(), 1);
        assert_eq!(completed[0].result_type, DistillationResultType::Html);
        assert_eq!(completed[0].title, "Title");
        assert_eq!(completed[0].html_content, "<p>x</p>");
    }

    #[test]
    fn cancelled_reply_is_ignored_but_clears_progress() {
        let mut h = harness();
        distill(
            &mut h.distiller,
            &request(ReadabilityDistillationReason::Redistill),
        );
        reply(&h, ReadabilityDistillationResult::Cancelled, "", "");
        assert!(h.completed.borrow().is_empty());
        assert!(!in_progress(&h.distiller));
    }

    #[test]
    fn superseded_reply_does_nothing() {
        let mut h = harness();
        distill(
            &mut h.distiller,
            &request(ReadabilityDistillationReason::TreeChanged),
        );
        distill(
            &mut h.distiller,
            &request(ReadabilityDistillationReason::Redistill),
        );
        // The first reply comes from the superseded request.
        let first = h.pending.borrow_mut().remove(0);
        (first.1)(ReadabilityDistillationResult::Success, "Old", "old");
        assert!(h.completed.borrow().is_empty());
        assert!(in_progress(&h.distiller));
        reply(&h, ReadabilityDistillationResult::Success, "New", "new");
        assert_eq!(h.completed.borrow().len(), 1);
        assert_eq!(h.completed.borrow()[0].title, "New");
    }

    #[test]
    fn reply_after_the_distiller_is_dropped_does_nothing() {
        let mut h = harness();
        distill(
            &mut h.distiller,
            &request(ReadabilityDistillationReason::Redistill),
        );
        let pending = h.pending.borrow_mut().remove(0);
        let completed = Rc::clone(&h.completed);
        drop(h);
        (pending.1)(ReadabilityDistillationResult::Success, "T", "c");
        assert!(completed.borrow().is_empty());
    }

    #[test]
    #[should_panic(expected = "requires a reason")]
    fn distill_without_reason_panics() {
        let mut h = harness();
        distill(&mut h.distiller, &DistillationRequest::<()>::default());
    }
}
