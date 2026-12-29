// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/updater/net/fetcher_callback_adapter.cc`.
//!
//! The observers forward the mojo calls of a fetch to the native callbacks of
//! `update_client::NetworkFetcher`. The `Make...` functions bind an observer
//! to a self-owned receiver: the observer lives until the remote end closes,
//! as `mojo::MakeSelfOwnedReceiver` does. The callbacks of an observer are
//! posted to the queue that the `Make...` function was called on, as
//! `base::BindPostTaskToCurrentDefault` does.

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{PendingReceiver, Receiver};
use chromium_mojom::chrome::updater::net::mac::mojom::updater_fetcher::{
    FileDownloadObserver, PostRequestObserver,
};
use components_update_client_s1::network::{
    DownloadToFileCompleteCallback, PostRequestCompleteCallback, ProgressCallback,
    ResponseStartedCallback,
};
use device_bluetooth_s4::updater::util::to_signed_integral;
use std::cell::RefCell;
use std::rc::Rc;

/// `PostRequestObserverImpl`.
pub struct PostRequestObserverImpl {
    response_started_callback: ResponseStartedCallback,
    progress_callback: ProgressCallback,
    /// Taken by the first `OnRequestComplete`, as the C++ moves it.
    post_request_complete_callback: RefCell<Option<PostRequestCompleteCallback>>,
}

impl PostRequestObserverImpl {
    /// Creates an observer for the callbacks of one post request.
    pub fn new(
        response_started_callback: ResponseStartedCallback,
        progress_callback: ProgressCallback,
        post_request_complete_callback: PostRequestCompleteCallback,
    ) -> Self {
        Self {
            response_started_callback,
            progress_callback,
            post_request_complete_callback: RefCell::new(Some(post_request_complete_callback)),
        }
    }
}

impl PostRequestObserver for PostRequestObserverImpl {
    fn on_response_started(&self, http_status_code: u32, content_length: Option<u64>) {
        (self.response_started_callback)(
            to_signed_integral(http_status_code),
            content_length.map_or(-1, to_signed_integral),
        );
    }

    fn on_progress(&self, current: u64) {
        (self.progress_callback)(to_signed_integral(current));
    }

    fn on_request_complete(
        &self,
        response_body: String,
        net_error: i32,
        header_etag: String,
        header_x_cup_server_proof: String,
        header_set_cookie: String,
        xheader_retry_after_sec: Option<u64>,
    ) {
        let callback = self.post_request_complete_callback.borrow_mut().take();
        // CHECK: the callback is run once.
        assert!(
            callback.is_some(),
            "OnRequestComplete is called without a valid callback. Was it called multiple times?"
        );
        if let Some(callback) = callback {
            callback(
                Some(response_body),
                net_error,
                &header_etag,
                &header_x_cup_server_proof,
                &header_set_cookie,
                xheader_retry_after_sec.map_or(-1, to_signed_integral),
            );
        }
    }
}

/// `FileDownloadObserverImpl`.
pub struct FileDownloadObserverImpl {
    response_started_callback: ResponseStartedCallback,
    /// Taken by the first `OnDownloadComplete`, as the C++ moves it.
    download_complete_callback: RefCell<Option<DownloadToFileCompleteCallback>>,
}

impl FileDownloadObserverImpl {
    /// Creates an observer for the callbacks of one download.
    pub fn new(
        response_started_callback: ResponseStartedCallback,
        download_complete_callback: DownloadToFileCompleteCallback,
    ) -> Self {
        Self {
            response_started_callback,
            download_complete_callback: RefCell::new(Some(download_complete_callback)),
        }
    }
}

impl FileDownloadObserver for FileDownloadObserverImpl {
    fn on_response_started(&self, http_status_code: u32, content_length: Option<u64>) {
        (self.response_started_callback)(
            to_signed_integral(http_status_code),
            content_length.map_or(-1, to_signed_integral),
        );
    }

    fn on_download_complete(&self, net_error: i32, content_length: Option<u64>) {
        let callback = self.download_complete_callback.borrow_mut().take();
        // CHECK: the callback is run once.
        assert!(
            callback.is_some(),
            "OnDownloadComplete is called without a valid callback. Was it called multiple times?"
        );
        if let Some(callback) = callback {
            callback(net_error, content_length.map_or(-1, to_signed_integral));
        }
    }
}

/// `MakePostRequestObserver`: returns the function that binds a
/// [`PostRequestObserverImpl`] to a receiver. The observer's callbacks are
/// posted to `queue`, the queue that this function is called on.
pub fn make_post_request_observer(
    queue: &TaskQueue,
    response_started_callback: ResponseStartedCallback,
    progress_callback: ProgressCallback,
    post_request_complete_callback: PostRequestCompleteCallback,
) -> Box<dyn FnOnce(PendingReceiver<dyn PostRequestObserver>)> {
    let response_started = post_response_started(queue, response_started_callback);
    let progress = post_progress(queue, progress_callback);
    let complete_queue = queue.clone();
    let post_request_complete: PostRequestCompleteCallback = Box::new(
        move |body: Option<String>,
              net_error: i32,
              header_etag: &str,
              header_x_cup_server_proof: &str,
              header_set_cookie: &str,
              x_retry_after: i64| {
            let header_etag = header_etag.to_owned();
            let header_x_cup_server_proof = header_x_cup_server_proof.to_owned();
            let header_set_cookie = header_set_cookie.to_owned();
            complete_queue.post(move || {
                post_request_complete_callback(
                    body,
                    net_error,
                    &header_etag,
                    &header_x_cup_server_proof,
                    &header_set_cookie,
                    x_retry_after,
                );
            });
        },
    );
    Box::new(move |receiver: PendingReceiver<dyn PostRequestObserver>| {
        let observer: Rc<dyn PostRequestObserver> = Rc::new(PostRequestObserverImpl::new(
            response_started,
            progress,
            post_request_complete,
        ));
        bind_self_owned(receiver, observer);
    })
}

