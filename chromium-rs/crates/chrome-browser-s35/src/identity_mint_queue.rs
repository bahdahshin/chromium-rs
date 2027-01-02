// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/extensions/api/identity/identity_mint_queue.{h,cc}`.
//!
//! The queue holds one FIFO per [`ExtensionTokenKey`] and per [`MintType`].
//! The queue does not own its requests: it keeps shared handles, and compares
//! them by identity (`Rc::ptr_eq`), as the C++ compares pointers.
//!
//! The queue is used from one thread. Its methods take `&mut self`, so a
//! request that calls back into the queue from `start_mint_token` must do so
//! through a handle it owns (for example an `Rc<RefCell<IdentityMintRequestQueue>>`
//! that it borrows only for the call).

use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

use crate::extension_token_key::ExtensionTokenKey;

/// `IdentityMintRequestQueue::MintType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MintType {
    /// `MINT_TYPE_NONINTERACTIVE`.
    Noninteractive,
    /// `MINT_TYPE_INTERACTIVE`.
    Interactive,
}

/// `IdentityMintRequestQueue::Request`: a request that is started when it
/// reaches the head of its queue.
pub trait IdentityMintRequest {
    /// `StartMintToken(type)`. Called once per time the request reaches the
    /// head of its queue.
    fn start_mint_token(&self, mint_type: MintType);
}

type RequestQueue = VecDeque<Rc<dyn IdentityMintRequest>>;

/// `IdentityMintRequestQueue`: serializes mint requests per token key.
#[derive(Default)]
pub struct IdentityMintRequestQueue {
    interactive_request_queue_map: BTreeMap<ExtensionTokenKey, RequestQueue>,
    noninteractive_request_queue_map: BTreeMap<ExtensionTokenKey, RequestQueue>,
}

impl Drop for IdentityMintRequestQueue {
    /// The C++ destructor checks that every queue is empty.
    ///
    /// # Panics
    ///
    /// Panics if a queue still holds a request, unless the thread is already
    /// unwinding from another panic.
    fn drop(&mut self) {
        let all_empty = self
            .interactive_request_queue_map
            .values()
            .chain(self.noninteractive_request_queue_map.values())
            .all(|queue| queue.is_empty());
        if !std::thread::panicking() {
            assert!(
                all_empty,
                "IdentityMintRequestQueue dropped with requests queued"
            );
        }
    }
}

impl IdentityMintRequestQueue {
    /// `IdentityMintRequestQueue()`.
    pub fn new() -> Self {
        Self::default()
    }

    fn queue_map_mut(
        &mut self,
        mint_type: MintType,
    ) -> &mut BTreeMap<ExtensionTokenKey, RequestQueue> {
        match mint_type {
            MintType::Interactive => &mut self.interactive_request_queue_map,
            MintType::Noninteractive => &mut self.noninteractive_request_queue_map,
        }
    }

    /// `RequestStart(type, key, request)`: adds a request to the queue of
    /// `key`. If it is the first request, it is started now.
    pub fn request_start(
        &mut self,
        mint_type: MintType,
        key: &ExtensionTokenKey,
        request: &Rc<dyn IdentityMintRequest>,
    ) {
        let queue = self
            .queue_map_mut(mint_type)
            .entry(key.clone())
            .or_default();
        queue.push_back(Rc::clone(request));
        // If this is the first request, start it now. RequestComplete will start
        // all other requests.
        if queue.len() == 1 {
            self.run_request(mint_type, key);
        }
    }

    /// `RequestComplete(type, key, request)`: removes the head of the queue of
    /// `key`, which must be `request`, and starts the next request.
    ///
    /// # Panics
    ///
    /// Panics if `request` is not the head of the queue.
    pub fn request_complete(
        &mut self,
        mint_type: MintType,
        key: &ExtensionTokenKey,
        request: &Rc<dyn IdentityMintRequest>,
    ) {
        let queue = self
            .queue_map_mut(mint_type)
            .entry(key.clone())
            .or_default();
        let is_head = queue.front().is_some_and(|head| Rc::ptr_eq(head, request));
        assert!(
            is_head,
            "RequestComplete: request is not at the head of its queue"
        );
        queue.pop_front();
        if !queue.is_empty() {
            self.run_request(mint_type, key);
        }
    }

