// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Gives subscribers the device's approximate location, found from its public
//! IP address (`public_ip_address_location_notifier.h`,
//! `public_ip_address_location_notifier.cc`).
//!
//! The C++ class observes `NetworkConnectionTracker`. Here the caller forwards
//! each connection change to [`PublicIpAddressLocationNotifier::on_connection_changed`].

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskId;
use chromium_base::time::{Clock, Time, TimeDelta};

use crate::env::Env;
use crate::network_location_request::{
    LocationResponseResult, LocationTransport, NetworkLocationRequest,
    NetworkLocationRequestResult, NetworkLocationRequestSource,
};
use crate::types::GeopositionResult;
use crate::wifi_data::WifiData;

/// Called with the next position. The position may be an error.
pub type QueryNextPositionCallback = Box<dyn FnOnce(GeopositionResult)>;

/// Time to wait before a network request after a network change. Changes
/// tend to come in clusters.
const NETWORK_CHANGE_REACTION_DELAY: TimeDelta = TimeDelta::from_minutes(5);

/// Provides subscribers with updates of the device's approximate location,
/// from its public IP address.
///
/// Methods take `&self`. Callbacks can call back into the notifier, so the
/// state is behind a shared cell, and no borrow is held while a callback runs.
#[derive(Clone)]
pub struct PublicIpAddressLocationNotifier {
    inner: Rc<RefCell<Inner>>,
}

struct Inner {
    env: Env,
    /// `None` means there is no URL loader factory, so no request is sent.
    transport: Option<Rc<dyn LocationTransport>>,
    api_key: String,
    /// Whether a network change happened since the last request was sent.
    network_changed_since_last_request: bool,
    /// The position from the latest network change, if it has been obtained.
    latest_result: Option<GeopositionResult>,
    /// The delayed reaction to a network change. Cancelled when another change
    /// arrives, so that only the last one counts.
    react_to_network_change: Option<TaskId>,
    /// The request in flight, if any.
    network_location_request: Option<NetworkLocationRequest>,
    /// Callers waiting for an updated position.
    callbacks: Vec<QueryNextPositionCallback>,
}

impl PublicIpAddressLocationNotifier {
    /// Uses the Google `api_key` and the transport for the network requests.
    pub fn new(env: &Env, transport: Option<Rc<dyn LocationTransport>>, api_key: &str) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                env: env.clone(),
                transport,
                api_key: api_key.to_owned(),
                network_changed_since_last_request: true,
                latest_result: None,
                react_to_network_change: None,
                network_location_request: None,
                callbacks: Vec::new(),
            })),
        }
    }

    /// Asks for the next position that is newer than `time_of_prev_position`.
    ///
    /// * If a position is known that is newer, it is returned at once.
    /// * Otherwise the position is returned once a network change has happened
    ///   and the request completes.
    /// * The callback may never run, if no network change happens.
    pub fn query_next_position(
        &self,
        time_of_prev_position: Time,
        callback: QueryNextPositionCallback,
    ) {
        // If a network location request is in flight, wait for it.
        let in_flight = self.inner.borrow().network_location_request.is_some();
        if in_flight {
            self.inner.borrow_mut().callbacks.push(callback);
            return;
        }
        // If a network change has happened since the last request was sent,
        // start a request and wait for it.
        let changed = self.inner.borrow().network_changed_since_last_request;
        if changed {
            self.inner.borrow_mut().callbacks.push(callback);
            make_network_location_request(&self.inner);
            return;
        }
        let cached = {
            let inner = self.inner.borrow();
            match &inner.latest_result {
                Some(GeopositionResult::Position(position))
                    if position.timestamp > time_of_prev_position =>
                {
                    Some(GeopositionResult::Position(position.clone()))
                }
                _ => None,
            }
        };
        if let Some(result) = cached {
            callback(result);
            return;
        }
        // The cached position is not new enough for this caller, and there has
        // not been a recent network change. Wait for one.
        self.inner.borrow_mut().callbacks.push(callback);
    }

    /// Call this when the network connection changes. The reaction is delayed,
    /// and a later change replaces an earlier one that has not run yet.
    pub fn on_connection_changed(&self) {
        let (tasks, previous) = {
            let inner = self.inner.borrow();
            (inner.env.tasks.clone(), inner.react_to_network_change)
        };
        if let Some(previous) = previous {
            tasks.cancel(previous);
        }
        let weak: Weak<RefCell<Inner>> = Rc::downgrade(&self.inner);
        let id = tasks.post_delayed(NETWORK_CHANGE_REACTION_DELAY, move || {
            if let Some(inner) = weak.upgrade() {
                react_to_network_change(&inner);
            }
        });
        self.inner.borrow_mut().react_to_network_change = Some(id);
    }
}

