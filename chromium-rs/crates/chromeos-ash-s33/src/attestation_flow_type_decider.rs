// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/attestation/attestation_flow_type_decider.{h,cc}`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromeos_ash_s24::attestation_flow_status_reporter::AttestationFlowStatusReporter;
use chromeos_ash_s29::attestation_flow::ServerProxy;

/// `AttestationFlowTypeDecider::AttestationFlowTypeCheckCallback`.
pub type AttestationFlowTypeCheckCallback = Box<dyn FnOnce(bool)>;

/// `AttestationFlowTypeDecider`: decides if the default (platform-side
/// integrated) flow is a valid option.
///
/// The C++ class binds its callbacks with a `WeakPtr`. A callback whose decider
/// has been destroyed is dropped without running. Here the decider owns one
/// `Rc` token, and the pending callbacks keep only a `Weak` to it.
#[derive(Debug)]
pub struct AttestationFlowTypeDecider {
    alive: Rc<()>,
}

impl Default for AttestationFlowTypeDecider {
    fn default() -> Self {
        Self::new()
    }
}

impl AttestationFlowTypeDecider {
    /// Creates a decider.
    pub fn new() -> Self {
        Self { alive: Rc::new(()) }
    }

    /// `CheckType`: checks if the default attestation flow is a valid option.
    ///
    /// The reporter is shared with the callback, so that it is still alive when
    /// the proxy answers.
    pub fn check_type(
        &self,
        server_proxy: &dyn ServerProxy,
        reporter: Rc<RefCell<AttestationFlowStatusReporter>>,
        callback: AttestationFlowTypeCheckCallback,
    ) {
        let alive = Rc::downgrade(&self.alive);
        server_proxy.check_if_any_proxy_present(Box::new(move |is_proxy_present| {
            Self::on_check_proxy_presence(&alive, &reporter, callback, is_proxy_present);
        }));
    }

    /// `OnCheckProxyPresence`.
    fn on_check_proxy_presence(
        alive: &Weak<()>,
        reporter: &Rc<RefCell<AttestationFlowStatusReporter>>,
        callback: AttestationFlowTypeCheckCallback,
        is_proxy_present: bool,
    ) {
        if alive.upgrade().is_none() {
            // The decider was destroyed: the C++ WeakPtr drops the callback.
            return;
        }
        {
            let mut reporter = reporter.borrow_mut();
            reporter.on_has_proxy(is_proxy_present);
            // The integrated flow is currently only allowed if no proxy is present.
            // The system proxy is not detected at runtime, so it is reported as
            // unavailable.
            reporter.on_is_system_proxy_available(false);
        }
        callback(!is_proxy_present);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::metrics::Histograms;
    use std::cell::Cell;

    /// A presence check that the test answers later.
    type PendingCheck = Box<dyn FnOnce(bool)>;

    /// A proxy that answers the presence check with a fixed value, after the
    /// call returns, as the C++ test posts the callback to the task runner.
    struct FakeServerProxy {
        proxy_present: bool,
        calls: Cell<usize>,
        pending: RefCell<Vec<PendingCheck>>,
    }

    impl ServerProxy for FakeServerProxy {
        fn send_enroll_request(
            &self,
            _request: &[u8],
            _on_response: chromeos_ash_s29::attestation_flow::DataCallback,
        ) {
            unreachable!("not used by the type decider");
        }

        fn send_certificate_request(
            &self,
            _request: &[u8],
            _on_response: chromeos_ash_s29::attestation_flow::DataCallback,
        ) {
            unreachable!("not used by the type decider");
        }

        fn check_if_any_proxy_present(&self, callback: Box<dyn FnOnce(bool)>) {
            self.calls.set(self.calls.get() + 1);
            self.pending.borrow_mut().push(callback);
        }
    }

    impl FakeServerProxy {
        fn new(proxy_present: bool) -> Self {
            Self {
                proxy_present,
                calls: Cell::new(0),
                pending: RefCell::new(Vec::new()),
            }
        }

        /// Runs the pending presence callbacks with the fixed answer.
        fn answer(&self) {
            let callbacks: Vec<_> = self.pending.borrow_mut().drain(..).collect();
            for callback in callbacks {
                callback(self.proxy_present);
            }
        }
    }

    /// Runs the decider once and returns the value of the callback.
    fn run_check(
        proxy_present: bool,
        histograms: &Histograms,
    ) -> (Option<bool>, Rc<RefCell<AttestationFlowStatusReporter>>) {
        let proxy = FakeServerProxy::new(proxy_present);
        let reporter = Rc::new(RefCell::new(AttestationFlowStatusReporter::new(
            histograms.clone(),
        )));
        let result = Rc::new(Cell::new(None));
        let sink = Rc::clone(&result);
        let decider = AttestationFlowTypeDecider::new();
        decider.check_type(
            &proxy,
            Rc::clone(&reporter),
            Box::new(move |valid| sink.set(Some(valid))),
        );
        assert_eq!(proxy.calls.get(), 1);
        proxy.answer();
        (result.get(), reporter)
    }

    #[test]
    fn integrated_flow_possible_with_no_proxy_present() {
        let histograms = Histograms::default();
        let (result, reporter) = run_check(false, &histograms);
        assert_eq!(result, Some(true));
        reporter.borrow_mut().on_fallback_flow_status(false);
        drop(reporter);
        // (1 << 1) is set by `on_fallback_flow_status`, and (1 << 5) is set if
        // there is a proxy.
        let expected_entry = 1 << 1;
        assert_eq!(
            histograms.samples("ChromeOS.Attestation.AttestationFlowStatus"),
            vec![expected_entry]
        );
    }

    #[test]
    fn integrated_flow_impossible_with_proxy_present() {
        let histograms = Histograms::default();
        let (result, reporter) = run_check(true, &histograms);
        assert_eq!(result, Some(false));
        reporter.borrow_mut().on_fallback_flow_status(false);
        drop(reporter);
        let expected_entry = (1 << 1) | (1 << 5);
        assert_eq!(
            histograms.samples("ChromeOS.Attestation.AttestationFlowStatus"),
            vec![expected_entry]
        );
    }

    #[test]
    fn dropped_decider_does_not_run_callback() {
        let proxy = FakeServerProxy::new(false);
        let histograms = Histograms::default();
        let reporter = Rc::new(RefCell::new(AttestationFlowStatusReporter::new(histograms)));
        let result = Rc::new(Cell::new(None));
        let sink = Rc::clone(&result);
        {
            let decider = AttestationFlowTypeDecider::new();
            decider.check_type(
                &proxy,
                reporter,
                Box::new(move |valid| sink.set(Some(valid))),
            );
        }
        proxy.answer();
        assert_eq!(result.get(), None);
    }
}
