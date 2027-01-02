// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/payments/core/has_enrolled_instrument_query.{h,cc}`.
//!
//! Keeps track of `hasEnrolledInstrument()` queries per browser context. A
//! frame and its top-level origin may make one query, and may repeat it, for
//! 30 minutes. A different query from the same pair of origins is refused
//! until the 30 minutes have passed.
//!
//! The C++ one-shot timers are tasks of the [`TaskQueue`] given to
//! [`HasEnrolledInstrumentQuery::new`]. Cancelling a timer cancels its task.
//! Dropping the object cancels every timer, as destroying the `WeakPtrFactory`
//! and the `OneShotTimer`s does in C++. The expiry task reaches the state
//! through a `Weak` reference.
//!
//! The origin keys are the serializations of the `GURL`s, joined with `:`.
//! They are kept as bytes, as the C++ keys are `std::string`.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use components_feature_engagement_s1::keyed_service::KeyedService;
use url_s2::gurl::GURL;

/// A mapping of payment method names to the corresponding JSON-stringified
/// payment method data: `std::map<std::string, std::set<std::string>>`.
pub type PaymentQuery = BTreeMap<String, BTreeSet<String>>;

/// How long a query from one pair of origins stays remembered.
const QUOTA_DURATION_MINUTES: i64 = 30;

#[derive(Default)]
struct State {
    /// One pending expiry task per origin pair, which allows the frame to
    /// invoke `hasEnrolledInstrument()` with the same identifier again.
    timers: BTreeMap<Vec<u8>, TaskId>,
    /// The last query of each origin pair.
    queries: BTreeMap<Vec<u8>, PaymentQuery>,
}

/// `payments::HasEnrolledInstrumentQuery`.
pub struct HasEnrolledInstrumentQuery {
    task_queue: TaskQueue,
    state: Rc<RefCell<State>>,
}

impl HasEnrolledInstrumentQuery {
    /// `HasEnrolledInstrumentQuery::HasEnrolledInstrumentQuery()`. The expiry
    /// timers run on `task_queue`.
    pub fn new(task_queue: TaskQueue) -> Self {
        Self {
            task_queue,
            state: Rc::new(RefCell::new(State::default())),
        }
    }

    /// `HasEnrolledInstrumentQuery::CanQuery()`. Returns whether
    /// `top_level_origin` and `frame_origin` can call `hasEnrolledInstrument()`
    /// with `query`. The first query of an origin pair is remembered for 30
    /// minutes. Later queries of that pair must be equal to it.
    pub fn can_query(
        &mut self,
        top_level_origin: &GURL,
        frame_origin: &GURL,
        query: &PaymentQuery,
    ) -> bool {
        let mut id = frame_origin.spec().to_vec();
        id.push(b':');
        id.extend_from_slice(top_level_origin.spec());

        if !self.state.borrow().queries.contains_key(&id) {
            let weak: Weak<RefCell<State>> = Rc::downgrade(&self.state);
            let expiry_id = id.clone();
            let timer = self.task_queue.post_delayed(
                TimeDelta::from_minutes(QUOTA_DURATION_MINUTES),
                move || {
                    if let Some(state) = weak.upgrade() {
                        expire_quota_for_frame_origin(&state, &expiry_id);
                    }
                },
            );
            let mut state = self.state.borrow_mut();
            state.timers.insert(id.clone(), timer);
            state.queries.insert(id, query.clone());
            return true;
        }

        self.state.borrow().queries.get(&id) == Some(query)
    }
}

/// `HasEnrolledInstrumentQuery::ExpireQuotaForFrameOrigin()`: forgets the query
/// remembered for `id`.
fn expire_quota_for_frame_origin(state: &RefCell<State>, id: &[u8]) {
    let mut state = state.borrow_mut();
    state.timers.remove(id);
    state.queries.remove(id);
}

impl KeyedService for HasEnrolledInstrumentQuery {
    /// `HasEnrolledInstrumentQuery::Shutdown()`. Cancels the pending expiry
    /// timers. The remembered queries stay, as in C++.
    fn shutdown(&mut self) {
        let timers = std::mem::take(&mut self.state.borrow_mut().timers);
        for timer in timers.values() {
            self.task_queue.cancel(*timer);
        }
    }
}

