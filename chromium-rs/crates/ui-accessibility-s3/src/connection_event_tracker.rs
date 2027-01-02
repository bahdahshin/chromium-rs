// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/gcm/engine/connection_event_tracker.{h,cc}`.
//!
//! The tracker keeps the last connection attempts, and writes them into the
//! login request when the client logs in. The C++ reads the wall clock with
//! `base::Time::Now()`. Here the clock is given to the tracker.
//!
//! The `mcs_proto::ClientEvent` message of `mcs.proto` is not in the
//! `google-apis-youtube-music-s1` stand-ins, so [`ClientEvent`] has the fields
//! that the tracker sets, with their numbers from `mcs.proto`. The login
//! request's repeated `client_event` field is the trait [`ClientEventSink`].

use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::time::{Clock, Time};
use net_base_s2::net_error_list::{ERR_CONNECTION_RESET, OK};
use net_base_s5::network_change_notifier::NetworkChangeNotifier;

/// `kMaxClientEvents`: the number of completed events that are kept.
const MAX_CLIENT_EVENTS: usize = 30;

/// `mcs_proto::ClientEvent::Type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ClientEventType {
    /// `UNKNOWN = 0`.
    #[default]
    Unknown = 0,
    /// `DISCARDED_EVENTS = 1`.
    DiscardedEvents = 1,
    /// `FAILED_CONNECTION = 2`.
    FailedConnection = 2,
    /// `SUCCESSFUL_CONNECTION = 3`.
    SuccessfulConnection = 3,
}

/// The fields of `mcs_proto::ClientEvent` that the tracker sets. A field that
/// is not set is `None`, as `has_` reports it in C++.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClientEvent {
    /// `type`.
    pub event_type: ClientEventType,
    /// `number_discarded_events`.
    pub number_discarded_events: Option<u32>,
    /// `network_type`: a `NetworkChangeNotifier::ConnectionType` value.
    pub network_type: Option<i32>,
    /// `time_connection_started_ms`, in milliseconds since the Unix epoch.
    pub time_connection_started_ms: Option<u64>,
    /// `time_connection_ended_ms`, in milliseconds since the Unix epoch.
    pub time_connection_ended_ms: Option<u64>,
    /// `error_code`: a `net::Error` value.
    pub error_code: Option<i32>,
    /// `time_connection_established_ms`, in milliseconds since the Unix epoch.
    pub time_connection_established_ms: Option<u64>,
}

/// The repeated `client_event` field of `mcs_proto::LoginRequest`.
pub trait ClientEventSink {
    /// `add_client_event()`: a new event at the end of the field.
    fn add_client_event(&mut self) -> &mut ClientEvent;
}

/// `ConnectionEventTracker`.
pub struct ConnectionEventTracker {
    clock: Rc<dyn Clock>,
    completed_events: VecDeque<ClientEvent>,
    current_event: ClientEvent,
    number_discarded_events: u32,
}

/// The milliseconds since the Unix epoch of `now`, as
/// `InMillisecondsSinceUnixEpoch()`.
fn unix_millis(now: Time) -> u64 {
    let unix_epoch = Time::UNIX_EPOCH.since_origin().in_millis();
    (now.since_origin().in_millis() - unix_epoch) as u64
}

impl ConnectionEventTracker {
    /// `ConnectionEventTracker()`, reading the time from `clock`.
    pub fn new(clock: Rc<dyn Clock>) -> Self {
        Self {
            clock,
            completed_events: VecDeque::new(),
            current_event: ClientEvent::default(),
            number_discarded_events: 0,
        }
    }

    /// The current time in milliseconds since the Unix epoch.
    fn now_millis(&self) -> u64 {
        unix_millis(self.clock.now())
    }

    /// `IsEventInProgress()`: a connection attempt has started and has not
    /// ended.
    pub fn is_event_in_progress(&self) -> bool {
        self.current_event.time_connection_started_ms.is_some()
    }

    /// `StartConnectionAttempt()`.
    pub fn start_connection_attempt(&mut self) {
        self.current_event.time_connection_started_ms = Some(self.now_millis());
        self.current_event.network_type = Some(NetworkChangeNotifier::get_connection_type() as i32);
    }

    /// `EndConnectionAttempt()`: moves the current event to the completed
    /// events. The oldest event is dropped, and counted, when the list is full.
    pub fn end_connection_attempt(&mut self) {
        debug_assert!(self.is_event_in_progress());
        if self.completed_events.len() == MAX_CLIENT_EVENTS {
            self.completed_events.pop_front();
            self.number_discarded_events = self.number_discarded_events.saturating_add(1);
        }
        self.current_event.time_connection_ended_ms = Some(self.now_millis());
        self.completed_events.push_back(self.current_event.clone());
        self.current_event = ClientEvent::default();
    }

    /// `ConnectionAttemptSucceeded()`: the current event is a successful
    /// connection, and the completed events are forgotten.
    pub fn connection_attempt_succeeded(&mut self) {
        self.current_event.event_type = ClientEventType::SuccessfulConnection;
        self.current_event.time_connection_established_ms = Some(self.now_millis());
        self.completed_events.clear();
        self.number_discarded_events = 0;
    }

    /// `ConnectionLoginFailed()`: a successful connection failed to log in.
    pub fn connection_login_failed(&mut self) {
        debug_assert_eq!(
            self.current_event.event_type,
            ClientEventType::SuccessfulConnection
        );
        self.current_event.event_type = ClientEventType::FailedConnection;
        self.current_event.time_connection_established_ms = None;
        self.current_event.error_code = Some(ERR_CONNECTION_RESET);
    }

    /// `ConnectionAttemptFailed(error)`: the current event failed with `error`.
    pub fn connection_attempt_failed(&mut self, error: i32) {
        debug_assert_ne!(error, OK);
        self.current_event.event_type = ClientEventType::FailedConnection;
        self.current_event.error_code = Some(error);
    }

    /// `WriteToLoginRequest(request)`: adds a discarded-events entry if events
    /// were dropped, then a copy of each completed event.
    pub fn write_to_login_request(&self, request: &mut dyn ClientEventSink) {
        if self.number_discarded_events > 0 {
            let event = request.add_client_event();
            event.event_type = ClientEventType::DiscardedEvents;
            event.number_discarded_events = Some(self.number_discarded_events);
        }
        for event in &self.completed_events {
            *request.add_client_event() = event.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;

    #[derive(Default)]
    struct FakeLoginRequest {
        client_events: Vec<ClientEvent>,
    }

    impl ClientEventSink for FakeLoginRequest {
        fn add_client_event(&mut self) -> &mut ClientEvent {
            self.client_events.push(ClientEvent::default());
            self.client_events
                .last_mut()
                .expect("an event was just pushed")
        }
    }

    #[test]
    fn successful_attempt() {
        let mut tracker = ConnectionEventTracker::new(Rc::new(TestClock::default()));
        tracker.start_connection_attempt();
        tracker.connection_attempt_succeeded();
        tracker.end_connection_attempt();

        let mut request = FakeLoginRequest::default();
        tracker.write_to_login_request(&mut request);
        assert_eq!(request.client_events.len(), 1);
        for event in &request.client_events {
            assert_eq!(event.event_type, ClientEventType::SuccessfulConnection);
        }
    }
}
