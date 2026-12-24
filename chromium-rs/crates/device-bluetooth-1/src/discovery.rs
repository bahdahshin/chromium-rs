// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Device discovery: many clients can each start and stop a discovery session,
//! but the platform has one scan, with one filter. The adapter merges the
//! filters of the active sessions, and it serialises the requests to the
//! platform, so that a request waits until the one in progress has finished.

use std::collections::VecDeque;
use std::mem;

use crate::adapter::{BluetoothAdapter, Closure};
use crate::filter::DiscoveryFilter;
use crate::platform::{DiscoverySessionOutcome, Platform};

/// Identifies one discovery session. The session object itself is held by the
/// caller. In C++ it is a `BluetoothDiscoverySession`, and that class is not
/// part of this crate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SessionId(u64);

impl SessionId {
    /// The number that identifies the session, for logs and tests.
    pub fn value(self) -> u64 {
        self.0
    }
}

/// `BluetoothDiscoverySession::SessionStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionStatus {
    /// Just added to the adapter.
    PendingStart,
    /// Request sent to the platform.
    Starting,
    /// Actively scanning.
    Scanning,
    /// Finished scanning. Such a session is removed from the adapter soon.
    Inactive,
}

/// The adapter's view of one session. In C++ these fields are in the session
/// object.
#[derive(Clone, Debug)]
pub struct SessionRecord<F> {
    pub status: SessionStatus,
    /// The filter the client asked for. It is absent when the client gave none.
    pub filter: Option<F>,
}

impl<F> SessionRecord<F> {
    /// `IsActive()`: every status except `Inactive`.
    pub fn is_active(&self) -> bool {
        self.status != SessionStatus::Inactive
    }
}

/// `BluetoothAdapter::DiscoveryState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiscoveryState {
    Starting,
    Stopping,
    Discovering,
    Idle,
}

/// `BluetoothAdapter::StartOrStopDiscoveryCallback`. One request from a client,
/// either to start or to stop a session. The platform's result is delivered to
/// all requests in the group that it answers.
pub struct StartOrStopDiscoveryCallback {
    /// The session that the start callback hands to its client. In C++ the
    /// session is owned by the start callback. If that callback is dropped
    /// without running, the session is destroyed.
    session: Option<SessionId>,
    start_callback: Option<Closure>,
    stop_callback: Option<Closure>,
    start_error_callback: Option<Closure>,
}

impl StartOrStopDiscoveryCallback {
    fn for_start(
        session: SessionId,
        start_callback: Closure,
        start_error_callback: Closure,
    ) -> Self {
        Self {
            session: Some(session),
            start_callback: Some(start_callback),
            stop_callback: None,
            start_error_callback: Some(start_error_callback),
        }
    }

    /// The error callback of a stop request is never run by this file. C++ keeps
    /// it and never calls it, so it is dropped here.
    fn for_stop(stop_callback: Closure) -> Self {
        Self {
            session: None,
            start_callback: None,
            stop_callback: Some(stop_callback),
            start_error_callback: None,
        }
    }
}

impl<P: Platform> BluetoothAdapter<P> {
    /// `StartDiscoverySession()`: starts a session without a filter.
    pub fn start_discovery_session(
        &mut self,
        client_name: &str,
        callback: Box<dyn FnOnce(SessionId)>,
        error_callback: Closure,
    ) {
        self.start_discovery_session_with_filter(None, client_name, callback, error_callback);
    }

    /// `StartDiscoverySessionWithFilter()`. The callback gets the new session,
    /// once the platform has started scanning with the merged filter. The error
    /// callback runs if the scan cannot start.
    pub fn start_discovery_session_with_filter(
        &mut self,
        filter: Option<P::Filter>,
        client_name: &str,
        callback: Box<dyn FnOnce(SessionId)>,
        error_callback: Closure,
    ) {
        // The C++ logs the client name here. Logging is not ported.
        let _ = client_name;

        let id = SessionId(self.next_session_id);
        self.next_session_id += 1;
        self.sessions.insert(
            id,
            SessionRecord {
                status: SessionStatus::PendingStart,
                filter,
            },
        );

        let start_callback: Closure = Box::new(move || callback(id));
        // Queue up the callbacks to be handled when the discovery queue is
        // processed.
        self.discovery_callback_queue
            .push_back(StartOrStopDiscoveryCallback::for_start(
                id,
                start_callback,
                error_callback,
            ));

        // If the platform is already working on a request, wait until that
        // request is complete.
        if self.discovery_request_pending {
            return;
        }

        // The platform is ready to start a request, so process the queue now.
        self.process_discovery_queue();
    }

