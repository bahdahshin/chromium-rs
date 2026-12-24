// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A geolocation client that uses only the public IP address
//! (`public_ip_address_geolocator.h`, `public_ip_address_geolocator.cc`).
//!
//! The C++ class implements the `mojom::Geolocation` interface. The Mojo
//! binding is not ported. The caller calls [`PublicIpAddressGeolocator::query_next_position`]
//! and passes a bad message callback, which the C++ code reports through Mojo.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::time::Time;

use crate::env::Env;
use crate::public_ip_address_location_notifier::{
    PublicIpAddressLocationNotifier, QueryNextPositionCallback,
};
use crate::types::GeopositionResult;

/// Receives the message for a bad request. It is called only while a request
/// is being processed. In C++ it is `RepeatingCallback<void(std::string_view)>`.
pub type BadMessageCallback = Rc<dyn Fn(&str)>;

/// `mojom::GeolocationClientId`. The values are logged to UMA.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeolocationClientId {
    ForTesting = 0,
    GeolocationServiceImpl = 1,
    GeoLanguageProvider = 2,
    FingerprintDataLoader = 3,
    Omnibox = 4,
}

const HIST_CLIENT_ID: &str = "Geolocation.PublicIpAddressGeolocator.ClientId";

/// An implementation of geolocation that uses only public IP address-based
/// geolocation. It is a cheap handle, and clones share the same state.
#[derive(Clone)]
pub struct PublicIpAddressGeolocator {
    inner: Rc<RefCell<Inner>>,
}

struct Inner {
    histograms: Histograms,
    /// The callback for the query in progress. `None` when no query is
    /// running.
    query_next_position_callback: Option<QueryNextPositionCallback>,
    /// The time of the latest position this client received.
    last_updated_timestamp: Time,
    notifier: PublicIpAddressLocationNotifier,
    client_id: GeolocationClientId,
    bad_message_callback: BadMessageCallback,
}

impl PublicIpAddressGeolocator {
    /// Creates a geolocator on `notifier`. `bad_message_callback` is called
    /// when a client misuses the interface.
    pub fn new(
        env: &Env,
        notifier: PublicIpAddressLocationNotifier,
        client_id: GeolocationClientId,
        bad_message_callback: BadMessageCallback,
    ) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                histograms: env.histograms.clone(),
                query_next_position_callback: None,
                last_updated_timestamp: Time::default(),
                notifier,
                client_id,
                bad_message_callback,
            })),
        }
    }

    /// Asks for the next position newer than the last one this client got.
    /// Only one query may be in progress. A second one is a bad message, and
    /// its callback is dropped without running.
    pub fn query_next_position(&self, callback: QueryNextPositionCallback) {
        let (bad_message, notifier, last_updated, client_id, histograms) = {
            let mut inner = self.inner.borrow_mut();
            if inner.query_next_position_callback.is_some() {
                (
                    Some(inner.bad_message_callback.clone()),
                    None,
                    Time::default(),
                    inner.client_id,
                    inner.histograms.clone(),
                )
            } else {
                // Keep the callback for when a new position arrives.
                inner.query_next_position_callback = Some(callback);
                (
                    None,
                    Some(inner.notifier.clone()),
                    inner.last_updated_timestamp,
                    inner.client_id,
                    inner.histograms.clone(),
                )
            }
        };
        if let Some(bad_message) = bad_message {
            bad_message("Overlapping calls to QueryNextPosition are prohibited.");
            return;
        }
        let Some(notifier) = notifier else {
            return;
        };
        // Ask for the position after the latest one this client received.
        let weak: Weak<RefCell<Inner>> = Rc::downgrade(&self.inner);
        notifier.query_next_position(
            last_updated,
            Box::new(move |result| {
                if let Some(inner) = weak.upgrade() {
                    on_position_update(&inner, result);
                }
            }),
        );
        histograms.record(HIST_CLIENT_ID, client_id as i64);
    }

    /// The accuracy toggle is ignored by this implementation, as in C++.
    pub fn set_high_accuracy_hint(&self, _high_accuracy: bool) {}
}

