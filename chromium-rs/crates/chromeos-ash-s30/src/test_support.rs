// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test fakes shared by the tests of this crate.
//!
//! The C++ tests send each request through a `RequestSender` to an embedded
//! HTTP server. Here no request goes to a network. The tests check the parts
//! of the request that the server sees, through the hooks of the request, and
//! they give the reply directly to the request.

use std::cell::Cell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use google_apis_common_s1::base_requests::{RequestSender, UrlFetchRequestBase};

/// A sender that runs its tasks on one queue and counts the finished
/// requests.
pub(crate) struct FakeSender {
    pub(crate) queue: TaskQueue,
    pub(crate) finished: Cell<usize>,
}

impl RequestSender for FakeSender {
    fn get_traffic_annotation_tag(&self) -> MutableNetworkTrafficAnnotationTag {
        MutableNetworkTrafficAnnotationTag {
            unique_id_hash_code: 0,
        }
    }

    fn url_loader_factory(&self) -> Option<Rc<dyn URLLoaderFactory>> {
        None
    }

    fn task_runner(&self) -> TaskQueue {
        self.queue.clone()
    }

    fn blocking_task_runner(&self) -> TaskQueue {
        self.queue.clone()
    }

    fn request_finished(&self, _request: &UrlFetchRequestBase) {
        self.finished.set(self.finished.get() + 1);
    }
}

/// A new fake sender, which runs its tasks on a new queue.
pub(crate) fn new_sender() -> Rc<FakeSender> {
    Rc::new(FakeSender {
        queue: TaskQueue::default(),
        finished: Cell::new(0),
    })
}