/// `ReactToNetworkChange`. Starts a request if any caller is waiting.
fn react_to_network_change(inner: &Rc<RefCell<Inner>>) {
    {
        let mut state = inner.borrow_mut();
        state.react_to_network_change = None;
        state.network_changed_since_last_request = true;
        // The cached position is no longer valid.
        state.latest_result = None;
    }
    let waiting = !inner.borrow().callbacks.is_empty();
    // A request in flight is cancelled by the new one, which is wanted.
    if waiting {
        make_network_location_request(inner);
    }
}

/// `MakeNetworkLocationRequest`. Replaces any request in flight.
fn make_network_location_request(inner: &Rc<RefCell<Inner>>) {
    let (transport, api_key, env, previous) = {
        let mut state = inner.borrow_mut();
        state.network_changed_since_last_request = false;
        let Some(transport) = state.transport.clone() else {
            return;
        };
        let previous = state.network_location_request.take();
        (
            transport,
            state.api_key.clone(),
            state.env.clone(),
            previous,
        )
    };
    // Dropped outside the borrow, which cancels the request in flight.
    drop(previous);
    let weak = Rc::downgrade(inner);
    let callback = Rc::new(
        move |result: LocationResponseResult, _wifi_data: &WifiData| {
            if let Some(inner) = weak.upgrade() {
                on_network_location_response(&inner, result);
            }
        },
    );
    let request = NetworkLocationRequest::new(&env, transport, &api_key, callback);
    request.make_request(
        &WifiData::default(),
        env.tasks.now(),
        NetworkLocationRequestSource::PublicIpAddressGeolocator,
    );
    inner.borrow_mut().network_location_request = Some(request);
}