/// `OnPositionUpdate`. Remembers the time of a position and gives it to the
/// caller.
fn on_position_update(inner: &Rc<RefCell<Inner>>, result: GeopositionResult) {
    let callback = {
        let mut state = inner.borrow_mut();
        if let Some(position) = result.position() {
            state.last_updated_timestamp = position.timestamp;
        }
        state.query_next_position_callback.take()
    };
    if let Some(callback) = callback {
        callback(result);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network_location_request::LocationTransport;
    use crate::test_support::{run_until_no_tasks, FakeTransport};
    use crate::types::GeopositionErrorCode;
    use std::cell::RefCell;

    struct Setup {
        env: Env,
        transport: Rc<FakeTransport>,
        geolocator: PublicIpAddressGeolocator,
        bad_messages: Rc<RefCell<Vec<String>>>,
    }

    fn setup() -> Setup {
        let env = Env::default();
        let transport = Rc::new(FakeTransport::default());
        let notifier = PublicIpAddressLocationNotifier::new(
            &env,
            Some(transport.clone() as Rc<dyn LocationTransport>),
            "",
        );
        let bad_messages = Rc::new(RefCell::new(Vec::new()));
        let bad_message_sink = bad_messages.clone();
        let geolocator = PublicIpAddressGeolocator::new(
            &env,
            notifier,
            GeolocationClientId::ForTesting,
            Rc::new(move |message: &str| bad_message_sink.borrow_mut().push(message.to_owned())),
        );
        Setup {
            env,
            transport,
            geolocator,
            bad_messages,
        }
    }

    #[test]
    fn bind_and_query() {
        let setup = setup();
        let received: Rc<RefCell<Option<GeopositionResult>>> = Rc::new(RefCell::new(None));
        let sink = received.clone();
        setup
            .geolocator
            .query_next_position(Box::new(move |result| {
                *sink.borrow_mut() = Some(result);
            }));
        assert_eq!(1, setup.transport.num_pending());
        let request = setup.transport.last_request();
        let url = request.map(|r| r.url).unwrap_or_default();
        assert!(url.starts_with("https://www.googleapis.com/geolocation/v1/geolocate"));
        setup.transport.respond(
            Some(r#"{"accuracy": 100.0, "location": {"lat": 10.0, "lng": 20.0}}"#),
            200,
        );
        setup.env.tasks.run_until_idle();
        let result = received.borrow().clone();
        let Some(GeopositionResult::Position(position)) = result else {
            panic!("expected a position");
        };
        assert_eq!(100.0, position.accuracy);
        assert_eq!(10.0, position.latitude);
        assert_eq!(20.0, position.longitude);
        assert!(setup.bad_messages.borrow().is_empty());
    }

    #[test]
    fn overlapping_calls_are_a_bad_message() {
        let setup = setup();
        let fired = Rc::new(RefCell::new(0));
        for _ in 0..2 {
            let fired = fired.clone();
            setup.geolocator.query_next_position(Box::new(move |_| {
                *fired.borrow_mut() += 1;
            }));
        }
        assert_eq!(1, setup.bad_messages.borrow().len());
        assert_eq!(
            vec!["Overlapping calls to QueryNextPosition are prohibited."],
            *setup.bad_messages.borrow()
        );
        // The first query is still waiting, and nothing has fired.
        assert_eq!(0, *fired.borrow());
        // The first query can still complete with an error.
        setup.transport.respond(Some(""), 500);
        setup.env.tasks.run_until_idle();
        run_until_no_tasks(&setup.env);
        assert_eq!(1, *fired.borrow());
    }

    #[test]
    fn error_is_passed_to_the_caller() {
        let setup = setup();
        let received: Rc<RefCell<Option<GeopositionResult>>> = Rc::new(RefCell::new(None));
        let sink = received.clone();
        setup
            .geolocator
            .query_next_position(Box::new(move |result| {
                *sink.borrow_mut() = Some(result);
            }));
        setup.transport.respond(Some(""), 500);
        setup.env.tasks.run_until_idle();
        let result = received.borrow().clone();
        let Some(GeopositionResult::Error(error)) = result else {
            panic!("expected an error");
        };
        assert_eq!(GeopositionErrorCode::PositionUnavailable, error.error_code);
    }
}
