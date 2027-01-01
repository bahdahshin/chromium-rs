// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/background_fetch/background_fetch_registration_notifier.h`
//! and `.cc`.
//!
//! The notifier keeps the live `BackgroundFetchRegistration` observers of the
//! renderer processes, keyed by the unique id of the registration, and sends
//! them progress updates.
//!
//! `blink::mojom::BackgroundFetchRegistrationObserver` is not in
//! `chromium-mojom`, so it is the trait [`BackgroundFetchRegistrationObserver`]
//! here, with the three methods of the mojom interface.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{PendingRemote, Remote};
use chromium_mojom::third_party::blink::public::mojom::fetch::fetch_api_request::FetchAPIRequest;
use chromium_mojom::third_party::blink::public::mojom::fetch::fetch_api_response::FetchAPIResponse;
use content_browser_s2::background_fetch::types::{
    BackgroundFetchFailureReason, BackgroundFetchRegistrationData, BackgroundFetchResult,
};
use content_public_s5::background_fetch_types::{BackgroundFetchSettledFetch, RequestBodyShare};
use url_s2::gurl::GURL;

/// `blink::mojom::BackgroundFetchRegistrationObserver`, the interface of the
/// renderer side. Calls are made through a Mojo pipe, so they arrive later.
pub trait BackgroundFetchRegistrationObserver {
    /// `OnProgress`.
    fn on_progress(
        &self,
        upload_total: u64,
        uploaded: u64,
        download_total: u64,
        downloaded: u64,
        result: BackgroundFetchResult,
        failure_reason: BackgroundFetchFailureReason,
    );

    /// `OnRecordsUnavailable`.
    fn on_records_unavailable(&self);

    /// `OnRequestCompleted`.
    fn on_request_completed(&self, request: FetchAPIRequest, response: Option<FetchAPIResponse>);
}

/// One observer of a registration. `id` tells the entries of one observer apart,
/// as the C++ compares the observer pointers.
struct Observer {
    id: u64,
    unique_id: Vec<u8>,
    remote: Remote<dyn BackgroundFetchRegistrationObserver>,
}

struct State {
    queue: TaskQueue,
    /// `observers_`: a multimap. Entries of one key keep their insertion order.
    observers: Vec<Observer>,
    /// `observed_urls_`, indexed by the unique id of the registration.
    observed_urls: BTreeMap<Vec<u8>, BTreeSet<GURL>>,
    next_id: u64,
}

/// `BackgroundFetchRegistrationNotifier`.
pub struct BackgroundFetchRegistrationNotifier {
    state: Rc<RefCell<State>>,
}

/// `base::WeakPtr<BackgroundFetchRegistrationNotifier>`, from
/// [`BackgroundFetchRegistrationNotifier::get_weak_ptr`].
#[derive(Clone)]
pub struct WeakBackgroundFetchRegistrationNotifier {
    state: Weak<RefCell<State>>,
}

impl WeakBackgroundFetchRegistrationNotifier {
    /// Returns the notifier while it is alive, else `None`.
    pub fn upgrade(&self) -> Option<BackgroundFetchRegistrationNotifier> {
        self.state
            .upgrade()
            .map(|state| BackgroundFetchRegistrationNotifier { state })
    }
}

impl Default for BackgroundFetchRegistrationNotifier {
    fn default() -> Self {
        Self::new()
    }
}

impl BackgroundFetchRegistrationNotifier {
    /// Creates a notifier with no observers. The copies of the requests and
    /// responses made by the notifier are posted to its own [`TaskQueue`],
    /// see [`Self::task_queue`].
    pub fn new() -> Self {
        BackgroundFetchRegistrationNotifier {
            state: Rc::new(RefCell::new(State {
                queue: TaskQueue::default(),
                observers: Vec::new(),
                observed_urls: BTreeMap::new(),
                next_id: 0,
            })),
        }
    }

    /// The task queue of the notifier. Observer pipes that are bound to this
    /// notifier are made on it, so that the calls arrive in order.
    pub fn task_queue(&self) -> TaskQueue {
        self.state.borrow().queue.clone()
    }

    /// `GetWeakPtr()`.
    pub fn get_weak_ptr(&self) -> WeakBackgroundFetchRegistrationNotifier {
        WeakBackgroundFetchRegistrationNotifier {
            state: Rc::downgrade(&self.state),
        }
    }

