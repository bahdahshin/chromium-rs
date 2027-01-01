// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/arc/optin/arc_terms_of_service_negotiator.{h,cc}`.
//!
//! The C++ base class is a trait. Its state is in [`ArcTermsOfServiceNegotiatorBase`],
//! which the implementor returns from [`ArcTermsOfServiceNegotiator::base`]. The
//! pure virtual `StartNegotiationImpl` is [`ArcTermsOfServiceNegotiator::start_negotiation_impl`].

/// `NegotiationCallback`: called with `true` if the terms were accepted.
pub type NegotiationCallback = Box<dyn FnOnce(bool)>;

/// The state of `ArcTermsOfServiceNegotiator`: the callback that is pending.
#[derive(Default)]
pub struct ArcTermsOfServiceNegotiatorBase {
    pending_callback: Option<NegotiationCallback>,
}

/// `ArcTermsOfServiceNegotiator`.
pub trait ArcTermsOfServiceNegotiator {
    /// The state of the base class.
    fn base(&mut self) -> &mut ArcTermsOfServiceNegotiatorBase;

    /// `StartNegotiationImpl`: performs the implementation specific action to
    /// start the negotiation. It reports the result with
    /// [`ArcTermsOfServiceNegotiator::report_result`].
    fn start_negotiation_impl(&mut self);

    /// `StartNegotiation`: invokes `callback` with `true` if the user accepts
    /// the terms, and with `false` if the user rejects them. Dropping the
    /// negotiator cancels the operation, so `callback` is then never invoked.
    ///
    /// # Panics
    ///
    /// Panics if a negotiation is already pending (`CHECK`).
    fn start_negotiation(&mut self, callback: NegotiationCallback) {
        assert!(
            self.base().pending_callback.is_none(),
            "StartNegotiation() while a negotiation is pending"
        );
        self.base().pending_callback = Some(callback);
        self.start_negotiation_impl();
    }

    /// `ReportResult`: reports the result of the negotiation through the
    /// callback, then resets it. `accepted` is true if the terms were accepted.
    ///
    /// # Panics
    ///
    /// Panics if no negotiation is pending (`CHECK`).
    fn report_result(&mut self, accepted: bool) {
        let callback = self.base().pending_callback.take();
        match callback {
            Some(callback) => callback(accepted),
            None => panic!("ReportResult() without a pending negotiation"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Default)]
    struct Fake {
        base: ArcTermsOfServiceNegotiatorBase,
        started: usize,
        accept_on_start: Option<bool>,
    }

    impl ArcTermsOfServiceNegotiator for Fake {
        fn base(&mut self) -> &mut ArcTermsOfServiceNegotiatorBase {
            &mut self.base
        }

        fn start_negotiation_impl(&mut self) {
            self.started += 1;
            if let Some(accepted) = self.accept_on_start {
                self.report_result(accepted);
            }
        }
    }

    #[test]
    fn reports_acceptance_from_the_implementation() {
        let result = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&result);
        let mut fake = Fake {
            accept_on_start: Some(true),
            ..Fake::default()
        };
        fake.start_negotiation(Box::new(move |accepted| {
            *sink.borrow_mut() = Some(accepted)
        }));
        assert_eq!(fake.started, 1);
        assert_eq!(*result.borrow(), Some(true));
    }

    #[test]
    fn callback_runs_once_when_reported_later() {
        let result = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&result);
        let mut fake = Fake::default();
        fake.start_negotiation(Box::new(move |accepted| sink.borrow_mut().push(accepted)));
        assert!(result.borrow().is_empty());
        fake.report_result(false);
        assert_eq!(*result.borrow(), vec![false]);
        assert!(fake.base.pending_callback.is_none());
    }

    #[test]
    #[should_panic]
    fn starting_twice_is_a_check_failure() {
        let mut fake = Fake::default();
        fake.start_negotiation(Box::new(|_| {}));
        fake.start_negotiation(Box::new(|_| {}));
    }
}
