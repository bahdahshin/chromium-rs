// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/redirection/redirection_service.{h,cc}`.
//!
//! The C++ class is bound to its Mojo receiver through `this`. Here the
//! receiver holds an `Rc` to the service, so the service lives as long as
//! its pipe is open. The sequence checker is not ported: the service is
//! used on one thread.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_mojom::bindings::{PendingReceiver, Receiver};
use chromium_mojom::chrome::services::redirection::public::mojom::redirection_service as mojom;
use chromium_mojom::media::mojo::mojom::remoting_common::RemotingSinkMetadata;

/// `redirection::RedirectionService`.
pub struct RedirectionService {
    /// `receiver_`: bound to `receiver` in `new`.
    receiver: RefCell<Option<Receiver<dyn mojom::RedirectionService>>>,
}

impl RedirectionService {
    /// `RedirectionService(receiver)`: binds the service to `receiver`.
    pub fn new(receiver: PendingReceiver<dyn mojom::RedirectionService>) -> Rc<Self> {
        let this = Rc::new(Self {
            receiver: RefCell::new(None),
        });
        let target: Rc<dyn mojom::RedirectionService> = this.clone();
        let bound = receiver.bind(target);
        *this.receiver.borrow_mut() = Some(bound);
        this
    }

    /// `Start(callback)`. The sink metadata is empty until the IMMR COM
    /// interface is ported (crbug.com/525333080), as in the C++.
    pub fn start(&self, callback: impl FnOnce(RemotingSinkMetadata)) {
        let sink_metadata = RemotingSinkMetadata::default();
        callback(sink_metadata);
    }
}

impl mojom::RedirectionService for RedirectionService {
    fn start(&self, callback: Box<dyn FnOnce(RemotingSinkMetadata)>) {
        RedirectionService::start(self, callback);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::pipe;
    use std::cell::Cell;

    #[test]
    fn start_replies_with_empty_sink_metadata() {
        let queue = TaskQueue::default();
        let (_remote, receiver) = pipe::<dyn mojom::RedirectionService>(&queue);
        let service = RedirectionService::new(receiver);
        let replies = Cell::new(0);
        service.start(|metadata| {
            assert_eq!(metadata, RemotingSinkMetadata::default());
            replies.set(replies.get() + 1);
        });
        assert_eq!(replies.get(), 1);
    }
}