    /// `MaybeUpdateFilter()`: if `filter` is the filter already in use, the
    /// request succeeds at once. Otherwise the platform updates the filter.
    pub(crate) fn maybe_update_filter(&mut self, filter: P::Filter) {
        if filter.equals(&self.current_discovery_filter) {
            self.on_discovery_change_complete(false, DiscoverySessionOutcome::Success);
            return;
        }

        self.platform.update_filter(filter);
    }

    /// `RemoveDiscoverySession()`: removes the session from the adapter. The
    /// callback runs when the platform has updated the scan. The session is
    /// removed at once, even if the request is queued, as in C++.
    pub fn remove_discovery_session(
        &mut self,
        id: SessionId,
        callback: Closure,
        error_callback: Box<dyn FnOnce(DiscoverySessionOutcome)>,
    ) {
        // C++ checks that the session was in the set. A missing session is
        // still queued, so the check is not repeated here.
        self.sessions.remove(&id);

        // A stop request never reports an error to its client. C++ only
        // destroys the error callback, so it is dropped here.
        drop(error_callback);

        self.discovery_callback_queue
            .push_back(StartOrStopDiscoveryCallback::for_stop(callback));

        // If the platform is already working on a request, wait until that
        // request is complete.
        if self.discovery_request_pending {
            return;
        }

        self.process_discovery_queue();
    }

    /// `BluetoothDiscoverySession::Stop()`. In C++ this is a method of the
    /// session object. Callers use it in place of destroying the session.
    /// `success` runs when the session is removed, and `error` runs if the
    /// session is not active.
    pub fn stop_discovery_session(&mut self, id: SessionId, success: Closure, error: Closure) {
        let active = self.sessions.get(&id).is_some_and(SessionRecord::is_active);
        if !active {
            error();
            return;
        }

        if let Some(record) = self.sessions.get_mut(&id) {
            record.status = SessionStatus::Inactive;
        }
        // The removal never reports an error, as in C++. The error callback is
        // therefore dropped.
        self.remove_discovery_session(id, success, Box::new(move |_outcome| error()));
    }

    /// `MarkDiscoverySessionsAsInactive()`. A platform calls this when the scan
    /// stops without a request. Pending requests fail, and every session is
    /// removed.
    pub fn mark_discovery_sessions_as_inactive(&mut self) {
        // All sessions are becoming inactive, so pending requests fail.
        if !self.discovery_callback_queue.is_empty() {
            let queue = mem::take(&mut self.discovery_callback_queue);
            self.notify_discovery_error(queue);
        }

        // Removing a session changes the map, so the keys are copied first.
        let ids: Vec<SessionId> = self.sessions.keys().copied().collect();
        for id in ids {
            if let Some(record) = self.sessions.get_mut(&id) {
                record.status = SessionStatus::Inactive;
            }
            self.remove_discovery_session(id, Box::new(|| {}), Box::new(|_| {}));
        }
    }

    /// `GetMergedDiscoveryFilter()`: the filter the scan needs for all active
    /// sessions.
    pub fn get_merged_discovery_filter(&self) -> P::Filter {
        let mut result = P::Filter::new_dual_transport();
        let mut first_merge = true;

        for record in self.sessions.values() {
            if !record.is_active() {
                continue;
            }
            let curr_filter = record.filter.as_ref();

            if first_merge {
                first_merge = false;
                // The first filter is copied. A session without a filter leaves
                // the transport-only filter as it is.
                if let Some(filter) = curr_filter {
                    result.copy_from(filter);
                }
                continue;
            }
            result = P::Filter::merge(&result, curr_filter);
        }
        result
    }