    /// `RequestCancel(key, request)`: removes `request` from both queues of
    /// `key`, wherever it is. Does not start the next request, even if the
    /// canceled request was at the head. Does nothing if it is not queued.
    pub fn request_cancel(
        &mut self,
        key: &ExtensionTokenKey,
        request: &Rc<dyn IdentityMintRequest>,
    ) {
        for mint_type in [MintType::Interactive, MintType::Noninteractive] {
            if let Some(queue) = self.queue_map_mut(mint_type).get_mut(key) {
                queue.retain(|queued| !Rc::ptr_eq(queued, request));
            }
        }
    }

    /// `empty(type, key)`: true if no request is queued for `key`.
    pub fn empty(&self, mint_type: MintType, key: &ExtensionTokenKey) -> bool {
        let map = match mint_type {
            MintType::Interactive => &self.interactive_request_queue_map,
            MintType::Noninteractive => &self.noninteractive_request_queue_map,
        };
        map.get(key).is_none_or(|queue| queue.is_empty())
    }

    /// `RunRequest(type, request_queue)`: starts the head of the queue of `key`.
    fn run_request(&mut self, mint_type: MintType, key: &ExtensionTokenKey) {
        let head = self
            .queue_map_mut(mint_type)
            .get(key)
            .and_then(|queue| queue.front())
            .map(Rc::clone);
        if let Some(head) = head {
            // The queue is not borrowed while the request runs, so that the
            // request can call back into a queue it owns.
            head.start_mint_token(mint_type);
        }
    }
}

#[cfg(test)]
mod tests {
    use google_apis_gaia_s1::core_account_id::CoreAccountId;
    use google_apis_gaia_s1::gaia_id::GaiaId;

    use std::cell::Cell;
    use std::collections::BTreeSet;

    use components_signin_s5::account_info::CoreAccountInfo;

    use super::*;

    /// A request that records each start, so that the tests can compare the
    /// count with `EXPECT_CALL(...).Times(n)`.
    #[derive(Default)]
    struct MockRequest {
        started: Cell<u32>,
        last_type: Cell<Option<MintType>>,
    }

    impl IdentityMintRequest for MockRequest {
        fn start_mint_token(&self, mint_type: MintType) {
            self.started.set(self.started.get() + 1);
            self.last_type.set(Some(mint_type));
        }
    }

    fn mock() -> (Rc<MockRequest>, Rc<dyn IdentityMintRequest>) {
        let concrete = Rc::new(MockRequest::default());
        let erased: Rc<dyn IdentityMintRequest> = concrete.clone();
        (concrete, erased)
    }

    fn extension_id_to_key(extension_id: &str) -> ExtensionTokenKey {
        let gaia = GaiaId::new("user_id".to_owned());
        let user_info = CoreAccountInfo {
            account_id: CoreAccountId::from_gaia_id(&gaia),
            gaia,
            email: "user_email".to_owned(),
            is_under_advanced_protection: false,
        };
        ExtensionTokenKey::new(extension_id, &user_info, &BTreeSet::new())
    }

    #[test]
    fn serial_requests() {
        let mint_type = MintType::Noninteractive;
        let mut queue = IdentityMintRequestQueue::new();
        let key = extension_id_to_key("ext_id");
        let (request1, erased1) = mock();
        let (request2, erased2) = mock();

        queue.request_start(mint_type, &key, &erased1);
        assert_eq!(request1.started.get(), 1);
        queue.request_complete(mint_type, &key, &erased1);

        queue.request_start(mint_type, &key, &erased2);
        assert_eq!(request2.started.get(), 1);
        queue.request_complete(mint_type, &key, &erased2);
    }