    /// `AddObserver`: registers `observer` to be notified when fetches for the
    /// registration identified by `unique_id` progress.
    pub fn add_observer(
        &self,
        unique_id: &[u8],
        observer: PendingRemote<dyn BackgroundFetchRegistrationObserver>,
    ) {
        let remote = observer.bind();
        let id = {
            let mut state = self.state.borrow_mut();
            let id = state.next_id;
            state.next_id += 1;
            id
        };
        // Observe connection errors, which occur when the JavaScript object or
        // the renderer hosting them goes away. The handler holds only a weak
        // pointer to the notifier, as the C++ Unretained(this) relies on the
        // notifier outliving its observers.
        let weak = Rc::downgrade(&self.state);
        let key = unique_id.to_vec();
        remote.set_disconnect_handler(move || {
            if let Some(state) = weak.upgrade() {
                on_connection_error(&state, &key, id);
            }
        });
        self.state.borrow_mut().observers.push(Observer {
            id,
            unique_id: unique_id.to_vec(),
            remote,
        });
    }

    /// `Notify`: notifies the observers of the registration `unique_id` of the
    /// progress in `registration_data`. Completed fetches must also call this
    /// with the final state.
    pub fn notify(&self, unique_id: &[u8], registration_data: &BackgroundFetchRegistrationData) {
        let state = self.state.borrow();
        for observer in state
            .observers
            .iter()
            .filter(|observer| observer.unique_id == unique_id)
        {
            let data = registration_data.clone();
            observer.remote.call(move |target| {
                target.on_progress(
                    data.upload_total,
                    data.uploaded,
                    data.download_total,
                    data.downloaded,
                    data.result,
                    data.failure_reason,
                );
            });
        }
    }

    /// `NotifyRecordsUnavailable`: tells the observers of `unique_id` that the
    /// records of the fetch are no longer available. No more notifications
    /// are sent to them after this.
    pub fn notify_records_unavailable(&self, unique_id: &[u8]) {
        let removed: Vec<Observer> = {
            let mut state = self.state.borrow_mut();
            let mut removed = Vec::new();
            let mut kept = Vec::with_capacity(state.observers.len());
            for observer in std::mem::take(&mut state.observers) {
                if observer.unique_id == unique_id {
                    removed.push(observer);
                } else {
                    kept.push(observer);
                }
            }
            state.observers = kept;
            removed
        };
        for observer in &removed {
            observer
                .remote
                .call(|target| target.on_records_unavailable());
        }
        // The remotes are dropped after their calls are queued, outside the
        // borrow, since closing a pipe may run code.
        drop(removed);
    }

    /// `AddObservedUrl`: adds `url` to the observed URLs of `unique_id`. The
    /// observers start getting updates about requests with this URL.
    pub fn add_observed_url(&self, unique_id: &[u8], url: &GURL) {
        let mut state = self.state.borrow_mut();
        // Ensure we have an observer for this unique_id.
        if !state
            .observers
            .iter()
            .any(|observer| observer.unique_id == unique_id)
        {
            return;
        }
        state
            .observed_urls
            .entry(unique_id.to_vec())
            .or_default()
            .insert(url.clone());
    }

    /// `NotifyRequestCompleted`: notifies the observers of `unique_id` that
    /// `request` has completed, with `response` if there is one.
    ///
    /// The copies for the observers share the bodies of the request through
    /// `bodies`, as the C++ copies share them through `scoped_refptr`.
    pub fn notify_request_completed(
        &self,
        unique_id: &[u8],
        request: FetchAPIRequest,
        response: Option<FetchAPIResponse>,
        bodies: &dyn RequestBodyShare,
    ) {
        let state = self.state.borrow();
        // Avoid sending {request, response} over the mojo pipe if no observers
        // care about it.
        let Some(urls) = state.observed_urls.get(unique_id) else {
            return;
        };
        let request_url = url_parse_s1::gurl(&request.url.url);
        if !urls.contains(&request_url) {
            return;
        }
        let mut request = Some(request);
        let mut response = response;
        for observer in state
            .observers
            .iter()
            .filter(|observer| observer.unique_id == unique_id)
        {
            let copy_request =
                BackgroundFetchSettledFetch::clone_request(&mut request, &state.queue, bodies);
            let copy_response =
                BackgroundFetchSettledFetch::clone_response(&mut response, &state.queue);
            if let Some(copy_request) = copy_request {
                observer.remote.call(move |target| {
                    target.on_request_completed(copy_request, copy_response);
                });
            }
        }
    }
}

