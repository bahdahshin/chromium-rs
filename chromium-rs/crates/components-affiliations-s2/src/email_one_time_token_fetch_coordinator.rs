// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/one_time_tokens/core/browser/email_one_time_token_fetch_coordinator.h`
//! and `.cc`.
//!
//! The C++ class calls `base::TimeTicks::Now()` and the `UmaHistogram*`
//! functions directly. Here the time comes from a [`Clock`], and the samples go
//! to a [`Histograms`] that the caller passes in. The delegate is a reference
//! whose methods take `&self`, so the delegate may call back into the
//! coordinator: the state is not borrowed while the delegate runs.

use std::cell::{Cell, RefCell};
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::strings::base64url_encode;
use chromium_base::time::{Clock, TimeTicks};
use components_user_education_s2::log_ott;
use components_user_education_s2::one_time_token_backend_notification::{
    EncryptedMessageReference, OneTimeTokenBackendNotification,
};
use components_user_education_s2::one_time_token_log_sink::OneTimeTokenLogSink;

/// `EmailOneTimeTokenFetchCoordinator::kMaxConcurrentRequests`.
pub const MAX_CONCURRENT_REQUESTS: usize = 3;

/// The histogram of the size of the queue (`UmaHistogramCounts100`).
pub const QUEUE_SIZE_HISTOGRAM: &str = "OneTimeTokens.Backend.Gmail.QueueSize";

/// The histogram of the time that a notification waits in the queue
/// (`UmaHistogramTimes`).
pub const QUEUE_LATENCY_HISTOGRAM: &str = "OneTimeTokens.Backend.Gmail.QueueLatency";

/// `EmailOneTimeTokenFetchCoordinator::Delegate`, implemented by
/// `GmailOtpBackendImpl`.
pub trait Delegate {
    /// Called when the coordinator authorizes a network request to be sent.
    fn on_can_send_network_request(
        &self,
        notification: &OneTimeTokenBackendNotification,
        trigger_time: TimeTicks,
    );

    /// Returns the active log sink.
    fn get_log_sink(&self) -> Option<&OneTimeTokenLogSink>;
}

/// `EncodeMessageReference`: the reference in base64url with padding.
fn encode_message_reference(reference: &EncryptedMessageReference) -> String {
    base64url_encode(reference.0.as_bytes(), true)
}

/// `QueuedNotification`.
struct QueuedNotification {
    notification: OneTimeTokenBackendNotification,
    entry_time: TimeTicks,
}

/// `one_time_tokens::EmailOneTimeTokenFetchCoordinator`: limits the number of
/// network requests for the notifications of email tokens, and queues the
/// others.
pub struct EmailOneTimeTokenFetchCoordinator<'a> {
    delegate: &'a dyn Delegate,
    clock: Rc<dyn Clock>,
    histograms: Histograms,
    /// Notifications waiting to be processed when the number of active requests
    /// is below [`MAX_CONCURRENT_REQUESTS`].
    pending_queue: RefCell<VecDeque<QueuedNotification>>,
    /// The notifications that undergo a network fetch, keyed by their
    /// encrypted message reference.
    active_requests: RefCell<BTreeMap<EncryptedMessageReference, OneTimeTokenBackendNotification>>,
    /// Set to true while `process_queue` runs, to prevent re-entrancy.
    is_processing_queue: Cell<bool>,
}

impl<'a> EmailOneTimeTokenFetchCoordinator<'a> {
    /// `EmailOneTimeTokenFetchCoordinator(delegate)`.
    pub fn new(delegate: &'a dyn Delegate, clock: Rc<dyn Clock>, histograms: Histograms) -> Self {
        Self {
            delegate,
            clock,
            histograms,
            pending_queue: RefCell::new(VecDeque::new()),
            active_requests: RefCell::new(BTreeMap::new()),
            is_processing_queue: Cell::new(false),
        }
    }

    /// `SignalNetworkRequestNeeded(notification)`: queues the notification,
    /// unless it is already active or pending.
    pub fn signal_network_request_needed(&self, notification: &OneTimeTokenBackendNotification) {
        let reference = &notification.encrypted_message_reference;
        // Check if the notification is already tracked, in the active requests
        // or in the pending queue.
        if self.active_requests.borrow().contains_key(reference) {
            log_ott!(
                self.delegate.get_log_sink(),
                "Coordinator ignoring notification: Duplicate notification received for an active request: ",
                encode_message_reference(reference)
            );
            return;
        }
        let is_pending = self
            .pending_queue
            .borrow()
            .iter()
            .any(|pending| pending.notification.encrypted_message_reference == *reference);
        if is_pending {
            log_ott!(
                self.delegate.get_log_sink(),
                "Coordinator ignoring notification: Duplicate notification received for a pending request: ",
                encode_message_reference(reference)
            );
            return;
        }

        let queue_size = {
            let mut pending_queue = self.pending_queue.borrow_mut();
            pending_queue.push_back(QueuedNotification {
                notification: notification.clone(),
                entry_time: self.clock.now_ticks(),
            });
            pending_queue.len()
        };
        log_ott!(
            self.delegate.get_log_sink(),
            "Notification queued in coordinator. Current queue size: ",
            queue_size,
            ", message_reference: ",
            encode_message_reference(reference)
        );
        self.histograms.record(
            QUEUE_SIZE_HISTOGRAM,
            i64::try_from(queue_size).unwrap_or(i64::MAX),
        );
        self.process_queue();
    }

    /// `InformOfNetworkRequestFinished(notification)`: the request is done, so
    /// the next queued notification may start.
    pub fn inform_of_network_request_finished(
        &self,
        notification: &OneTimeTokenBackendNotification,
    ) {
        self.active_requests
            .borrow_mut()
            .remove(&notification.encrypted_message_reference);
        self.process_queue();
    }

    /// `HasPendingRequests()`: whether there are active or queued requests.
    pub fn has_pending_requests(&self) -> bool {
        !self.active_requests.borrow().is_empty() || !self.pending_queue.borrow().is_empty()
    }

    /// `ProcessQueue()`: starts queued notifications while there are free slots.
    /// The delegate is called with no borrow held, so it may call back.
    fn process_queue(&self) {
        if self.is_processing_queue.get() {
            return;
        }
        self.is_processing_queue.set(true);
        loop {
            if self.active_requests.borrow().len() >= MAX_CONCURRENT_REQUESTS {
                break;
            }
            let Some(queued_item) = self.pending_queue.borrow_mut().pop_front() else {
                break;
            };
            let latency = self.clock.now_ticks() - queued_item.entry_time;
            self.histograms
                .record(QUEUE_LATENCY_HISTOGRAM, latency.in_millis());

            let inserted = {
                let mut active_requests = self.active_requests.borrow_mut();
                match active_requests
                    .entry(queued_item.notification.encrypted_message_reference.clone())
                {
                    Entry::Vacant(entry) => {
                        entry.insert(queued_item.notification.clone());
                        Some(active_requests.len())
                    }
                    Entry::Occupied(_) => None,
                }
            };
            if let Some(active_count) = inserted {
                log_ott!(
                    self.delegate.get_log_sink(),
                    "Coordinator starting network request. Active requests count: ",
                    active_count
                );
                self.delegate
                    .on_can_send_network_request(&queued_item.notification, queued_item.entry_time);
            }
        }
        self.is_processing_queue.set(false);
    }
}