    #[test]
    fn interactive_type() {
        let mint_type = MintType::Interactive;
        let mut queue = IdentityMintRequestQueue::new();
        let key = extension_id_to_key("ext_id");
        let (request1, erased1) = mock();

        queue.request_start(mint_type, &key, &erased1);
        assert_eq!(request1.started.get(), 1);
        assert_eq!(request1.last_type.get(), Some(MintType::Interactive));
        queue.request_complete(mint_type, &key, &erased1);
    }

    #[test]
    fn parallel_requests() {
        let mint_type = MintType::Noninteractive;
        let mut queue = IdentityMintRequestQueue::new();
        let key = extension_id_to_key("ext_id");
        let (request1, erased1) = mock();
        let (request2, erased2) = mock();
        let (request3, erased3) = mock();

        queue.request_start(mint_type, &key, &erased1);
        queue.request_start(mint_type, &key, &erased2);
        queue.request_start(mint_type, &key, &erased3);
        assert_eq!(request1.started.get(), 1);
        assert_eq!(request2.started.get(), 0);
        assert_eq!(request3.started.get(), 0);

        queue.request_complete(mint_type, &key, &erased1);
        assert_eq!(request2.started.get(), 1);
        assert_eq!(request3.started.get(), 0);

        queue.request_complete(mint_type, &key, &erased2);
        assert_eq!(request3.started.get(), 1);

        queue.request_complete(mint_type, &key, &erased3);
    }

    #[test]
    fn parallel_requests_from_two_keys() {
        let mint_type = MintType::Noninteractive;
        let mut queue = IdentityMintRequestQueue::new();
        let key1 = extension_id_to_key("ext_id_1");
        let key2 = extension_id_to_key("ext_id_2");
        let (request1, erased1) = mock();
        let (request2, erased2) = mock();

        queue.request_start(mint_type, &key1, &erased1);
        queue.request_start(mint_type, &key2, &erased2);
        assert_eq!(request1.started.get(), 1);
        assert_eq!(request2.started.get(), 1);

        queue.request_complete(mint_type, &key1, &erased1);
        queue.request_complete(mint_type, &key2, &erased2);
    }

    #[test]
    fn empty() {
        let mint_type = MintType::Interactive;
        let mut queue = IdentityMintRequestQueue::new();
        let key = extension_id_to_key("ext_id");
        let (request1, erased1) = mock();

        assert!(queue.empty(mint_type, &key));
        queue.request_start(mint_type, &key, &erased1);
        assert_eq!(request1.started.get(), 1);
        assert!(!queue.empty(mint_type, &key));
        queue.request_complete(mint_type, &key, &erased1);
        assert!(queue.empty(mint_type, &key));
    }

    #[test]
    fn cancel() {
        let mint_type = MintType::Noninteractive;
        let mut queue = IdentityMintRequestQueue::new();
        let key = extension_id_to_key("ext_id");
        let (request1, erased1) = mock();
        let (request2, erased2) = mock();
        let (request3, erased3) = mock();
        let (request4, erased4) = mock();

        queue.request_start(mint_type, &key, &erased1);
        queue.request_start(mint_type, &key, &erased2);
        queue.request_start(mint_type, &key, &erased3);
        assert_eq!(request1.started.get(), 1);

        // request1: cancel the running head.
        // request3: cancel a request that is not the head.
        // request2: cancel the last request.
        // request4: cancel a request that is not in the queue at all.
        queue.request_cancel(&key, &erased1);
        queue.request_cancel(&key, &erased3);
        queue.request_cancel(&key, &erased2);
        queue.request_cancel(&key, &erased4);

        // Canceling the head does not start the next request.
        assert_eq!(request2.started.get(), 0);
        assert_eq!(request3.started.get(), 0);
        assert_eq!(request4.started.get(), 0);
        assert!(queue.empty(mint_type, &key));
    }
}