/// `MakeFileDownloadObserver`: returns the function that binds a
/// [`FileDownloadObserverImpl`] to a receiver. The observer's callbacks are
/// posted to `queue`, the queue that this function is called on.
pub fn make_file_download_observer(
    queue: &TaskQueue,
    response_started_callback: ResponseStartedCallback,
    download_complete_callback: DownloadToFileCompleteCallback,
) -> Box<dyn FnOnce(PendingReceiver<dyn FileDownloadObserver>)> {
    let response_started = post_response_started(queue, response_started_callback);
    let complete_queue = queue.clone();
    let download_complete: DownloadToFileCompleteCallback =
        Box::new(move |net_error: i32, content_size: i64| {
            complete_queue.post(move || download_complete_callback(net_error, content_size));
        });
    Box::new(move |receiver: PendingReceiver<dyn FileDownloadObserver>| {
        let observer: Rc<dyn FileDownloadObserver> = Rc::new(FileDownloadObserverImpl::new(
            response_started,
            download_complete,
        ));
        bind_self_owned(receiver, observer);
    })
}

/// `BindPostTaskToCurrentDefault` of a response-started callback: each call
/// is posted to `queue`.
fn post_response_started(
    queue: &TaskQueue,
    callback: ResponseStartedCallback,
) -> ResponseStartedCallback {
    let queue = queue.clone();
    Rc::new(move |response_code: i32, content_length: i64| {
        let callback = callback.clone();
        queue.post(move || callback(response_code, content_length));
    })
}

/// `BindPostTaskToCurrentDefault` of a progress callback: each call is posted
/// to `queue`.
fn post_progress(queue: &TaskQueue, callback: ProgressCallback) -> ProgressCallback {
    let queue = queue.clone();
    Rc::new(move |current: i64| {
        let callback = callback.clone();
        queue.post(move || callback(current));
    })
}

/// `mojo::MakeSelfOwnedReceiver`: binds `observer` to `receiver`. The receiver
/// is kept in a holder that the disconnect handler of the pipe empties, so
/// the observer lives until the remote end closes. The holder and the receiver
/// form a cycle only until then, as in C++.
fn bind_self_owned<T: ?Sized + 'static>(receiver: PendingReceiver<T>, observer: Rc<T>) {
    let holder: Rc<RefCell<Option<Receiver<T>>>> = Rc::new(RefCell::new(None));
    let receiver = receiver.bind(observer);
    let disconnect_holder = holder.clone();
    receiver.set_disconnect_handler(move || {
        // The remote closed: the receiver, and with it the observer, goes.
        drop(disconnect_holder.borrow_mut().take());
    });
    *holder.borrow_mut() = Some(receiver);
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::bindings::pipe;
    use std::cell::Cell;

    #[test]
    fn post_request_observer_posts_its_callbacks_to_the_queue() {
        let queue = TaskQueue::default();
        let seen = Rc::new(RefCell::new(Vec::<String>::new()));
        let started_seen = seen.clone();
        let response_started: ResponseStartedCallback = Rc::new(move |code, length| {
            started_seen
                .borrow_mut()
                .push(format!("started {code} {length}"));
        });
        let progress: ProgressCallback = Rc::new(|_| {});
        let complete_seen = seen.clone();
        let complete: PostRequestCompleteCallback =
            Box::new(move |body, net_error, etag, _proof, _cookie, retry_after| {
                complete_seen.borrow_mut().push(format!(
                    "complete {body:?} {net_error} {etag} {retry_after}"
                ));
            });
        let (remote_end, receiver_end) = pipe::<dyn PostRequestObserver>(&queue);
        make_post_request_observer(&queue, response_started, progress, complete)(receiver_end);
        let remote = remote_end.bind();
        remote.call(|observer| observer.on_response_started(200, Some(5)));
        remote.call(|observer| {
            observer.on_request_complete(
                "body".to_owned(),
                0,
                "etag".to_owned(),
                String::new(),
                String::new(),
                None,
            )
        });
        // Nothing has run yet: the callbacks are posted.
        assert!(seen.borrow().is_empty());
        queue.run_until_idle();
        assert_eq!(
            *seen.borrow(),
            vec![
                "started 200 5".to_owned(),
                "complete Some(\"body\") 0 etag -1".to_owned(),
            ]
        );
    }

    /// Drops the observer's callbacks when the observer goes.
    struct Released(Rc<Cell<bool>>);

    impl Drop for Released {
        fn drop(&mut self) {
            self.0.set(true);
        }
    }

    #[test]
    fn self_owned_observer_lives_until_the_remote_closes() {
        let queue = TaskQueue::default();
        let released = Rc::new(Cell::new(false));
        let guard = Released(released.clone());
        // The guard is captured by the callback, so it goes with the observer.
        let response_started: ResponseStartedCallback = Rc::new(move |_, _| {
            let _guard = &guard;
        });
        let complete: DownloadToFileCompleteCallback = Box::new(|_, _| {});
        let (remote_end, receiver_end) = pipe::<dyn FileDownloadObserver>(&queue);
        make_file_download_observer(&queue, response_started, complete)(receiver_end);
        let remote = remote_end.bind();
        queue.run_until_idle();
        assert!(
            !released.get(),
            "the observer lives while the remote is open"
        );

        drop(remote);
        queue.run_until_idle();
        assert!(released.get(), "the observer goes when the remote closes");
    }
}
