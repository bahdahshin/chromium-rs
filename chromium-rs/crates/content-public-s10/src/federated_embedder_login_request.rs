// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/webid/federated_embedder_login_request.h`,
//! and of the functions that its `.cc` file defines.
//!
//! In C++ the request is user data of a `WebContents`, and it is also a
//! `WebContentsObserver` and owns a one-shot timer. Here the requests of all
//! `WebContents` are kept in [`FederatedEmbedderLoginRequests`], keyed by an
//! identifier `Id` that the embedder gives to each `WebContents`. The embedder
//! supplies the calls of the C++ that Rust cannot make itself through two
//! traits:
//!
//! - `OpenerLookup`: `WebContents::FromRenderFrameHost(GetOpener())`.
//! - `RequestTimeouts`: the one-shot timer. When it fires, the embedder calls
//!   [`FederatedEmbedderLoginRequests::on_timeout`].
//!
//! The `WebContentsObserver` override `WebContentsDestroyed` is
//! [`FederatedEmbedderLoginRequests::web_contents_destroyed`]. The result of
//! `OnFederatedResultReceived` is
//! [`FederatedEmbedderLoginRequests::on_federated_result_received`].
//!
//! The completion callbacks are a `base::OnceClosureList`. Its subscriptions
//! are [`CompletionSubscription`].

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::rc::{Rc, Weak};

use chromium_base::time::TimeDelta;
use url_s3::origin::Origin;

/// `kRequestTimeout`: how long an embedder login request waits for a result.
pub const REQUEST_TIMEOUT: TimeDelta = TimeDelta::from_secs(20);

/// `FederatedLoginResult::kTimeout`. The enum `FederatedLoginResult` is
/// defined outside this header, so the caller supplies it through `R`.
pub trait FederatedLoginTimeout {
    /// The result that a request gives when its timer fires.
    fn timeout() -> Self;
}

/// `WebContents::FromRenderFrameHost(GetOpener())`: the `WebContents` that
/// opened `web_contents`, or `None`.
pub trait OpenerLookup<Id> {
    /// The opener of `web_contents`, if it has one and it is a `WebContents`.
    fn opener_of(&self, web_contents: Id) -> Option<Id>;
}

/// The one-shot timer of each request (`base::OneShotTimer` in the C++).
pub trait RequestTimeouts<Id> {
    /// Arms the timer of the request of `web_contents` to fire after `delay`.
    /// When it fires, the embedder calls
    /// [`FederatedEmbedderLoginRequests::on_timeout`] with `web_contents`.
    fn start(&mut self, web_contents: Id, delay: TimeDelta);

    /// Disarms the timer of `web_contents`. Does nothing if it has fired.
    fn stop(&mut self, web_contents: Id);
}

/// A `base::OnceClosureList`: the callbacks run once, in the order they were
/// added, when the list is notified, and the notification empties it.
#[derive(Default)]
struct CompletionList {
    next_id: u64,
    entries: Vec<(u64, Box<dyn FnOnce()>)>,
}

/// `base::CallbackListSubscription`. Dropping it removes its callback from the
/// list, if the list still exists and the callback has not run yet.
#[must_use]
pub struct CompletionSubscription {
    list: Weak<RefCell<CompletionList>>,
    id: u64,
}

impl Drop for CompletionSubscription {
    fn drop(&mut self) {
        let Some(list) = self.list.upgrade() else {
            return;
        };
        // Taken out of the list first, so that dropping a callback that holds a
        // subscription of the same list cannot find the list borrowed.
        let removed: Vec<(u64, Box<dyn FnOnce()>)> = {
            let mut list = list.borrow_mut();
            let id = self.id;
            list.entries.extract_if(.., |entry| entry.0 == id).collect()
        };
        drop(removed);
    }
}

/// `FederatedEmbedderLoginRequest`. `R` is the `FederatedLoginResult` enum.
///
/// The constructor of the C++ class also starts the timeout timer. That is done
/// by [`FederatedEmbedderLoginRequests::set`], which owns the timers.
pub struct FederatedEmbedderLoginRequest<R> {
    idp_origin: Origin,
    account_id: String,
    on_federated_result_received_callback: Option<Box<dyn FnOnce(R)>>,
    completion_callbacks: Rc<RefCell<CompletionList>>,
}

impl<R> FederatedEmbedderLoginRequest<R> {
    /// The constructor. `callback` runs once with the result.
    pub fn new(idp_origin: Origin, account_id: String, callback: Box<dyn FnOnce(R)>) -> Self {
        Self {
            idp_origin,
            account_id,
            on_federated_result_received_callback: Some(callback),
            completion_callbacks: Rc::new(RefCell::new(CompletionList::default())),
        }
    }

    /// `idp_origin()`.
    pub fn idp_origin(&self) -> &Origin {
        &self.idp_origin
    }

    /// `account_id()`.
    pub fn account_id(&self) -> &str {
        &self.account_id
    }

    /// `OnFederatedResultReceived(result)`, without the removal that the C++
    /// does after it. The callback runs once. Use
    /// [`FederatedEmbedderLoginRequests::on_federated_result_received`], which
    /// also removes the request.
    pub fn on_federated_result_received(&mut self, result: R) {
        if let Some(callback) = self.on_federated_result_received_callback.take() {
            callback(result);
        }
    }

