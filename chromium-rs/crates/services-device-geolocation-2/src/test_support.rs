// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test doubles for the tests in this crate. They are ported from the C++
//! test helpers that are outside this slice: `TestURLLoaderFactory`,
//! `MockWifiDataProvider` and `FakePositionCache`.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::time::TimeDelta;

use crate::env::Env;
use crate::network_location_provider::{WifiDataHandle, WifiDataHandleFactory};
use crate::network_location_request::{
    LocationTransport, OutgoingRequest, TransferGuard, TransportCompletion, TransportResponse,
    NET_OK,
};
use crate::position_cache::PositionCache;
use crate::types::{Geoposition, GeopositionResult, PositionCacheDiagnostics};
use crate::wifi_data::WifiData;
use crate::wifi_data_provider::{WifiDataCallbacks, WifiDataUpdateCallback};

/// The URL that `FormRequestURL` gives for `api_key`.
pub(crate) fn expected_url(api_key: &str) -> String {
    if api_key.is_empty() {
        "https://www.googleapis.com/geolocation/v1/geolocate".to_owned()
    } else {
        format!("https://www.googleapis.com/geolocation/v1/geolocate?key={api_key}")
    }
}

/// Runs tasks until none are left. This is `FastForwardUntilNoTasksRemain`.
pub(crate) fn run_until_no_tasks(env: &Env) {
    while env.tasks.pending_count() > 0 {
        env.tasks.fast_forward_by(TimeDelta::from_days(365));
    }
}

struct Pending {
    id: u64,
    request: OutgoingRequest,
    done: TransportCompletion,
}

/// A transport that holds requests until the test answers them. Dropping a
/// request's guard removes it, so `num_pending` counts live requests only.
#[derive(Default)]
pub(crate) struct FakeTransport {
    pending: Rc<RefCell<Vec<Pending>>>,
    next_id: Cell<u64>,
}

struct Guard {
    id: u64,
    pending: Weak<RefCell<Vec<Pending>>>,
}

impl Drop for Guard {
    fn drop(&mut self) {
        if let Some(pending) = self.pending.upgrade() {
            // Dropped after the borrow ends, since dropping a request can
            // drop the closure that holds state.
            let removed = {
                let mut pending = pending.borrow_mut();
                let index = pending.iter().position(|p| p.id == self.id);
                index.map(|index| pending.remove(index))
            };
            drop(removed);
        }
    }
}

impl LocationTransport for FakeTransport {
    fn post(&self, request: OutgoingRequest, done: TransportCompletion) -> TransferGuard {
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        self.pending
            .borrow_mut()
            .push(Pending { id, request, done });
        Box::new(Guard {
            id,
            pending: Rc::downgrade(&self.pending),
        })
    }
}

impl FakeTransport {
    pub(crate) fn num_pending(&self) -> usize {
        self.pending.borrow().len()
    }

    /// The most recent request that is still pending.
    pub(crate) fn last_request(&self) -> Option<OutgoingRequest> {
        self.pending.borrow().last().map(|p| p.request.clone())
    }

    /// Answers the most recent pending request.
    pub(crate) fn respond(&self, body: Option<&str>, response_code: i32) {
        let Some(pending) = self.pending.borrow_mut().pop() else {
            return;
        };
        let response = TransportResponse {
            net_error: NET_OK,
            net_error_name: String::new(),
            response_code,
            final_url: pending.request.url.clone(),
            body: body.map(str::to_owned),
        };
        // The borrow is released before the completion runs, since the
        // completion may post another request.
        (pending.done)(response);
    }

    /// Fails the most recent pending request with a network error.
    pub(crate) fn respond_network_error(&self, net_error: i32, name: &str) {
        let Some(pending) = self.pending.borrow_mut().pop() else {
            return;
        };
        let response = TransportResponse {
            net_error,
            net_error_name: name.to_owned(),
            response_code: 0,
            final_url: pending.request.url.clone(),
            body: None,
        };
        (pending.done)(response);
    }
}

