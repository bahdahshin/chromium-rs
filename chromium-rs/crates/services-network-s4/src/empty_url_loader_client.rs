// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/network/public/cpp/empty_url_loader_client.h and .cc.
//!
//! `mojo::DataPipeDrainer` is not ported. [`DataPipeDrainerFactory`] starts a
//! drain of the response body, and the drain reports to a
//! [`DataPipeDrainerClient`] later, never from within `start`. Dropping the
//! returned [`DataPipeDrainer`] stops the drain. The owner supplies the
//! factory.
//!
//! The C++ object deletes itself in `DeleteSelf`. Here the wrapper is kept in
//! an `Rc<RefCell<Option<_>>>` slot, and `DeleteSelf` takes it out of the slot.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{
    DataPipeConsumer, PendingReceiver, PendingRemote, Receiver, Remote,
};
use chromium_mojom::services::network::public::mojom::url_loader::{
    URLLoader, URLLoaderClient, URLRequestRedirectInfo,
};
use chromium_mojom::services::network::public::mojom::url_loader_completion_status::URLLoaderCompletionStatus;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use services_network_s3::record_ontransfersizeupdate_utils::{
    record_on_transfer_size_updated_uma, OnTransferSizeUpdatedFrom,
};

/// `mojo::DataPipeDrainer::Client`.
pub trait DataPipeDrainerClient {
    fn on_data_available(&self, data: &[u8]);
    fn on_data_complete(&self);
}

/// `mojo::DataPipeDrainer`. Dropping it stops the drain.
pub trait DataPipeDrainer {}

/// Starts a `mojo::DataPipeDrainer` on `body`, which reports to `client`.
pub trait DataPipeDrainerFactory {
    fn start(
        &self,
        body: DataPipeConsumer,
        client: Rc<dyn DataPipeDrainerClient>,
    ) -> Box<dyn DataPipeDrainer>;
}

/// The callback of `Drain`.
type CompletionCallback = Box<dyn FnOnce(&URLLoaderCompletionStatus)>;

/// The state of an `EmptyURLLoaderClient`. The drainer keeps only a `Weak`
/// pointer to it, so that the two do not own each other.
struct Inner {
    drainer_factory: Rc<dyn DataPipeDrainerFactory>,
    response_body_drainer_: RefCell<Option<Box<dyn DataPipeDrainer>>>,
    done_status_: RefCell<Option<URLLoaderCompletionStatus>>,
    callback_: RefCell<Option<CompletionCallback>>,
}

/// Adapts the weak state to the drainer's client.
struct DrainerClient(Weak<Inner>);

impl DataPipeDrainerClient for DrainerClient {
    fn on_data_available(&self, _data: &[u8]) {}

    fn on_data_complete(&self) {
        if let Some(inner) = self.0.upgrade() {
            inner.OnDataComplete();
        }
    }
}

impl Inner {
    /// `MaybeDone()`. Runs the callback once the request is complete and the
    /// body is drained.
    fn MaybeDone(this: &Rc<Self>) {
        // Keeps the state alive while the callback runs, since the callback can
        // drop the wrapper that owns it.
        let keep_alive = Rc::clone(this);
        let status = match this.done_status_.borrow().clone() {
            Some(status) => status,
            None => return,
        };
        if this.response_body_drainer_.borrow().is_some() {
            return;
        }
        // The borrow ends before the callback runs.
        let callback = this.callback_.borrow_mut().take();
        if let Some(callback) = callback {
            callback(&status);
        }
        drop(keep_alive);
    }

    /// `OnDataComplete()`.
    fn OnDataComplete(self: &Rc<Self>) {
        // The drainer is dropped after the borrow ends, since it is the one
        // that called this.
        let drainer = self.response_body_drainer_.borrow_mut().take();
        drop(drainer);
        Self::MaybeDone(self);
    }
}

/// `EmptyURLLoaderClient`. Drains the response body and discards it, and
/// reports the completion status to the callback of [`Self::Drain`].
pub struct EmptyURLLoaderClient {
    inner: Rc<Inner>,
}