    /// `RegisterCompletion(callback)`: `callback` runs when the request is
    /// removed. Dropping the subscription cancels it.
    pub fn register_completion(&self, callback: Box<dyn FnOnce()>) -> CompletionSubscription {
        let mut list = self.completion_callbacks.borrow_mut();
        let id = list.next_id;
        list.next_id += 1;
        list.entries.push((id, callback));
        CompletionSubscription {
            list: Rc::downgrade(&self.completion_callbacks),
            id,
        }
    }

    /// `WillBeDestroyed()`: runs the completion callbacks, in order, and empties
    /// the list.
    fn will_be_destroyed(&self) {
        // The borrow ends before the callbacks run, since they may register or
        // cancel completions.
        let entries = std::mem::take(&mut self.completion_callbacks.borrow_mut().entries);
        for (_, callback) in entries {
            callback();
        }
    }
}

impl<R> Drop for FederatedEmbedderLoginRequest<R> {
    /// `~FederatedEmbedderLoginRequest()`: `CHECK(completion_callbacks_.empty())`.
    ///
    /// # Panics
    ///
    /// Panics if a completion callback is still registered. The removal of the
    /// request notifies them first, so this does not happen on that path.
    fn drop(&mut self) {
        assert!(
            self.completion_callbacks.borrow().entries.is_empty(),
            "FederatedEmbedderLoginRequest dropped with completion callbacks"
        );
    }
}

/// The requests of all `WebContents`: the static functions `Set`, `Get` and
/// `Remove` of the C++ class, with the per-`WebContents` user data.
pub struct FederatedEmbedderLoginRequests<Id, R> {
    requests: HashMap<Id, FederatedEmbedderLoginRequest<R>>,
    timeouts: Box<dyn RequestTimeouts<Id>>,
}

impl<Id: Copy + Eq + Hash, R> FederatedEmbedderLoginRequests<Id, R> {
    /// Creates an empty set of requests. `timeouts` arms the timer of each
    /// request.
    pub fn new(timeouts: Box<dyn RequestTimeouts<Id>>) -> Self {
        Self {
            requests: HashMap::new(),
            timeouts,
        }
    }

    /// `FederatedEmbedderLoginRequest::Set`: replaces the request of
    /// `web_contents` with a new one, and starts its timeout.
    pub fn set(
        &mut self,
        web_contents: Id,
        idp_origin: Origin,
        account_id: String,
        callback: Box<dyn FnOnce(R)>,
    ) {
        self.remove(Some(web_contents));
        self.requests.insert(
            web_contents,
            FederatedEmbedderLoginRequest::new(idp_origin, account_id, callback),
        );
        self.timeouts.start(web_contents, REQUEST_TIMEOUT);
    }

    /// `FederatedEmbedderLoginRequest::Remove`. Does nothing for `None`.
    pub fn remove(&mut self, web_contents: Option<Id>) {
        if let Some(web_contents) = web_contents {
            self.unset(web_contents);
        }
    }

    /// `Unset()`: removes the request of `web_contents`, runs its completion
    /// callbacks, and disarms its timer. The C++ notifies the callbacks before
    /// it removes the user data. Here the request is already out of the map when
    /// they run, since they cannot reach the map through `self` in any case.
    fn unset(&mut self, web_contents: Id) {
        let Some(request) = self.requests.remove(&web_contents) else {
            return;
        };
        request.will_be_destroyed();
        self.timeouts.stop(web_contents);
    }

    /// `FederatedEmbedderLoginRequest::Get`: the request of `web_contents`, or of
    /// the nearest opener that has one. Each `WebContents` is visited once, so an
    /// opener cycle ends the search.
    pub fn get(
        &mut self,
        web_contents: Option<Id>,
        openers: &dyn OpenerLookup<Id>,
    ) -> Option<&mut FederatedEmbedderLoginRequest<R>> {
        let mut visited = HashSet::new();
        let mut current = web_contents;
        let mut found = None;
        while let Some(id) = current {
            if !visited.insert(id) {
                return None;
            }
            if self.requests.contains_key(&id) {
                found = Some(id);
                break;
            }
            current = openers.opener_of(id);
        }
        found.and_then(|id| self.requests.get_mut(&id))
    }

    /// Whether `web_contents` has a request of its own. Does not look at openers.
    pub fn contains(&self, web_contents: Id) -> bool {
        self.requests.contains_key(&web_contents)
    }

    /// `WebContentsDestroyed()`: the request ends with its `WebContents`, so
    /// its completion callbacks run and it is removed.
    pub fn web_contents_destroyed(&mut self, web_contents: Id) {
        self.unset(web_contents);
    }

    /// `OnFederatedResultReceived(result)` followed by the removal of the request.
    /// Does nothing for a `WebContents` without a request.
    pub fn on_federated_result_received(&mut self, web_contents: Id, result: R) {
        if let Some(request) = self.requests.get_mut(&web_contents) {
            request.on_federated_result_received(result);
        }
        self.unset(web_contents);
    }
}

impl<Id: Copy + Eq + Hash, R: FederatedLoginTimeout> FederatedEmbedderLoginRequests<Id, R> {
    /// `OnTimeout()`: the embedder calls this when the timer of `web_contents`
    /// fires. The callback gets the timeout result, then the request is removed.
    pub fn on_timeout(&mut self, web_contents: Id) {
        if let Some(request) = self.requests.get_mut(&web_contents) {
            request.on_federated_result_received(R::timeout());
        }
        self.unset(web_contents);
    }
}