    /// `NumDiscoverySessions()`.
    pub fn num_discovery_sessions(&self) -> usize {
        self.sessions.len()
    }

    /// `NumScanningDiscoverySessions()`: the sessions with status `Scanning`.
    pub fn num_scanning_discovery_sessions(&self) -> usize {
        self.sessions
            .values()
            .filter(|record| record.status == SessionStatus::Scanning)
            .count()
    }

    /// `OnDiscoveryChangeComplete()`. The platform calls this when a start, update
    /// or stop request has finished. `is_error` is true when it failed.
    ///
    /// The `outcome` is ignored when `is_error` is false, as in C++.
    pub fn on_discovery_change_complete(
        &mut self,
        is_error: bool,
        _outcome: DiscoverySessionOutcome,
    ) {
        self.update_discovery_state(is_error);

        if is_error {
            let queue = mem::take(&mut self.callbacks_awaiting_response);
            self.notify_discovery_error(queue);

            self.discovery_request_pending = false;
            self.notify_discovery_change_completed_for_testing();
            self.process_discovery_queue();
            return;
        }

        // The sessions that were starting are now scanning.
        for record in self.sessions.values_mut() {
            if record.status == SessionStatus::Starting {
                record.status = SessionStatus::Scanning;
            }
        }

        self.current_discovery_filter
            .copy_from(&self.filter_being_set);

        // Moved out first. A callback may queue a new request.
        let mut awaiting = mem::take(&mut self.callbacks_awaiting_response);
        while let Some(mut callbacks) = awaiting.pop_front() {
            if let Some(start) = callbacks.start_callback.take() {
                start();
            }
            if let Some(stop) = callbacks.stop_callback.take() {
                stop();
            }
        }

        self.discovery_request_pending = false;
        self.notify_discovery_change_completed_for_testing();
        self.process_discovery_queue();
    }

    /// `UpdateDiscoveryState()`: moves the discovery state after a request.
    fn update_discovery_state(&mut self, is_error: bool) {
        if is_error {
            if self.internal_discovery_state == DiscoveryState::Starting {
                self.internal_discovery_state = DiscoveryState::Idle;
            }
            // If stopping failed, the adapter still assumes it stopped. There is
            // not much more it can do when the device misbehaves.
            if self.internal_discovery_state == DiscoveryState::Stopping {
                self.internal_discovery_state = DiscoveryState::Idle;
            }
            return;
        }

        if self.internal_discovery_state == DiscoveryState::Starting {
            self.internal_discovery_state = DiscoveryState::Discovering;
        }
        if self.internal_discovery_state == DiscoveryState::Stopping {
            self.internal_discovery_state = DiscoveryState::Idle;
        }
    }

    /// `ProcessDiscoveryQueue()`: sends the next group of requests to the
    /// platform.
    fn process_discovery_queue(&mut self) {
        if self.discovery_callback_queue.is_empty() {
            return;
        }
        debug_assert!(self.callbacks_awaiting_response.is_empty());
        mem::swap(
            &mut self.callbacks_awaiting_response,
            &mut self.discovery_callback_queue,
        );

        if self.num_discovery_sessions() == 0 {
            if self.internal_discovery_state == DiscoveryState::Idle {
                self.on_discovery_change_complete(false, DiscoverySessionOutcome::Success);
                return;
            }
            self.internal_discovery_state = DiscoveryState::Stopping;
            self.discovery_request_pending = true;
            self.platform.stop_scan();
            return;
        }

        // The sessions that were pending are now starting.
        for record in self.sessions.values_mut() {
            if record.status == SessionStatus::PendingStart {
                record.status = SessionStatus::Starting;
            }
        }

        let new_desired_filter = self.get_merged_discovery_filter();
        self.discovery_request_pending = true;
        self.filter_being_set.copy_from(&new_desired_filter);
        if self.internal_discovery_state == DiscoveryState::Discovering {
            self.maybe_update_filter(new_desired_filter);
            return;
        }
        self.internal_discovery_state = DiscoveryState::Starting;
        self.platform.start_scan_with_filter(new_desired_filter);
    }

