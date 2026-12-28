// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/timezone/timezone_provider.{h,cc}`.
//!
//! The C++ constructor takes a `SharedURLLoaderFactory`. The `timezone_request`
//! port in `device-fido-s10` has its own loader trait and takes the API key and
//! the task queue too, so the provider takes those. The C++ thread checker is
//! not ported: the provider uses `Rc` and runs on the thread of its queue.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use ash_geolocation_1::geoposition::Geoposition;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Time, TimeDelta};
use device_fido_s10::timezone_request::{
    TimeZoneRequest, TimeZoneResponseCallback, TimeZoneResponseData, UrlLoaderFactory,
};
use url_s2::gurl::GURL;

/// `TimeZoneProvider`: requests the time zone of a position. The provider owns
/// all requests in progress, so dropping it cancels them.
pub struct TimeZoneProvider {
    self_weak: Weak<TimeZoneProvider>,
    queue: TaskQueue,
    api_key: String,
    factory: Rc<dyn UrlLoaderFactory>,
    url: GURL,
    // Requests in progress. Dropping the provider drops them.
    requests: RefCell<Vec<Rc<TimeZoneRequest>>>,
}

impl TimeZoneProvider {
    /// `TimeZoneProvider(scoped_refptr<network::SharedURLLoaderFactory>, const GURL& url)`.
    pub fn new(
        queue: TaskQueue,
        api_key: String,
        factory: Rc<dyn UrlLoaderFactory>,
        url: GURL,
    ) -> Rc<Self> {
        Rc::new_cyclic(|self_weak| Self {
            self_weak: self_weak.clone(),
            queue,
            api_key,
            factory,
            url,
            requests: RefCell::new(Vec::new()),
        })
    }

    /// `RequestTimezone`: starts a new request. See `TimeZoneRequest` for the
    /// meaning of the parameters.
    pub fn request_timezone(
        &self,
        position: Geoposition,
        timestamp: Time,
        timeout: TimeDelta,
        callback: TimeZoneResponseCallback,
    ) {
        let request = Rc::new(TimeZoneRequest::new(
            self.queue.clone(),
            self.api_key.clone(),
            Rc::clone(&self.factory),
            self.url.clone(),
            position,
            timestamp,
            timeout,
        ));
        self.requests.borrow_mut().push(Rc::clone(&request));

        // The provider owns all requests, so the callback refers to it weakly.
        let weak_provider = self.self_weak.clone();
        let weak_request = Rc::downgrade(&request);
        let callback_tmp: TimeZoneResponseCallback = Box::new(
            move |timezone: Box<TimeZoneResponseData>, server_error: bool| {
                if let Some(provider) = weak_provider.upgrade() {
                    provider.on_timezone_response(&weak_request, callback, timezone, server_error);
                }
            },
        );
        request.make_request(callback_tmp);
    }

    /// `OnTimezoneResponse`: removes the request from the requests in progress,
    /// then runs the callback of the caller.
    fn on_timezone_response(
        &self,
        request: &Weak<TimeZoneRequest>,
        callback: TimeZoneResponseCallback,
        timezone: Box<TimeZoneResponseData>,
        server_error: bool,
    ) {
        // The request is removed by swapping it with the last one, as the C++ does.
        let removed = {
            let mut requests = self.requests.borrow_mut();
            let position = requests
                .iter()
                .position(|candidate| std::ptr::addr_eq(Rc::as_ptr(candidate), request.as_ptr()));
            debug_assert!(position.is_some());
            position.map(|index| {
                let last = requests.len() - 1;
                requests.swap(index, last);
                requests.pop()
            })
        };
        // The removed request is dropped after the borrow ends.
        drop(removed);
        callback(timezone, server_error);
    }
}
