// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/preloading/prefetch/prefetch_dns_prober.{h,cc}`.
//!
//! `PrefetchDNSProber` implements the `network::mojom::ResolveHostClient`
//! interface in C++. The mojom bindings are not used here: the callbacks of
//! the interface are the methods below, which take the native types that the
//! mojom typemaps produce. The caller that owns the mojo receiver forwards the
//! calls.

use std::cell::RefCell;

use net_base_s2::net_error_list::ERR_FAILED;
use net_base_s4::address_list::AddressList;
use net_dns_s1::host_resolver_results::HostResolverEndpointResults;
use net_dns_s1::resolve_error_info::ResolveErrorInfo;

/// `OnDNSResultsCallback`: the net error and the resolved addresses.
pub type OnDNSResultsCallback = Box<dyn FnOnce(i32, &AddressList)>;

/// A `ResolveHostClient` that calls back once with the result of a DNS lookup.
pub struct PrefetchDNSProber {
    /// Taken by the first call that finishes the lookup, or by the drop.
    callback: RefCell<Option<OnDNSResultsCallback>>,
}

impl PrefetchDNSProber {
    /// `PrefetchDNSProber(OnDNSResultsCallback)`. The callback must be set.
    ///
    /// # Panics
    ///
    /// Panics if `callback` is not set, as the `CHECK` of the C++ code does.
    pub fn new(callback: Option<OnDNSResultsCallback>) -> Self {
        assert!(callback.is_some(), "the DNS results callback must be set");
        Self {
            callback: RefCell::new(callback),
        }
    }

    /// `OnTextResults`. Ignored, as in C++.
    pub fn on_text_results(&self, _text_results: &[String]) {}

    /// `OnHostnameResults`. Ignored, as in C++.
    pub fn on_hostname_results(&self, _hosts: &[(String, u16)]) {}

    /// `OnComplete`: passes the error and the addresses to the callback, if it
    /// has not been run yet.
    pub fn on_complete(
        &self,
        error: i32,
        _resolve_error_info: &ResolveErrorInfo,
        resolved_addresses: &AddressList,
        _alternative_endpoints: &HostResolverEndpointResults,
    ) {
        // The callback is taken out before it runs, so that the borrow ends
        // first.
        let callback = self.callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback(error, resolved_addresses);
        }
    }
}

impl Drop for PrefetchDNSProber {
    fn drop(&mut self) {
        // The pipe failed, or the prober went away before the lookup ended.
        // Play it safe and return no success.
        let callback = self.callback.get_mut().take();
        if let Some(callback) = callback {
            callback(ERR_FAILED, &AddressList::new());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    fn lookup_results() -> (Rc<Cell<Option<i32>>>, OnDNSResultsCallback) {
        let result = Rc::new(Cell::new(None));
        let shared = Rc::clone(&result);
        let callback: OnDNSResultsCallback = Box::new(move |error, _addresses| {
            shared.set(Some(error));
        });
        (result, callback)
    }

    #[test]
    fn completion_runs_the_callback_with_the_error() {
        let (result, callback) = lookup_results();
        let prober = PrefetchDNSProber::new(Some(callback));
        prober.on_complete(
            0,
            &ResolveErrorInfo::default(),
            &AddressList::new(),
            &Vec::new(),
        );
        assert_eq!(result.get(), Some(0));
    }

    #[test]
    fn a_second_completion_does_not_run_the_callback_again() {
        let calls = Rc::new(Cell::new(0));
        let shared = Rc::clone(&calls);
        let prober = PrefetchDNSProber::new(Some(Box::new(move |_, _| {
            shared.set(shared.get() + 1);
        })));
        for _ in 0..2 {
            prober.on_complete(
                -3,
                &ResolveErrorInfo::default(),
                &AddressList::new(),
                &Vec::new(),
            );
        }
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn dropping_before_completion_reports_failure() {
        let (result, callback) = lookup_results();
        drop(PrefetchDNSProber::new(Some(callback)));
        assert_eq!(result.get(), Some(ERR_FAILED));
    }

    #[test]
    fn dropping_after_completion_reports_nothing_more() {
        let calls = Rc::new(Cell::new(0));
        let shared = Rc::clone(&calls);
        let prober = PrefetchDNSProber::new(Some(Box::new(move |_, _| {
            shared.set(shared.get() + 1);
        })));
        prober.on_complete(
            0,
            &ResolveErrorInfo::default(),
            &AddressList::new(),
            &Vec::new(),
        );
        drop(prober);
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn text_and_hostname_results_are_ignored() {
        let (result, callback) = lookup_results();
        let prober = PrefetchDNSProber::new(Some(callback));
        prober.on_text_results(&["v=spf1".to_string()]);
        prober.on_hostname_results(&[("a.test".to_string(), 443)]);
        assert_eq!(result.get(), None);
    }

    #[test]
    #[should_panic(expected = "callback must be set")]
    fn a_missing_callback_is_refused() {
        let _prober = PrefetchDNSProber::new(None);
    }
}