/// `OnConnectionError`: removes the observer `id` of `unique_id`, whose
/// connection has gone away.
fn on_connection_error(state: &RefCell<State>, unique_id: &[u8], id: u64) {
    let removed: Vec<Observer> = {
        let mut state = state.borrow_mut();
        assert!(
            state
                .observers
                .iter()
                .any(|observer| observer.unique_id == unique_id),
            "no observer is registered for this unique id"
        );
        let mut removed = Vec::new();
        let mut kept = Vec::with_capacity(state.observers.len());
        for observer in std::mem::take(&mut state.observers) {
            if observer.id == id {
                removed.push(observer);
            } else {
                kept.push(observer);
            }
        }
        state.observers = kept;
        removed
    };
    drop(removed);
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::bindings::{pipe, Receiver};
    use chromium_mojom::third_party::blink::public::mojom::fetch::fetch_api_request::FetchAPIRequestBody;
    use chromium_mojom::url::mojom::url::Url;
    use content_browser_s2::background_fetch::types::BackgroundFetchRegistrationData;
    use std::cell::Cell;

    const DEVELOPER_ID: &[u8] = b"my-fetch";
    const PRIMARY_UNIQUE_ID: &[u8] = b"7e57ab1e-c0de-a150-ca75-1e75f005ba11";
    const SECONDARY_UNIQUE_ID: &[u8] = b"bb48a9fb-c21f-4c2d-a9ae-58bd48a9fb53";
    const URL: &str = "https://example.com";

    const DOWNLOAD_TOTAL: u64 = 2;
    const DOWNLOADED: u64 = 1;
    const UPLOAD_TOTAL: u64 = 3;
    const UPLOADED: u64 = 3;

    /// A body that must not be shared, for the requests that have no body.
    struct NoBodies;

    impl RequestBodyShare for NoBodies {
        fn share_body(&self, _body: &FetchAPIRequestBody) -> FetchAPIRequestBody {
            panic!("no request in these tests has a body");
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    struct ProgressUpdate {
        upload_total: u64,
        uploaded: u64,
        download_total: u64,
        downloaded: u64,
        result: BackgroundFetchResult,
        failure_reason: BackgroundFetchFailureReason,
    }

    /// What the observer received. It is shared with the receiver target, so
    /// the receiver does not own the object that owns it.
    #[derive(Default)]
    struct Received {
        progress_updates: RefCell<Vec<ProgressUpdate>>,
        completed_requests: RefCell<Vec<(FetchAPIRequest, Option<FetchAPIResponse>)>>,
        records_available: Cell<bool>,
    }

    struct ReceiverTarget(Rc<Received>);

    impl BackgroundFetchRegistrationObserver for ReceiverTarget {
        fn on_progress(
            &self,
            upload_total: u64,
            uploaded: u64,
            download_total: u64,
            downloaded: u64,
            result: BackgroundFetchResult,
            failure_reason: BackgroundFetchFailureReason,
        ) {
            self.0.progress_updates.borrow_mut().push(ProgressUpdate {
                upload_total,
                uploaded,
                download_total,
                downloaded,
                result,
                failure_reason,
            });
        }

        fn on_records_unavailable(&self) {
            self.0.records_available.set(false);
        }

        fn on_request_completed(
            &self,
            request: FetchAPIRequest,
            response: Option<FetchAPIResponse>,
        ) {
            self.0
                .completed_requests
                .borrow_mut()
                .push((request, response));
        }
    }

    /// `TestRegistrationObserver`: binds its receiver when it is made.
    struct TestRegistrationObserver {
        received: Rc<Received>,
        receiver: Option<Receiver<dyn BackgroundFetchRegistrationObserver>>,
    }

    impl TestRegistrationObserver {
        fn new(
            queue: &TaskQueue,
        ) -> (Self, PendingRemote<dyn BackgroundFetchRegistrationObserver>) {
            let received = Rc::new(Received {
                records_available: Cell::new(true),
                ..Default::default()
            });
            let (remote, pending_receiver) = pipe::<dyn BackgroundFetchRegistrationObserver>(queue);
            let target: Rc<dyn BackgroundFetchRegistrationObserver> =
                Rc::new(ReceiverTarget(received.clone()));
            let receiver = pending_receiver.bind(target);
            (
                TestRegistrationObserver {
                    received,
                    receiver: Some(receiver),
                },
                remote,
            )
        }

        /// Closes the receiver, as the renderer does.
        fn close(&mut self) {
            self.receiver = None;
        }

        fn progress_updates(&self) -> Vec<ProgressUpdate> {
            self.received.progress_updates.borrow().clone()
        }

        fn completed_requests(&self) -> usize {
            self.received.completed_requests.borrow().len()
        }

        fn records_available(&self) -> bool {
            self.received.records_available.get()
        }
    }

    fn registration_data(
        upload_total: u64,
        uploaded: u64,
        download_total: u64,
        downloaded: u64,
    ) -> BackgroundFetchRegistrationData {
        BackgroundFetchRegistrationData {
            developer_id: DEVELOPER_ID.to_vec(),
            upload_total,
            uploaded,
            download_total,
            downloaded,
            result: BackgroundFetchResult::UNSET,
            failure_reason: BackgroundFetchFailureReason::NONE,
        }
    }

    fn expected_update() -> ProgressUpdate {
        ProgressUpdate {
            upload_total: UPLOAD_TOTAL,
            uploaded: UPLOADED,
            download_total: DOWNLOAD_TOTAL,
            downloaded: DOWNLOADED,
            result: BackgroundFetchResult::UNSET,
            failure_reason: BackgroundFetchFailureReason::NONE,
        }
    }

    /// Notifies all observers of `unique_id`, and runs the queue until it is
    /// idle, as the C++ test waits for the Mojo task runner.
    fn notify(
        notifier: &BackgroundFetchRegistrationNotifier,
        queue: &TaskQueue,
        unique_id: &[u8],
        data: &BackgroundFetchRegistrationData,
    ) {
        notifier.notify(unique_id, data);
        queue.run_until_idle();
    }

    fn send_records_unavailable(
        notifier: &BackgroundFetchRegistrationNotifier,
        queue: &TaskQueue,
        unique_id: &[u8],
    ) {
        notifier.notify_records_unavailable(unique_id);
        queue.run_until_idle();
    }

    fn send_request_completed(
        notifier: &BackgroundFetchRegistrationNotifier,
        queue: &TaskQueue,
        unique_id: &[u8],
        request: FetchAPIRequest,
        response: Option<FetchAPIResponse>,
    ) {
        notifier.notify_request_completed(unique_id, request, response, &NoBodies);
        queue.run_until_idle();
    }

    fn add_observed_url(
        notifier: &BackgroundFetchRegistrationNotifier,
        queue: &TaskQueue,
        unique_id: &[u8],
        url: &GURL,
    ) {
        notifier.add_observed_url(unique_id, url);
        queue.run_until_idle();
    }

    #[test]
    fn notify_single_observer() {
        let notifier = BackgroundFetchRegistrationNotifier::new();
        let queue = notifier.task_queue();
        let (observer, remote) = TestRegistrationObserver::new(&queue);

        notifier.add_observer(PRIMARY_UNIQUE_ID, remote);
        assert_eq!(observer.progress_updates().len(), 0);

        notify(
            &notifier,
            &queue,
            PRIMARY_UNIQUE_ID,
            &registration_data(UPLOAD_TOTAL, UPLOADED, DOWNLOAD_TOTAL, DOWNLOADED),
        );

        let updates = observer.progress_updates();
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0], expected_update());
        assert_eq!(updates[0].upload_total, UPLOAD_TOTAL);
        assert_eq!(updates[0].uploaded, UPLOADED);
        assert_eq!(updates[0].download_total, DOWNLOAD_TOTAL);
        assert_eq!(updates[0].downloaded, DOWNLOADED);
        assert_eq!(updates[0].result, BackgroundFetchResult::UNSET);
        assert_eq!(
            updates[0].failure_reason,
            BackgroundFetchFailureReason::NONE
        );
    }

    #[test]
    fn notify_multiple_observers() {
        let notifier = BackgroundFetchRegistrationNotifier::new();
        let queue = notifier.task_queue();
        let mut primary_observers = Vec::new();
        for _ in 0..3 {
            let (observer, remote) = TestRegistrationObserver::new(&queue);
            notifier.add_observer(PRIMARY_UNIQUE_ID, remote);
            assert_eq!(observer.progress_updates().len(), 0);
            primary_observers.push(observer);
        }

        let (secondary_observer, remote) = TestRegistrationObserver::new(&queue);
        notifier.add_observer(SECONDARY_UNIQUE_ID, remote);
        assert_eq!(secondary_observer.progress_updates().len(), 0);

        // Notify the PRIMARY_UNIQUE_ID.
        notify(
            &notifier,
            &queue,
            PRIMARY_UNIQUE_ID,
            &registration_data(UPLOAD_TOTAL, UPLOADED, DOWNLOAD_TOTAL, DOWNLOADED),
        );

        for observer in &primary_observers {
            let updates = observer.progress_updates();
            assert_eq!(updates.len(), 1);
            assert_eq!(updates[0], expected_update());
            assert_eq!(updates[0].upload_total, UPLOAD_TOTAL);
            assert_eq!(updates[0].uploaded, UPLOADED);
            assert_eq!(updates[0].download_total, DOWNLOAD_TOTAL);
            assert_eq!(updates[0].downloaded, DOWNLOADED);
            assert_eq!(updates[0].result, BackgroundFetchResult::UNSET);
            assert_eq!(
                updates[0].failure_reason,
                BackgroundFetchFailureReason::NONE
            );
        }

        // The observer for SECONDARY_UNIQUE_ID should not have been notified.
        assert_eq!(secondary_observer.progress_updates().len(), 0);
    }

    #[test]
    fn notify_following_observer_initiated_removal() {
        let notifier = BackgroundFetchRegistrationNotifier::new();
        let queue = notifier.task_queue();
        let (mut observer, remote) = TestRegistrationObserver::new(&queue);

        notifier.add_observer(PRIMARY_UNIQUE_ID, remote);
        assert_eq!(observer.progress_updates().len(), 0);

        notify(
            &notifier,
            &queue,
            PRIMARY_UNIQUE_ID,
            &registration_data(UPLOAD_TOTAL, UPLOADED, DOWNLOAD_TOTAL, DOWNLOADED),
        );

        assert_eq!(observer.progress_updates().len(), 1);

        // Closes the binding as would be done from the renderer process.
        observer.close();

        notify(
            &notifier,
            &queue,
            PRIMARY_UNIQUE_ID,
            &registration_data(UPLOAD_TOTAL, UPLOADED, DOWNLOAD_TOTAL, DOWNLOADED),
        );

        // The observers for PRIMARY_UNIQUE_ID were removed, so no second update
        // should have been received by the observer.
        assert_eq!(observer.progress_updates().len(), 1);
    }

    #[test]
    fn notify_without_observers() {
        let notifier = BackgroundFetchRegistrationNotifier::new();
        let queue = notifier.task_queue();
        let (observer, remote) = TestRegistrationObserver::new(&queue);

        notifier.add_observer(PRIMARY_UNIQUE_ID, remote);
        assert_eq!(observer.progress_updates().len(), 0);

        notify(
            &notifier,
            &queue,
            SECONDARY_UNIQUE_ID,
            &registration_data(0, 0, DOWNLOAD_TOTAL, DOWNLOADED),
        );

        // Because the notification was for SECONDARY_UNIQUE_ID, no progress
        // updates should be received by the observer.
        assert_eq!(observer.progress_updates().len(), 0);
    }

    #[test]
    fn notify_records_unavailable() {
        let notifier = BackgroundFetchRegistrationNotifier::new();
        let queue = notifier.task_queue();
        let (observer, remote) = TestRegistrationObserver::new(&queue);

        notifier.add_observer(PRIMARY_UNIQUE_ID, remote);
        assert!(observer.records_available());

        send_records_unavailable(&notifier, &queue, PRIMARY_UNIQUE_ID);
        assert!(!observer.records_available());
    }

    #[test]
    fn notify_request_completed() {
        let notifier = BackgroundFetchRegistrationNotifier::new();
        let queue = notifier.task_queue();
        let (observer, remote) = TestRegistrationObserver::new(&queue);

        notifier.add_observer(PRIMARY_UNIQUE_ID, remote);

        // No observed URLs. Observers shouldn't have been notified.
        assert_eq!(observer.completed_requests(), 0);

        let request_url = url_parse_s1::gurl(URL);
        let request = FetchAPIRequest {
            url: Url {
                url: String::from_utf8_lossy(request_url.spec()).into_owned(),
            },
            ..Default::default()
        };

        send_request_completed(&notifier, &queue, PRIMARY_UNIQUE_ID, request, None);

        assert_eq!(observer.completed_requests(), 0);

        // Add observed URL. NotifyRequestCompleted() should now notify the observer.
        add_observed_url(&notifier, &queue, PRIMARY_UNIQUE_ID, &request_url);
        let request = FetchAPIRequest {
            url: Url {
                url: String::from_utf8_lossy(request_url.spec()).into_owned(),
            },
            ..Default::default()
        };
        send_request_completed(&notifier, &queue, PRIMARY_UNIQUE_ID, request, None);

        assert_eq!(observer.completed_requests(), 1);
        let completed = observer.received.completed_requests.borrow();
        let (received_request, received_response) = &completed[0];
        assert_eq!(received_request.url.url.as_bytes(), request_url.spec());
        assert!(received_response.is_none());
    }
}