/// `MockWifiDataProvider`. Holds the data, and notifies the registered
/// callbacks when the data changes significantly.
#[derive(Clone)]
pub(crate) struct MockWifiDataProvider {
    state: Rc<RefCell<MockState>>,
}

struct MockState {
    data: WifiData,
    got_data: bool,
    callbacks: WifiDataCallbacks,
}

impl MockWifiDataProvider {
    pub(crate) fn new(env: &Env) -> Self {
        Self {
            state: Rc::new(RefCell::new(MockState {
                data: WifiData::default(),
                got_data: true,
                callbacks: WifiDataCallbacks::new(env),
            })),
        }
    }

    /// Gives the factory that the providers use to get a handle.
    pub(crate) fn factory(&self) -> WifiDataHandleFactory {
        let state = self.state.clone();
        Rc::new(move |callback: WifiDataUpdateCallback| {
            let callbacks = state.borrow().callbacks.clone();
            callbacks.add_callback(&callback);
            Box::new(MockHandle {
                state: state.clone(),
                callbacks,
                callback,
            }) as Box<dyn WifiDataHandle>
        })
    }

    pub(crate) fn set_got_data(&self, got_data: bool) {
        self.state.borrow_mut().got_data = got_data;
    }

    /// `SetData`. Callbacks run in a posted task, and only if the data differs
    /// significantly.
    pub(crate) fn set_data(&self, new_data: WifiData) {
        let (differs, callbacks) = {
            let mut state = self.state.borrow_mut();
            state.got_data = true;
            let differs = state.data.differs_significantly(&new_data);
            state.data = new_data;
            (differs, state.callbacks.clone())
        };
        if differs {
            callbacks.run_callbacks();
        }
    }
}

struct MockHandle {
    state: Rc<RefCell<MockState>>,
    callbacks: WifiDataCallbacks,
    callback: WifiDataUpdateCallback,
}

impl Drop for MockHandle {
    fn drop(&mut self) {
        self.callbacks.remove_callback(&self.callback);
    }
}

impl WifiDataHandle for MockHandle {
    fn get_data(&mut self, data: &mut WifiData) -> bool {
        let state = self.state.borrow();
        *data = state.data.clone();
        state.got_data
    }

    fn delayed_by_policy(&mut self) -> bool {
        false
    }
}

/// `FakePositionCache`. Keeps every entry in a list, with no size limit and no
/// eviction. A lookup matches on the set of MAC addresses.
#[derive(Default)]
pub(crate) struct FakePositionCache {
    data: RefCell<Vec<(WifiData, Geoposition)>>,
    last_used: RefCell<Option<GeopositionResult>>,
}

fn same_mac_set(a: &WifiData, b: &WifiData) -> bool {
    a.access_points()
        .map(|ap| ap.mac_address.as_str())
        .eq(b.access_points().map(|ap| ap.mac_address.as_str()))
}

impl PositionCache for FakePositionCache {
    fn cache_position(&self, wifi_data: &WifiData, position: &Geoposition) {
        self.data
            .borrow_mut()
            .push((wifi_data.clone(), position.clone()));
    }

    fn find_position(&self, wifi_data: &WifiData) -> Option<Geoposition> {
        self.data
            .borrow()
            .iter()
            .find(|(candidate, _)| same_mac_set(wifi_data, candidate))
            .map(|(_, position)| position.clone())
    }

    fn position_cache_size(&self) -> usize {
        self.data.borrow().len()
    }

    fn last_used_network_position(&self) -> Option<GeopositionResult> {
        self.last_used.borrow().clone()
    }

    fn set_last_used_network_position(&self, result: &GeopositionResult) {
        *self.last_used.borrow_mut() = Some(result.clone());
    }

    fn fill_diagnostics(&self, _diagnostics: &mut PositionCacheDiagnostics) {}
}
