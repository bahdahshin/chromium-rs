// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/not_implemented_url_loader_factory.h`
//! and `.cc`: a factory that answers every request with `ERR_NOT_IMPLEMENTED`.
//!
//! The C++ `SCOPED_CRASH_KEY_STRING256` and `DUMP_WILL_BE_NOTREACHED` report the
//! creator to crash reporting. Neither crash reporting nor its dumps are in any
//! crate, so they are not ported: the creator location is kept only as text.

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::PendingReceiver;
use chromium_mojom::bindings::{pipe, PendingRemote};
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader::{URLLoader, URLLoaderClient};
use chromium_mojom::services::network::public::mojom::url_loader_completion_status::URLLoaderCompletionStatus;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
use net_base_s2::net_error_list::ERR_NOT_IMPLEMENTED;

use crate::self_deleting_url_loader_factory::{CreateLoaderAndStart, SelfDeletingUrlLoaderFactory};

/// `NotImplementedURLLoaderFactory`. Keeps the text of the creator's location.
pub struct NotImplementedUrlLoaderFactory {
    creator_location: String,
}

impl NotImplementedUrlLoaderFactory {
    /// `NotImplementedURLLoaderFactory::Create`: a factory that deletes itself
    /// when no receiver is left, and the remote to it. The pipe is made on
    /// `queue`, which dispatches the messages.
    pub fn create(
        queue: &TaskQueue,
        creator_location: &str,
    ) -> PendingRemote<dyn URLLoaderFactory> {
        let (remote, receiver) = pipe::<dyn URLLoaderFactory>(queue);
        SelfDeletingUrlLoaderFactory::make_self_deleting(
            NotImplementedUrlLoaderFactory {
                creator_location: creator_location.to_owned(),
            },
            receiver,
        );
        remote
    }

    /// The location of the creator, as text.
    pub fn creator_location(&self) -> &str {
        &self.creator_location
    }
}

impl CreateLoaderAndStart for NotImplementedUrlLoaderFactory {
    /// `NotImplementedURLLoaderFactory::CreateLoaderAndStart`: completes the
    /// client with `ERR_NOT_IMPLEMENTED`. The loader and the request are dropped.
    fn create_loader_and_start(
        &self,
        _loader: PendingReceiver<dyn URLLoader>,
        _request_id: i32,
        _options: u32,
        _request: URLRequest,
        client: PendingRemote<dyn URLLoaderClient>,
        _traffic_annotation: MutableNetworkTrafficAnnotationTag,
    ) {
        let status = URLLoaderCompletionStatus {
            error_code: ERR_NOT_IMPLEMENTED,
            ..Default::default()
        };
        client.bind().call(move |client| client.on_complete(status));
    }
}