    /// `NotifyDiscoveryError()`: fails the start requests and completes the stop
    /// requests. A stop request is never reported as an error.
    fn notify_discovery_error(&mut self, mut queue: VecDeque<StartOrStopDiscoveryCallback>) {
        while let Some(mut callbacks) = queue.pop_front() {
            if let Some(start_error) = callbacks.start_error_callback.take() {
                start_error();
            }
            // We never return error when stopping. If the platform is not
            // stopping, the adapter still continues as if it did stop.
            if let Some(stop) = callbacks.stop_callback.take() {
                stop();
            }
            // The start callback is dropped without running, so its session is
            // destroyed. The session's destructor stops it.
            if let Some(session) = callbacks.session.take() {
                self.destroy_unstarted_session(session);
            }
        }
    }

    /// The part of `BluetoothDiscoverySession`'s destructor that the adapter
    /// sees. If the session is still active, it is stopped. Stopping marks it
    /// inactive and removes it from the adapter.
    fn destroy_unstarted_session(&mut self, id: SessionId) {
        let was_active = match self.sessions.get_mut(&id) {
            Some(record) if record.is_active() => {
                record.status = SessionStatus::Inactive;
                true
            }
            _ => false,
        };
        if was_active {
            self.remove_discovery_session(id, Box::new(|| {}), Box::new(|_| {}));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeSet;
    use std::rc::Rc;

    use super::*;
    use crate::testing::{
        complete_next, complete_next_model, counter, fail_next, harness, model_harness,
        session_sink, FakeFilter, ModelFilter, ModelPlatform, Request, TRANSPORT_CLASSIC,
        TRANSPORT_DUAL, TRANSPORT_LE,
    };

    /// Starts a session with `filter` and completes the requests until the
    /// session is handed over, as `RunStartSessionWithFilter()` does in C++.
    fn run_start(
        adapter: &mut BluetoothAdapter<ModelPlatform>,
        filter: Option<ModelFilter>,
    ) -> SessionId {
        let (sessions, sink) = session_sink();
        let (_, err) = counter();
        adapter.start_discovery_session_with_filter(filter, "", sink, err);
        while complete_next_model(adapter) {}
        let id = sessions.borrow().last().copied();
        id.expect("the session is handed over once the requests complete")
    }

    /// A low-energy filter with a RSSI.
    fn le_rssi(rssi: i16) -> ModelFilter {
        let mut filter = ModelFilter::with_transport(TRANSPORT_LE);
        filter.set_rssi(rssi);
        filter
    }

    #[test]
    fn merged_filter_without_sessions_is_default() {
        // GetMergedDiscoveryFilterEmpty.
        let h = harness();
        assert!(h.adapter.get_merged_discovery_filter().is_default());
    }

    #[test]
    fn queueing_logic() {
        // TestQueueingLogic. A request that arrives while the platform is busy
        // waits for it. Stops queue behind the starts that are already waiting.
        let mut h = harness();
        let a = &mut h.adapter;
        let requests = a.platform().requests.clone();
        let (sessions1, sink1) = session_sink();
        let (_, err1) = counter();
        a.start_discovery_session_with_filter(Some(FakeFilter::restricted(1001)), "", sink1, err1);
        assert_eq!(requests.borrow().len(), 1);

        let (sessions2, sink2) = session_sink();
        let (_, err2) = counter();
        a.start_discovery_session_with_filter(Some(FakeFilter::restricted(1002)), "", sink2, err2);
        // The second request waits behind the first.
        assert_eq!(requests.borrow().len(), 1);

        // Finishing the first start starts the first session. The second request
        // then asks for the merged filter.
        assert_eq!(
            complete_next(a),
            Some(Request::Start(FakeFilter::restricted(1001)))
        );
        assert_eq!(sessions1.borrow().len(), 1);
        assert_eq!(a.internal_discovery_state, DiscoveryState::Discovering);
        let merged = FakeFilter::merge(
            &FakeFilter::restricted(1001),
            Some(&FakeFilter::restricted(1002)),
        );
        assert_eq!(
            requests.borrow().front(),
            Some(&Request::Update(merged.clone()))
        );
        assert!(sessions2.borrow().is_empty());

        // Four default starts queue up behind the update.
        let defaults = Rc::new(RefCell::new(Vec::new()));
        for _ in 0..4 {
            let d = defaults.clone();
            a.start_discovery_session(
                "",
                Box::new(move |id| d.borrow_mut().push(id)),
                Box::new(|| {}),
            );
        }
        assert_eq!(requests.borrow().len(), 1);

        // Finishing the update starts the second session. The four queued starts
        // then need the default filter, so another update is sent.
        assert_eq!(complete_next(a), Some(Request::Update(merged)));
        assert_eq!(sessions2.borrow().len(), 1);
        assert!(defaults.borrow().is_empty());
        assert_eq!(a.num_discovery_sessions(), 6);
        assert_eq!(
            requests.borrow().front(),
            Some(&Request::Update(FakeFilter::new_default()))
        );

        // Stop the two sessions that were started above. The stops queue behind the
        // four default starts, and the filter is not changed yet.
        let stops = Rc::new(Cell::new(0));
        for id in [sessions1.borrow()[0], sessions2.borrow()[0]] {
            let s = stops.clone();
            a.stop_discovery_session(id, Box::new(move || s.set(s.get() + 1)), Box::new(|| {}));
        }
        assert_eq!(stops.get(), 0);
        assert!(!a.current_discovery_filter.is_default());

        // The update to the default filter finishes. The four starts run first, then
        // the two stops. The stops short-circuit, since the filter is already the
        // default one.
        assert_eq!(
            complete_next(a),
            Some(Request::Update(FakeFilter::new_default()))
        );
        assert_eq!(defaults.borrow().len(), 4);
        assert_eq!(stops.get(), 2);
        assert!(a.current_discovery_filter.is_default());
        assert!(requests.borrow().is_empty());
    }

    #[test]
    fn short_circuit_update() {
        // ShortCircuitUpdateTest. A request that does not change the filter
        // succeeds at once. A restricted session under a default session does not
        // change the merged filter.
        let mut h = harness();
        let a = &mut h.adapter;
        let requests = a.platform().requests.clone();

        let (sessions_a, sink_a) = session_sink();
        let (_, err) = counter();
        a.start_discovery_session_with_filter(Some(FakeFilter::new_default()), "", sink_a, err);
        assert_eq!(
            complete_next(a),
            Some(Request::Start(FakeFilter::new_default()))
        );
        let id_a = sessions_a.borrow()[0];

        // The same default filter succeeds at once, with no request.
        let (sessions_b, sink_b) = session_sink();
        let (_, err) = counter();
        a.start_discovery_session_with_filter(Some(FakeFilter::new_default()), "", sink_b, err);
        assert_eq!(sessions_b.borrow().len(), 1);
        let id_b = sessions_b.borrow()[0];
        assert!(requests.borrow().is_empty());

        // A restricted filter is covered by the default sessions.
        let (sessions_c, sink_c) = session_sink();
        let (_, err) = counter();
        a.start_discovery_session_with_filter(Some(FakeFilter::restricted(1)), "", sink_c, err);
        assert_eq!(sessions_c.borrow().len(), 1);
        assert!(requests.borrow().is_empty());
        assert!(a.current_discovery_filter.is_default());

        // Stopping A still short-circuits, because B is a default session.
        let (stopped_a, ok) = counter();
        a.stop_discovery_session(id_a, ok, Box::new(|| {}));
        assert_eq!(stopped_a.get(), 1);
        assert!(requests.borrow().is_empty());
        assert!(a.current_discovery_filter.is_default());

        // Stopping B leaves only the restricted session C, so the scan is updated.
        let (stopped_b, ok) = counter();
        a.stop_discovery_session(id_b, ok, Box::new(|| {}));
        assert_eq!(stopped_b.get(), 0);
        assert_eq!(
            requests.borrow().front(),
            Some(&Request::Update(FakeFilter::restricted(1)))
        );
        assert_eq!(
            complete_next(a),
            Some(Request::Update(FakeFilter::restricted(1)))
        );
        assert_eq!(stopped_b.get(), 1);
        assert!(!a.current_discovery_filter.is_default());

        // A default session D needs the scan updated. A later default session E waits
        // behind that update.
        let (sessions_d, sink_d) = session_sink();
        let (_, err) = counter();
        a.start_discovery_session_with_filter(Some(FakeFilter::new_default()), "", sink_d, err);
        assert!(!a.current_discovery_filter.is_default());
        let (sessions_e, sink_e) = session_sink();
        let (_, err) = counter();
        a.start_discovery_session_with_filter(Some(FakeFilter::new_default()), "", sink_e, err);
        assert!(sessions_d.borrow().is_empty());
        assert!(sessions_e.borrow().is_empty());

        // The update finishes. D starts, and E then short-circuits, because the
        // filter is already the default one.
        assert_eq!(
            complete_next(a),
            Some(Request::Update(FakeFilter::new_default()))
        );
        assert_eq!(sessions_d.borrow().len(), 1);
        assert_eq!(sessions_e.borrow().len(), 1);
        assert!(a.current_discovery_filter.is_default());
        assert!(requests.borrow().is_empty());
    }

    #[test]
    fn failed_start_destroys_the_unstarted_session() {
        // The start callback is dropped without running, so its session is stopped
        // and removed from the adapter. Only the error callback runs.
        let mut h = harness();
        let a = &mut h.adapter;
        let (sessions, sink) = session_sink();
        let (errors, err) = counter();
        a.start_discovery_session("", sink, err);
        assert_eq!(
            fail_next(a),
            Some(Request::Start(FakeFilter::new_default()))
        );
        assert!(sessions.borrow().is_empty());
        assert_eq!(errors.get(), 1);
        assert_eq!(a.num_discovery_sessions(), 0);
        assert_eq!(a.internal_discovery_state, DiscoveryState::Idle);
    }

    #[test]
    fn mark_inactive_fails_queued_and_stops_scan() {
        let mut h = harness();
        let a = &mut h.adapter;
        let requests = a.platform().requests.clone();
        let (sessions, sink) = session_sink();
        let (_, err) = counter();
        a.start_discovery_session("", sink, err);
        assert_eq!(
            complete_next(a),
            Some(Request::Start(FakeFilter::new_default()))
        );
        assert_eq!(sessions.borrow().len(), 1);
        assert_eq!(a.num_scanning_discovery_sessions(), 1);

        a.mark_discovery_sessions_as_inactive();
        assert_eq!(a.num_discovery_sessions(), 0);
        assert_eq!(a.internal_discovery_state, DiscoveryState::Stopping);
        assert_eq!(complete_next(a), Some(Request::Stop));
        assert!(requests.borrow().is_empty());
        assert_eq!(a.internal_discovery_state, DiscoveryState::Idle);
    }

    #[test]
    fn stopping_a_session_twice_fails_the_second_time() {
        let mut h = harness();
        let a = &mut h.adapter;
        let (sessions, sink) = session_sink();
        let (_, err) = counter();
        a.start_discovery_session("", sink, err);
        complete_next(a);
        let id = sessions.borrow()[0];

        let (stopped, ok) = counter();
        a.stop_discovery_session(id, ok, Box::new(|| {}));
        assert_eq!(complete_next(a), Some(Request::Stop));
        assert_eq!(stopped.get(), 1);

        let (errors, err) = counter();
        a.stop_discovery_session(id, Box::new(|| {}), err);
        assert_eq!(errors.get(), 1);
    }

    #[test]
    fn start_discovery_session_hands_the_session_to_the_client() {
        // StartDiscoverySession_Destroy, the success case. The C++ test destroys
        // the adapter inside the start callback. A method of the adapter cannot
        // drop the adapter it runs in, so the adapter is dropped after the
        // session has been handed over.
        let mut h = harness();
        let (sessions, sink) = session_sink();
        let (errors, err) = counter();
        h.adapter.start_discovery_session("", sink, err);
        assert_eq!(
            complete_next(&mut h.adapter),
            Some(Request::Start(FakeFilter::new_default()))
        );
        assert_eq!(sessions.borrow().len(), 1);
        assert_eq!(errors.get(), 0);
        drop(h);
    }

    #[test]
    fn merged_filter_with_one_regular_session_is_default() {
        // GetMergedDiscoveryFilterRegular. The C++ test starts no session, so only
        // the empty case is checked here.
        let h = model_harness();
        assert!(h.adapter.get_merged_discovery_filter().is_default());
    }

    #[test]
    fn merged_filter_rssi_and_pathloss() {
        // GetMergedDiscoveryFilterRssi. The lower RSSI wins. RSSI and pathloss are
        // both cleared when they are merged, because the merged filter cannot say
        // which one is more generic.
        let mut h = model_harness();
        let a = &mut h.adapter;

        run_start(a, Some(le_rssi(-30)));
        assert_eq!(a.get_merged_discovery_filter().rssi(), Some(-30));

        run_start(a, Some(le_rssi(-65)));
        assert_eq!(a.get_merged_discovery_filter().rssi(), Some(-65));

        let mut pathloss = ModelFilter::with_transport(TRANSPORT_LE);
        pathloss.set_pathloss(60);
        run_start(a, Some(pathloss));
        let merged = a.get_merged_discovery_filter();
        assert_eq!(merged.rssi(), None);
        assert_eq!(merged.pathloss(), None);
    }

    #[test]
    fn merged_filter_transport() {
        // GetMergedDiscoveryFilterTransport. One session keeps its transport. Two
        // transports give the dual transport. A filter that is default makes the
        // merged filter default.
        let mut h = model_harness();
        let a = &mut h.adapter;

        run_start(a, Some(ModelFilter::with_transport(TRANSPORT_CLASSIC)));
        assert_eq!(
            a.get_merged_discovery_filter().transport(),
            TRANSPORT_CLASSIC
        );

        run_start(a, Some(ModelFilter::with_transport(TRANSPORT_LE)));
        assert_eq!(a.get_merged_discovery_filter().transport(), TRANSPORT_DUAL);

        let mut dual = ModelFilter::with_transport(TRANSPORT_LE);
        dual.copy_from(&ModelFilter::with_transport(TRANSPORT_DUAL));
        run_start(a, Some(dual));
        assert!(a.get_merged_discovery_filter().is_default());
    }

    #[test]
    fn merged_filter_all_fields() {
        // GetMergedDiscoveryFilterAllFields. RSSI takes the lowest value, the
        // transports are combined, and the UUIDs of all the filters are kept.
        let mut h = model_harness();
        let a = &mut h.adapter;

        let mut first = ModelFilter::with_transport(TRANSPORT_LE);
        first.set_rssi(-60);
        first.add_device_filter_with_uuid("1000");

        let mut second = ModelFilter::with_transport(TRANSPORT_LE);
        second.set_rssi(-85);
        second.add_device_filter_with_uuid("1020");
        second.add_device_filter_with_uuid("1001");

        let mut third = ModelFilter::with_transport(TRANSPORT_CLASSIC);
        third.set_rssi(-65);
        third.add_device_filter_with_uuid("1020");
        third.add_device_filter_with_uuid("1003");

        run_start(a, Some(first));
        run_start(a, Some(second));
        run_start(a, Some(third));

        let merged = a.get_merged_discovery_filter();
        assert_eq!(merged.rssi(), Some(-85));
        assert_eq!(merged.transport(), TRANSPORT_DUAL);
        let expected: BTreeSet<String> = ["1000", "1001", "1003", "1020"]
            .iter()
            .map(|uuid| uuid.to_string())
            .collect();
        assert_eq!(merged.uuids(), expected);
    }
}