/// `OnNetworkLocationResponse`. Tells every waiting caller.
fn on_network_location_response(inner: &Rc<RefCell<Inner>>, result: LocationResponseResult) {
    let callbacks = {
        let mut state = inner.borrow_mut();
        if result.result_code != NetworkLocationRequestResult::Success {
            state.network_changed_since_last_request = true;
        } else {
            state.latest_result = Some(result.position.clone());
        }
        // The callbacks are taken out first, and the request is released, so
        // that a callback can ask again.
        state.network_location_request = None;
        std::mem::take(&mut state.callbacks)
    };
    for callback in callbacks {
        callback(result.position.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network_location_request::HTTP_OK;
    use crate::test_support::{expected_url, run_until_no_tasks, FakeTransport};
    use crate::types::validate_geoposition;
    use std::cell::RefCell;
    use std::rc::Rc;

    const API_KEY: &str = "test-api-key";

    /// Records the position passed to the query callback.
    #[derive(Clone, Default)]
    struct Query {
        result: Rc<RefCell<Option<GeopositionResult>>>,
    }

    impl Query {
        fn callback(&self) -> QueryNextPositionCallback {
            let result = self.result.clone();
            Box::new(move |position| *result.borrow_mut() = Some(position))
        }
        fn result(&self) -> Option<GeopositionResult> {
            self.result.borrow().clone()
        }
    }

    struct Setup {
        env: Env,
        transport: Rc<FakeTransport>,
        notifier: PublicIpAddressLocationNotifier,
    }

    fn setup() -> Setup {
        let env = Env::default();
        let transport = Rc::new(FakeTransport::default());
        let notifier = PublicIpAddressLocationNotifier::new(
            &env,
            Some(transport.clone() as Rc<dyn LocationTransport>),
            API_KEY,
        );
        Setup {
            env,
            transport,
            notifier,
        }
    }

    /// Answers the pending request with a valid position at `latitude`.
    fn respond_with_latitude(setup: &Setup, latitude: f64) {
        assert_eq!(1, setup.transport.num_pending());
        let Some(request) = setup.transport.last_request() else {
            panic!("no request was sent");
        };
        assert_eq!(expected_url(API_KEY), request.url);
        let body =
            format!(r#"{{"accuracy": 100.0, "location": {{"lat": {latitude}, "lng": 90.0}}}}"#);
        setup.transport.respond(Some(&body), HTTP_OK);
        setup.env.tasks.run_until_idle();
    }

    fn respond_with_server_error(setup: &Setup) {
        assert_eq!(1, setup.transport.num_pending());
        setup.transport.respond(Some(""), 500);
        setup.env.tasks.run_until_idle();
    }

    fn expect_valid_position(result: Option<GeopositionResult>, latitude: f64) {
        let Some(GeopositionResult::Position(position)) = result else {
            panic!("expected a position, got {result:?}");
        };
        assert!(validate_geoposition(&position));
        assert!((position.latitude - latitude).abs() < 1e-6);
    }

    fn expect_error(result: Option<GeopositionResult>) {
        let Some(GeopositionResult::Error(error)) = result else {
            panic!("expected an error, got {result:?}");
        };
        assert_eq!(
            crate::types::GeopositionErrorCode::PositionUnavailable,
            error.error_code
        );
    }

    fn timestamp_of(result: &Option<GeopositionResult>) -> Time {
        match result {
            Some(GeopositionResult::Position(position)) => position.timestamp,
            _ => Time::default(),
        }
    }

    #[test]
    fn single_query_returns() {
        let setup = setup();
        let query = Query::default();
        setup
            .notifier
            .query_next_position(setup.env.tasks.now(), query.callback());
        respond_with_latitude(&setup, 1.0);
        expect_valid_position(query.result(), 1.0);
    }

    #[test]
    fn older_query_returns_cached() {
        let setup = setup();
        let time = setup.env.tasks.now();
        let query_1 = Query::default();
        setup.notifier.query_next_position(time, query_1.callback());
        respond_with_latitude(&setup, 1.0);
        expect_valid_position(query_1.result(), 1.0);
        // A query for an earlier time gets the cached position.
        let query_2 = Query::default();
        setup
            .notifier
            .query_next_position(time - TimeDelta::from_minutes(5), query_2.callback());
        assert_eq!(0, setup.transport.num_pending());
        expect_valid_position(query_2.result(), 1.0);
    }

    #[test]
    fn subsequent_query_waits_for_network_change() {
        let setup = setup();
        let query_1 = Query::default();
        setup
            .notifier
            .query_next_position(setup.env.tasks.now(), query_1.callback());
        respond_with_latitude(&setup, 1.0);
        expect_valid_position(query_1.result(), 1.0);
        // A query for a newer position than query_1 waits.
        let query_2 = Query::default();
        setup
            .notifier
            .query_next_position(timestamp_of(&query_1.result()), query_2.callback());
        assert_eq!(0, setup.transport.num_pending());
        assert!(query_2.result().is_none());
        // A network change, then the delayed reaction runs.
        setup.notifier.on_connection_changed();
        run_until_no_tasks(&setup.env);
        respond_with_latitude(&setup, 2.0);
        expect_valid_position(query_2.result(), 2.0);
    }

    #[test]
    fn consecutive_network_changes_request_only_once() {
        let setup = setup();
        let query_1 = Query::default();
        setup
            .notifier
            .query_next_position(setup.env.tasks.now(), query_1.callback());
        respond_with_latitude(&setup, 1.0);
        expect_valid_position(query_1.result(), 1.0);
        let query_2 = Query::default();
        setup
            .notifier
            .query_next_position(timestamp_of(&query_1.result()), query_2.callback());
        assert_eq!(0, setup.transport.num_pending());
        // Several changes in a short time.
        for _ in 0..10 {
            setup.notifier.on_connection_changed();
            setup.env.tasks.fast_forward_by(TimeDelta::from_secs(5));
        }
        assert_eq!(0, setup.transport.num_pending());
        assert!(query_2.result().is_none());
        run_until_no_tasks(&setup.env);
        respond_with_latitude(&setup, 2.0);
        expect_valid_position(query_2.result(), 2.0);
    }

    #[test]
    fn multiple_waiting_queries() {
        let setup = setup();
        let query_1 = Query::default();
        setup
            .notifier
            .query_next_position(setup.env.tasks.now(), query_1.callback());
        respond_with_latitude(&setup, 1.0);
        expect_valid_position(query_1.result(), 1.0);
        let query_2 = Query::default();
        let query_3 = Query::default();
        let prev = timestamp_of(&query_1.result());
        setup.notifier.query_next_position(prev, query_2.callback());
        setup.notifier.query_next_position(prev, query_3.callback());
        assert_eq!(0, setup.transport.num_pending());
        assert!(query_2.result().is_none());
        assert!(query_3.result().is_none());
        setup.notifier.on_connection_changed();
        run_until_no_tasks(&setup.env);
        respond_with_latitude(&setup, 2.0);
        expect_valid_position(query_2.result(), 2.0);
        expect_valid_position(query_3.result(), 2.0);
    }

    #[test]
    fn server_error_is_propagated() {
        let setup = setup();
        let query = Query::default();
        setup
            .notifier
            .query_next_position(setup.env.tasks.now(), query.callback());
        respond_with_server_error(&setup);
        expect_error(query.result());
    }

    #[test]
    fn no_transport_never_sends_a_request() {
        let env = Env::default();
        let notifier = PublicIpAddressLocationNotifier::new(&env, None, API_KEY);
        let query = Query::default();
        notifier.query_next_position(env.tasks.now(), query.callback());
        assert!(query.result().is_none());
    }
}
