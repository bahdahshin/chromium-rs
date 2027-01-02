// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/about_url_loader_factory`: the `URLLoaderFactory` for
//! `about:` URLs. It treats every `about:` URL as `about:blank`, since no other
//! `about:` feature is available to web content.

use chromium_base::task::TaskQueue;
use chromium_base::time::Clock;
use chromium_mojom::bindings::{self, PendingRemote};
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader::{URLLoader, URLLoaderClient};
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use net_base_s2::net_error_list::OK;
use services_network_s15::self_deleting_url_loader_factory::{
    CreateLoaderAndStart, SelfDeletingUrlLoaderFactory,
};
use services_network_s4::url_loader_completion_status::from_error_code;

/// The capacity of the data pipe of the empty response, in bytes.
const EMPTY_RESPONSE_PIPE_CAPACITY: usize = 64 * 1024;

/// `content::AboutURLLoaderFactory`: the loader factory of `about:` URLs. It
/// keeps the queue that gives the time of the completion status.
pub struct AboutURLLoaderFactory {
    queue: TaskQueue,
}

impl AboutURLLoaderFactory {
    /// `AboutURLLoaderFactory::Create()`: returns a remote to a newly created
    /// factory. The factory is self-owned: it is deleted once no receiver is
    /// left, including those that `Clone` binds.
    pub fn create(queue: &TaskQueue) -> PendingRemote<dyn URLLoaderFactory> {
        let (pending_remote, pending_receiver) = bindings::pipe::<dyn URLLoaderFactory>(queue);
        SelfDeletingUrlLoaderFactory::make_self_deleting(
            AboutURLLoaderFactory {
                queue: queue.clone(),
            },
            pending_receiver,
        );
        pending_remote
    }
}

impl CreateLoaderAndStart for AboutURLLoaderFactory {
    /// `AboutURLLoaderFactory::CreateLoaderAndStart`. The reply is an empty
    /// `text/html` response with an empty body. The `loader` and the request are
    /// not used, as in C++.
    fn create_loader_and_start(
        &self,
        _loader: bindings::PendingReceiver<dyn URLLoader>,
        _request_id: i32,
        _options: u32,
        _request: URLRequest,
        client: PendingRemote<dyn URLLoaderClient>,
        _traffic_annotation: MutableNetworkTrafficAnnotationTag,
    ) {
        let response_head = URLResponseHead {
            mime_type: "text/html".to_string(),
            ..Default::default()
        };
        let client_remote = client.bind();

        // The data pipe for the empty response. The producer adds no data, and
        // it is dropped here, which closes the pipe. Creating a pipe does not
        // fail in this port, so the insufficient-resources reply of the C++ is
        // never sent. The capacity is not visible to the client, since no data
        // is written.
        let (producer, consumer) = bindings::data_pipe(EMPTY_RESPONSE_PIPE_CAPACITY);
        drop(producer);
        let now = self.queue.now_ticks();
        client_remote.call(move |client| {
            client.on_receive_response(response_head, Some(consumer), None);
        });
        client_remote.call(move |client| {
            client.on_complete(from_error_code(OK, now));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_returns_a_remote() {
        let queue = TaskQueue::default();
        let remote = AboutURLLoaderFactory::create(&queue);
        assert!(remote.bind().is_connected());
    }
}
