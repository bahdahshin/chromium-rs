// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Queues the requests that update the device data on the Nearby server
//! (`NearbyShareDeviceDataUpdater`).
//!
//! The C++ class calls the virtual `HandleNextRequest()` when a request can
//! start. Here the caller does that: `update_device_data` and `end_attempt`
//! return `true` when the caller must start the next request, which it reads
//! with `current_request`, and it reports the result with `finish_attempt`.
//! The protocol buffer types are not in the tree, so they are parameters.

use std::collections::VecDeque;

/// The protocol buffer types of the requests.
pub trait DeviceDataTypes {
    type Contact;
    type PublicCertificate;
    type UpdateDeviceResponse;
}

/// Invoked with the response, or `None` when the request failed.
pub type ResultCallback<P> = Box<dyn FnOnce(Option<&<P as DeviceDataTypes>::UpdateDeviceResponse>)>;

/// One queued request.
pub struct Request<P: DeviceDataTypes> {
    pub contacts: Option<Vec<P::Contact>>,
    pub certificates: Option<Vec<P::PublicCertificate>>,
    pub callback: ResultCallback<P>,
}

/// The data of the request that is in progress.
pub struct CurrentRequest<'a, P: DeviceDataTypes> {
    pub device_id: &'a str,
    pub contacts: Option<&'a [P::Contact]>,
    pub certificates: Option<&'a [P::PublicCertificate]>,
}

/// Queue of the requests. At most one request is in progress at a time.
pub struct NearbyShareDeviceDataUpdater<P: DeviceDataTypes> {
    device_id: String,
    is_request_in_progress: bool,
    pending_requests: VecDeque<Request<P>>,
}

impl<P: DeviceDataTypes> NearbyShareDeviceDataUpdater<P> {
    /// `device_id` is the ID that the Nearby server uses to tell the devices of
    /// one account apart.
    pub fn new(device_id: &str) -> Self {
        Self {
            device_id: device_id.to_owned(),
            is_request_in_progress: false,
            pending_requests: VecDeque::new(),
        }
    }

    /// Queues an UpdateDevice request. Returns `true` when the request started
    /// now: the caller must then start it with `current_request`.
    pub fn update_device_data(
        &mut self,
        contacts: Option<Vec<P::Contact>>,
        certificates: Option<Vec<P::PublicCertificate>>,
        callback: ResultCallback<P>,
    ) -> bool {
        self.pending_requests.push_back(Request {
            contacts,
            certificates,
            callback,
        });
        self.process_request_queue()
    }

    /// Starts the next request when none is in progress and the queue is not
    /// empty (`ProcessRequestQueue`). Returns `true` when it started one.
    fn process_request_queue(&mut self) -> bool {
        if self.is_request_in_progress || self.pending_requests.is_empty() {
            return false;
        }
        self.is_request_in_progress = true;
        true
    }

    /// The request that is in progress, for the caller that starts it.
    pub fn current_request(&self) -> Option<CurrentRequest<'_, P>> {
        if !self.is_request_in_progress {
            return None;
        }
        self.pending_requests.front().map(|request| CurrentRequest {
            device_id: &self.device_id,
            contacts: request.contacts.as_deref(),
            certificates: request.certificates.as_deref(),
        })
    }

    /// `FinishAttempt`, first half: removes the request in progress and gives
    /// its callback. The caller runs the callback with the response, and then
    /// calls `end_attempt`. The request stays in progress until then, so a
    /// request that the callback queues waits for it.
    ///
    /// # Panics
    ///
    /// Panics when no request is in progress (`CHECK`).
    pub fn finish_attempt(&mut self) -> ResultCallback<P> {
        assert!(self.is_request_in_progress, "no request is in progress");
        let request = self
            .pending_requests
            .pop_front()
            .expect("the request in progress is queued");
        request.callback
    }

    /// `FinishAttempt`, second half: ends the attempt and starts the next
    /// request. Returns `true` when the caller must start it.
    pub fn end_attempt(&mut self) -> bool {
        self.is_request_in_progress = false;
        self.process_request_queue()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    struct Types;

    impl DeviceDataTypes for Types {
        type Contact = String;
        type PublicCertificate = u8;
        type UpdateDeviceResponse = u32;
    }

    type Log = Rc<RefCell<Vec<String>>>;

    fn callback(log: &Log, name: &'static str) -> ResultCallback<Types> {
        let log = Rc::clone(log);
        Box::new(move |response| {
            log.borrow_mut().push(format!("{name} {response:?}"));
        })
    }

    /// Runs the attempt that `update_device_data` or `end_attempt` started.
    fn complete(updater: &mut NearbyShareDeviceDataUpdater<Types>, response: Option<u32>) -> bool {
        let finish = updater.finish_attempt();
        finish(response.as_ref());
        updater.end_attempt()
    }

    #[test]
    fn first_request_starts_immediately() {
        let log = Log::default();
        let mut updater = NearbyShareDeviceDataUpdater::<Types>::new("device");
        assert!(updater.current_request().is_none());
        assert!(updater.update_device_data(None, None, callback(&log, "a")));
        let current = updater.current_request().expect("in progress");
        assert_eq!(current.device_id, "device");
        assert!(current.contacts.is_none());
        assert!(current.certificates.is_none());
    }

    #[test]
    fn later_requests_wait_for_the_attempt_in_progress() {
        let log = Log::default();
        let mut updater = NearbyShareDeviceDataUpdater::<Types>::new("device");
        assert!(updater.update_device_data(
            Some(vec!["alice".to_owned()]),
            None,
            callback(&log, "a")
        ));
        assert!(!updater.update_device_data(None, Some(vec![7]), callback(&log, "b")));
        let current = updater.current_request().expect("in progress");
        assert_eq!(current.contacts, Some(&["alice".to_owned()][..]));
    }

    #[test]
    fn finishing_runs_callbacks_in_order_and_starts_the_next() {
        let log = Log::default();
        let mut updater = NearbyShareDeviceDataUpdater::<Types>::new("device");
        assert!(updater.update_device_data(None, None, callback(&log, "a")));
        assert!(!updater.update_device_data(None, None, callback(&log, "b")));
        assert!(complete(&mut updater, Some(5)));
        assert!(!complete(&mut updater, None));
        assert_eq!(
            *log.borrow(),
            vec!["a Some(5)".to_owned(), "b None".to_owned()]
        );
        assert!(updater.current_request().is_none());
    }

    #[test]
    fn request_queued_by_a_callback_waits_until_the_attempt_ends() {
        let log = Log::default();
        let mut updater = NearbyShareDeviceDataUpdater::<Types>::new("device");
        assert!(updater.update_device_data(None, None, callback(&log, "a")));
        let finish = updater.finish_attempt();
        // The request is still in progress, so this one only queues.
        assert!(!updater.update_device_data(None, None, callback(&log, "b")));
        finish(None);
        assert!(updater.end_attempt());
        assert!(updater.current_request().is_some());
    }

    #[test]
    #[should_panic(expected = "no request is in progress")]
    fn finishing_without_a_request_panics() {
        let mut updater = NearbyShareDeviceDataUpdater::<Types>::new("device");
        let _ = updater.finish_attempt();
    }
}