impl Drop for HasEnrolledInstrumentQuery {
    fn drop(&mut self) {
        // The timers are owned by this object in C++, so they stop with it.
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(entries: &[(&str, &str)]) -> PaymentQuery {
        let mut query = PaymentQuery::new();
        for (method, data) in entries {
            query
                .entry((*method).to_string())
                .or_default()
                .insert((*data).to_string());
        }
        query
    }

    fn url(spec: &str) -> GURL {
        url_parse_s1::gurl(spec)
    }

    #[test]
    fn same_https_origin_cannot_query_two_different_card_networks() {
        let mut guard = HasEnrolledInstrumentQuery::new(TaskQueue::default());
        assert!(guard.can_query(
            &url("https://example.test"),
            &url("https://example.test"),
            &query(&[("basic-card", "{supportedNetworks: ['amex']}")]),
        ));
        assert!(!guard.can_query(
            &url("https://example.test"),
            &url("https://example.test"),
            &query(&[("basic-card", "{supportedNetworks: ['visa']}")]),
        ));
    }

    #[test]
    fn same_localhost_origin_cannot_query_two_different_card_networks() {
        let mut guard = HasEnrolledInstrumentQuery::new(TaskQueue::default());
        assert!(guard.can_query(
            &url("http://localhost:8080"),
            &url("http://localhost:8080"),
            &query(&[("basic-card", "{supportedNetworks: ['amex']}")]),
        ));
        assert!(!guard.can_query(
            &url("http://localhost:8080"),
            &url("http://localhost:8080"),
            &query(&[("basic-card", "{supportedNetworks: ['visa']}")]),
        ));
    }

    #[test]
    fn same_file_origin_cannot_query_two_different_card_networks() {
        let mut guard = HasEnrolledInstrumentQuery::new(TaskQueue::default());
        assert!(guard.can_query(
            &url("file:///tmp/test.html"),
            &url("file:///tmp/test.html"),
            &query(&[("basic-card", "{supportedNetworks: ['amex']}")]),
        ));
        assert!(!guard.can_query(
            &url("file:///tmp/test.html"),
            &url("file:///tmp/test.html"),
            &query(&[("basic-card", "{supportedNetworks: ['visa']}")]),
        ));
    }

    #[test]
    fn different_https_origins_can_query_two_different_card_networks() {
        let mut guard = HasEnrolledInstrumentQuery::new(TaskQueue::default());
        assert!(guard.can_query(
            &url("https://example.test"),
            &url("https://example.test"),
            &query(&[("basic-card", "{supportedNetworks: ['amex']}")]),
        ));
        assert!(guard.can_query(
            &url("https://not-example.test"),
            &url("https://not-example.test"),
            &query(&[("basic-card", "{supportedNetworks: ['visa']}")]),
        ));
    }

    #[test]
    fn different_localhost_origins_can_query_two_different_card_networks() {
        let mut guard = HasEnrolledInstrumentQuery::new(TaskQueue::default());
        assert!(guard.can_query(
            &url("http://localhost:8080"),
            &url("http://localhost:8080"),
            &query(&[("basic-card", "{supportedNetworks: ['amex']}")]),
        ));
        assert!(guard.can_query(
            &url("http://localhost:9090"),
            &url("http://localhost:9090"),
            &query(&[("basic-card", "{supportedNetworks: ['visa']}")]),
        ));
    }

    #[test]
    fn different_file_origins_can_query_two_different_card_networks() {
        let mut guard = HasEnrolledInstrumentQuery::new(TaskQueue::default());
        assert!(guard.can_query(
            &url("file:///tmp/test.html"),
            &url("file:///tmp/test.html"),
            &query(&[("basic-card", "{supportedNetworks: ['amex']}")]),
        ));
        assert!(guard.can_query(
            &url("file:///tmp/not-test.html"),
            &url("file:///tmp/not-test.html"),
            &query(&[("basic-card", "{supportedNetworks: ['visa']}")]),
        ));
    }

    #[test]
    fn same_origin_cannot_query_basic_card_with_two_different_card_networks() {
        let mut guard = HasEnrolledInstrumentQuery::new(TaskQueue::default());
        assert!(guard.can_query(
            &url("https://example.test"),
            &url("https://example.test"),
            &query(&[
                ("basic-card", "{supportedNetworks: ['visa']}"),
                ("https://alicepay.test", "{alicePayParameter: 1}"),
            ]),
        ));
        assert!(!guard.can_query(
            &url("https://example.test"),
            &url("https://example.test"),
            &query(&[
                ("basic-card", "{supportedNetworks: ['visa']}"),
                ("https://bobpay.test", "{bobPayParameter: 2}"),
            ]),
        ));
        assert!(!guard.can_query(
            &url("https://example.test"),
            &url("https://example.test"),
            &query(&[
                ("basic-card", "{supportedNetworks: ['amex']}"),
                ("https://bobpay.test", "{bobPayParameter: 2}"),
            ]),
        ));
    }

    #[test]
    fn different_origins_can_query_basic_card_with_two_different_card_networks() {
        let mut guard = HasEnrolledInstrumentQuery::new(TaskQueue::default());
        assert!(guard.can_query(
            &url("https://example.test"),
            &url("https://example.test"),
            &query(&[("basic-card", "{supportedNetworks: ['visa']}")]),
        ));
        assert!(guard.can_query(
            &url("https://not-example.test"),
            &url("https://not-example.test"),
            &query(&[("basic-card", "{supportedNetworks: ['amex']}")]),
        ));
    }

    #[test]
    fn same_origin_can_query_several_different_payment_method_identifiers() {
        let mut guard = HasEnrolledInstrumentQuery::new(TaskQueue::default());
        assert!(guard.can_query(
            &url("https://example.test"),
            &url("https://example.test"),
            &query(&[
                ("basic-card", "{supportedNetworks: ['visa']}"),
                ("https://alicepay.test", "{alicePayParameter: 1}"),
            ]),
        ));
        assert!(!guard.can_query(
            &url("https://example.test"),
            &url("https://example.test"),
            &query(&[
                ("https://alicepay.test", "{alicePayParameter: 1}"),
                ("https://bobpay.test", "{bobPayParameter: 2}"),
            ]),
        ));
        assert!(!guard.can_query(
            &url("https://example.test"),
            &url("https://example.test"),
            &query(&[
                ("https://bobpay.test", "{bobPayParameter: 2}"),
                ("basic-card", "{supportedNetworks: ['visa']}"),
            ]),
        ));
    }

    #[test]
    fn same_origin_cannot_query_different_methods_without_per_method_quota() {
        let mut guard = HasEnrolledInstrumentQuery::new(TaskQueue::default());
        assert!(guard.can_query(
            &url("https://example.test"),
            &url("https://example.test"),
            &query(&[
                ("basic-card", "{supportedNetworks: ['visa']}"),
                ("https://alicepay.test", "{alicePayParameter: 1}"),
            ]),
        ));
        assert!(!guard.can_query(
            &url("https://example.test"),
            &url("https://example.test"),
            &query(&[
                ("https://alicepay.test", "{alicePayParameter: 1}"),
                ("https://bobpay.test", "{bobPayParameter: 2}"),
            ]),
        ));
        assert!(!guard.can_query(
            &url("https://example.test"),
            &url("https://example.test"),
            &query(&[
                ("https://bobpay.test", "{bobPayParameter: 2}"),
                ("basic-card", "{supportedNetworks: ['visa']}"),
            ]),
        ));
    }

    #[test]
    fn same_website_different_quota_policy() {
        let mut guard = HasEnrolledInstrumentQuery::new(TaskQueue::default());
        let example = || url("https://example.test");
        let basic_and_alice = || {
            query(&[
                ("basic-card", "{supportedNetworks: ['visa']}"),
                ("https://alicepay.test", "{alicePayParameter: 1}"),
            ])
        };
        let alice_and_bob = || {
            query(&[
                ("https://alicepay.test", "{alicePayParameter: 1}"),
                ("https://bobpay.test", "{bobPayParameter: 2}"),
            ])
        };
        let bob_and_basic = || {
            query(&[
                ("https://bobpay.test", "{bobPayParameter: 2}"),
                ("basic-card", "{supportedNetworks: ['visa']}"),
            ])
        };

        // First instance of https://example.test has per-method quota feature enabled
        // and so can query different payment methods, as long as the method-specific
        // data stays the same.
        assert!(guard.can_query(&example(), &example(), &basic_and_alice()));
        assert!(!guard.can_query(&example(), &example(), &alice_and_bob()));
        assert!(!guard.can_query(&example(), &example(), &bob_and_basic()));

        // Second instance of https://example.test has per-method quota feature
        // disabled and so can only repeat the first query.
        assert!(!guard.can_query(&example(), &example(), &alice_and_bob()));
        assert!(guard.can_query(&example(), &example(), &basic_and_alice()));
        assert!(!guard.can_query(&example(), &example(), &bob_and_basic()));

        // The two website queries can be interleaved any number of times in any order
        // with the same results.
        assert!(guard.can_query(&example(), &example(), &basic_and_alice()));
        assert!(!guard.can_query(&example(), &example(), &bob_and_basic()));
        assert!(!guard.can_query(&example(), &example(), &alice_and_bob()));
        assert!(guard.can_query(&example(), &example(), &basic_and_alice()));
        assert!(!guard.can_query(&example(), &example(), &alice_and_bob()));
        assert!(!guard.can_query(&example(), &example(), &bob_and_basic()));
    }

    #[test]
    fn query_expires_after_thirty_minutes() {
        let queue = TaskQueue::default();
        let mut guard = HasEnrolledInstrumentQuery::new(queue.clone());
        let example = || url("https://example.test");
        assert!(guard.can_query(&example(), &example(), &query(&[("basic-card", "a")])));
        assert!(!guard.can_query(&example(), &example(), &query(&[("basic-card", "b")])));
        queue.fast_forward_by(TimeDelta::from_minutes(29));
        assert!(!guard.can_query(&example(), &example(), &query(&[("basic-card", "b")])));
        queue.fast_forward_by(TimeDelta::from_minutes(1));
        assert!(guard.can_query(&example(), &example(), &query(&[("basic-card", "b")])));
    }

    #[test]
    fn shutdown_cancels_expiry_but_keeps_queries() {
        let queue = TaskQueue::default();
        let mut guard = HasEnrolledInstrumentQuery::new(queue.clone());
        let example = || url("https://example.test");
        assert!(guard.can_query(&example(), &example(), &query(&[("basic-card", "a")])));
        assert_eq!(queue.pending_count(), 1);
        guard.shutdown();
        assert_eq!(queue.pending_count(), 0);
        assert!(!guard.can_query(&example(), &example(), &query(&[("basic-card", "b")])));
    }
}