impl EmptyURLLoaderClient {
    /// `EmptyURLLoaderClient()`. `drainer_factory` starts the body drains.
    pub fn new(drainer_factory: Rc<dyn DataPipeDrainerFactory>) -> Self {
        Self {
            inner: Rc::new(Inner {
                drainer_factory,
                response_body_drainer_: RefCell::new(None),
                done_status_: RefCell::new(None),
                callback_: RefCell::new(None),
            }),
        }
    }

    /// `Drain(callback)`: calls `callback` when the request is done.
    pub fn Drain(&self, callback: Box<dyn FnOnce(&URLLoaderCompletionStatus)>) {
        debug_assert!(self.inner.callback_.borrow().is_none());
        *self.inner.callback_.borrow_mut() = Some(callback);
        Inner::MaybeDone(&self.inner);
    }
}

impl URLLoaderClient for EmptyURLLoaderClient {
    fn on_receive_early_hints(
        &self,
        _early_hints: chromium_mojom::services::network::public::mojom::early_hints::EarlyHints,
    ) {
    }

    fn on_receive_response(
        &self,
        _head: URLResponseHead,
        body: Option<DataPipeConsumer>,
        _cached_metadata: Option<Vec<u8>>,
    ) {
        let Some(body) = body else {
            return;
        };

        // The C++ DCHECKs that the body is not drained yet. A misbehaving
        // URLLoader is not handled further.
        debug_assert!(self.inner.response_body_drainer_.borrow().is_none());
        let client: Rc<dyn DataPipeDrainerClient> =
            Rc::new(DrainerClient(Rc::downgrade(&self.inner)));
        let drainer = self.inner.drainer_factory.start(body, client);
        *self.inner.response_body_drainer_.borrow_mut() = Some(drainer);
    }

    fn on_receive_redirect(&self, _redirect_info: URLRequestRedirectInfo, _head: URLResponseHead) {}

    fn on_upload_progress(
        &self,
        _current_position: i64,
        _total_size: i64,
        callback: Box<dyn FnOnce()>,
    ) {
        callback();
    }

    fn on_transfer_size_updated(&self, _transfer_size_diff: i32) {
        record_on_transfer_size_updated_uma(OnTransferSizeUpdatedFrom::kEmptyURLLoaderClient);
    }

    fn on_complete(&self, status: URLLoaderCompletionStatus) {
        *self.inner.done_status_.borrow_mut() = Some(status);
        Inner::MaybeDone(&self.inner);
    }
}

/// `EmptyURLLoaderClientWrapper`: binds a receiver to an [`EmptyURLLoaderClient`]
/// that drains and discards everything, and deletes itself when the request
/// is done or the receiver is disconnected.
pub struct EmptyURLLoaderClientWrapper {
    client_: Rc<EmptyURLLoaderClient>,
    receiver_: Receiver<dyn URLLoaderClient>,
    url_loader_: Remote<dyn URLLoader>,
}

type WrapperSlot = Rc<RefCell<Option<EmptyURLLoaderClientWrapper>>>;

/// `DeleteSelf()`. Takes the wrapper out of its slot, and drops it after the
/// borrow ends.
fn DeleteSelf(slot: &Weak<RefCell<Option<EmptyURLLoaderClientWrapper>>>) {
    if let Some(slot) = slot.upgrade() {
        let wrapper = slot.borrow_mut().take();
        drop(wrapper);
    }
}

impl EmptyURLLoaderClientWrapper {
    /// `DrainURLRequest(client_receiver, url_loader)`. The wrapper deletes
    /// itself when the request is done, and drops `url_loader` with it.
    pub fn DrainURLRequest(
        client_receiver: PendingReceiver<dyn URLLoaderClient>,
        url_loader: PendingRemote<dyn URLLoader>,
        drainer_factory: Rc<dyn DataPipeDrainerFactory>,
    ) {
        // The object deletes itself, so the slot is the only owner.
        let slot: WrapperSlot = Rc::new(RefCell::new(None));
        let client = Rc::new(EmptyURLLoaderClient::new(drainer_factory));
        let weak = Rc::downgrade(&slot);

        let target: Rc<dyn URLLoaderClient> = client.clone();
        let receiver_ = client_receiver.bind(target);
        let url_loader_ = url_loader.bind();
        let wrapper = EmptyURLLoaderClientWrapper {
            client_: Rc::clone(&client),
            receiver_,
            url_loader_,
        };

        let done_weak = weak.clone();
        client.Drain(Box::new(move |status| {
            Self::DidDrain(&done_weak, status);
        }));
        let disconnect_weak = weak.clone();
        wrapper
            .receiver_
            .set_disconnect_handler(move || DeleteSelf(&disconnect_weak));
        *slot.borrow_mut() = Some(wrapper);
    }

