// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `mojo::FusePipes` and `mojo::MakeSelfOwnedReceiver` for the message pipes
//! of `chromium_mojom::bindings`, which have neither.
//!
//! Fusing two pipes is done by binding the receiver to a target that sends every
//! call on to the remote of the other pipe. The calls keep their order, since
//! both pipes run on one task queue. A bound receiver is kept alive in a
//! per-thread table until one of the two pipes closes, as the mojo runtime keeps
//! a fused pipe alive.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_mojom::bindings::{PendingReceiver, PendingRemote, Remote};
use chromium_mojom::services::network::public::mojom::early_hints::EarlyHints;
use chromium_mojom::services::network::public::mojom::http_request_headers::HttpRequestHeadersUpdateParams;
use chromium_mojom::services::network::public::mojom::request_priority::RequestPriority;
use chromium_mojom::services::network::public::mojom::url_loader::{
    URLLoader, URLLoaderClient, URLRequestRedirectInfo,
};
use chromium_mojom::services::network::public::mojom::url_loader_completion_status::URLLoaderCompletionStatus;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use chromium_mojom::url::mojom::url::Url;

thread_local! {
    /// The receivers that are kept alive until a pipe closes. Each is keyed by
    /// the id that its disconnect handlers remove.
    static KEPT_ALIVE: RefCell<BTreeMap<u64, Box<dyn Any>>> = RefCell::new(BTreeMap::new());
    static NEXT_ID: Cell<u64> = const { Cell::new(1) };
}

fn next_id() -> u64 {
    NEXT_ID.with(|next| {
        let id = next.get();
        next.set(id + 1);
        id
    })
}

fn keep_alive(id: u64, receiver: Box<dyn Any>) {
    KEPT_ALIVE.with(|kept| kept.borrow_mut().insert(id, receiver));
}

/// Drops the receiver kept under `id`, if it is still there. The receiver is
/// dropped after the table's borrow ends, since dropping it can run handlers.
fn release(id: u64) {
    let removed = KEPT_ALIVE.with(|kept| kept.borrow_mut().remove(&id));
    drop(removed);
}

/// Sends every `URLLoaderClient` call on to a remote.
struct ForwardClient {
    remote: Remote<dyn URLLoaderClient>,
}

impl URLLoaderClient for ForwardClient {
    fn on_receive_early_hints(&self, early_hints: EarlyHints) {
        self.remote
            .call(move |client| client.on_receive_early_hints(early_hints));
    }

    fn on_receive_response(
        &self,
        head: URLResponseHead,
        body: Option<chromium_mojom::bindings::DataPipeConsumer>,
        cached_metadata: Option<Vec<u8>>,
    ) {
        self.remote
            .call(move |client| client.on_receive_response(head, body, cached_metadata));
    }

    fn on_receive_redirect(&self, redirect_info: URLRequestRedirectInfo, head: URLResponseHead) {
        self.remote
            .call(move |client| client.on_receive_redirect(redirect_info, head));
    }

    fn on_upload_progress(
        &self,
        current_position: i64,
        total_size: i64,
        callback: Box<dyn FnOnce()>,
    ) {
        self.remote
            .call(move |client| client.on_upload_progress(current_position, total_size, callback));
    }

    fn on_transfer_size_updated(&self, transfer_size_diff: i32) {
        self.remote
            .call(move |client| client.on_transfer_size_updated(transfer_size_diff));
    }

    fn on_complete(&self, status: URLLoaderCompletionStatus) {
        self.remote.call(move |client| client.on_complete(status));
    }
}

/// Sends every `URLLoader` call on to a remote.
struct ForwardLoader {
    remote: Remote<dyn URLLoader>,
}

impl URLLoader for ForwardLoader {
    fn follow_redirect(
        &self,
        headers_update_params: HttpRequestHeadersUpdateParams,
        new_url: Option<Url>,
    ) {
        self.remote
            .call(move |loader| loader.follow_redirect(headers_update_params, new_url));
    }

    fn set_priority(&self, priority: RequestPriority, intra_priority_value: i32) {
        self.remote
            .call(move |loader| loader.set_priority(priority, intra_priority_value));
    }
}

/// `mojo::FusePipes(receiver, remote)` for a `URLLoaderClient`. Calls made on
/// the peer of `receiver` reach the receiver of `remote`.
///
/// Returns true. Both ends are unbound pipes, which is all that `FusePipes`
/// requires.
pub fn fuse_url_loader_client(
    receiver: PendingReceiver<dyn URLLoaderClient>,
    remote: PendingRemote<dyn URLLoaderClient>,
) -> bool {
    let id = next_id();
    let remote = remote.bind();
    remote.set_disconnect_handler(move || release(id));
    let bound = receiver.bind(Rc::new(ForwardClient { remote }));
    bound.set_disconnect_handler(move || release(id));
    keep_alive(id, Box::new(bound));
    true
}

/// `mojo::FusePipes(receiver, remote)` for a `URLLoader`. See
/// [`fuse_url_loader_client`].
pub fn fuse_url_loader(
    receiver: PendingReceiver<dyn URLLoader>,
    remote: PendingRemote<dyn URLLoader>,
) -> bool {
    let id = next_id();
    let remote = remote.bind();
    remote.set_disconnect_handler(move || release(id));
    let bound = receiver.bind(Rc::new(ForwardLoader { remote }));
    bound.set_disconnect_handler(move || release(id));
    keep_alive(id, Box::new(bound));
    true
}

/// `mojo::MakeSelfOwnedReceiver(target, receiver)`: binds `receiver` to `target`
/// and keeps the binding alive until the remote of `receiver` disconnects.
pub fn make_self_owned_url_loader(
    target: Rc<dyn URLLoader>,
    receiver: PendingReceiver<dyn URLLoader>,
) {
    let id = next_id();
    let bound = receiver.bind(target);
    bound.set_disconnect_handler(move || release(id));
    keep_alive(id, Box::new(bound));
}