    /// `DidDrain(status)`.
    fn DidDrain(
        slot: &Weak<RefCell<Option<EmptyURLLoaderClientWrapper>>>,
        _status: &URLLoaderCompletionStatus,
    ) {
        DeleteSelf(slot);
    }

    /// The client that drains this request.
    pub fn client(&self) -> &EmptyURLLoaderClient {
        &self.client_
    }

    /// The URL loader that this wrapper keeps alive.
    pub fn url_loader(&self) -> &Remote<dyn URLLoader> {
        &self.url_loader_
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::url_loader_completion_status::from_error_code;
    use chromium_base::time::TimeTicks;
    use chromium_mojom::bindings::{data_pipe, DataPipeError};

    /// A drainer that does not run by itself. `pump` reads what is in the pipe
    /// and reports it, as the real drainer does when the pipe is readable.
    #[derive(Default)]
    struct FakePipes {
        pending: RefCell<Option<(DataPipeConsumer, Rc<dyn DataPipeDrainerClient>)>>,
    }

    struct FakeFactory(Rc<FakePipes>);

    struct FakeDrainer;
    impl DataPipeDrainer for FakeDrainer {}

    impl DataPipeDrainerFactory for FakeFactory {
        fn start(
            &self,
            body: DataPipeConsumer,
            client: Rc<dyn DataPipeDrainerClient>,
        ) -> Box<dyn DataPipeDrainer> {
            *self.0.pending.borrow_mut() = Some((body, client));
            Box::new(FakeDrainer)
        }
    }

    /// Reads the pipe until it is empty or closed, as the drainer does.
    fn pump(pipes: &FakePipes) {
        // The borrow ends before the client runs, since the client can drop the
        // drainer.
        let pending = pipes.pending.borrow_mut().take();
        let Some((consumer, client)) = pending else {
            return;
        };
        loop {
            match consumer.read(4096) {
                Ok(data) if data.is_empty() => {
                    client.on_data_complete();
                    return;
                }
                Ok(data) => client.on_data_available(&data),
                Err(DataPipeError::ShouldWait) => {
                    *pipes.pending.borrow_mut() = Some((consumer, client));
                    return;
                }
                Err(DataPipeError::Closed) => {
                    client.on_data_complete();
                    return;
                }
            }
        }
    }

    fn client_with_result() -> (
        EmptyURLLoaderClient,
        Rc<FakePipes>,
        Rc<RefCell<Option<URLLoaderCompletionStatus>>>,
    ) {
        let pipes = Rc::new(FakePipes::default());
        let client = EmptyURLLoaderClient::new(Rc::new(FakeFactory(Rc::clone(&pipes))));
        let result = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&result);
        client.Drain(Box::new(move |status| {
            *sink.borrow_mut() = Some(status.clone());
        }));
        (client, pipes, result)
    }

    #[test]
    fn WithoutBody() {
        let (client, _pipes, result) = client_with_result();
        client.on_complete(from_error_code(
            net_base_s2::net_error_list::ERR_ABORTED,
            TimeTicks::default(),
        ));
        let status = result.borrow().clone();
        assert_eq!(
            Some(net_base_s2::net_error_list::ERR_ABORTED),
            status.map(|s| s.error_code)
        );
    }

    fn check_body_is_drained(body: &[u8]) {
        let (client, pipes, result) = client_with_result();
        let (producer, consumer) = data_pipe(4096);
        client.on_receive_response(URLResponseHead::default(), Some(consumer), None);
        client.on_complete(from_error_code(0, TimeTicks::default()));

        assert_eq!(Ok(body.len()), producer.write(body));
        drop(producer);

        pump(&pipes);
        assert_eq!(Some(0), result.borrow().as_ref().map(|s| s.error_code));
    }

    #[test]
    fn DrainBody() {
        check_body_is_drained(b"body");
    }

    #[test]
    fn DrainEmptyBody() {
        check_body_is_drained(b"");
    }
}
