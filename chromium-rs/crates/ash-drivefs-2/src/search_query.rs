// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `DriveFsSearchQuery`: one search query to DriveFS, which falls back to a
//! local query when the device is offline.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use crate::file_error::{is_file_error_ok, FileError};
use crate::mojom::{QueryItem, QueryParameters, QuerySource};
use crate::search_query_delegate::DriveFsSearchQueryDelegate;

/// The callback that receives one page of a query: an error and, when there
/// is no error, the items of the page.
pub type PageCallback = Box<dyn FnOnce(FileError, Option<Vec<QueryItem>>)>;

/// The reply to one `GetNextPage` call on a remote.
///
/// This stands in for the callback that `mojo::WrapCallbackWithDefaultInvokeIfNotRun`
/// wraps. If the reply is dropped without being run, for example because the
/// remote was reset or disconnected, it runs with `FileError::Abort` and no
/// items. So the caller's callback is always run, unless the query itself has
/// been dropped first.
pub struct PageReply {
    callback: Option<PageCallback>,
}

impl PageReply {
    pub fn new(callback: PageCallback) -> Self {
        Self {
            callback: Some(callback),
        }
    }

    /// Delivers the reply the remote received from DriveFS.
    pub fn run(mut self, error: FileError, items: Option<Vec<QueryItem>>) {
        if let Some(callback) = self.callback.take() {
            callback(error, items);
        }
    }
}

impl Drop for PageReply {
    fn drop(&mut self) {
        if let Some(callback) = self.callback.take() {
            callback(FileError::Abort, None);
        }
    }
}

/// The remote end of a search query: a connection to `mojom::SearchQuery`.
pub trait SearchQueryRemote {
    /// Asks for the next page. The remote gives the answer to `reply` later.
    /// It must either run `reply` or drop it.
    fn get_next_page(&mut self, reply: PageReply);
}

struct Inner {
    /// Whether this query has ever returned a page from `GetNextPage`. Used to
    /// decide whether to retry as an offline query.
    first_page_returned: bool,
    /// Weak, so a query does not keep its delegate alive.
    delegate: Weak<RefCell<dyn DriveFsSearchQueryDelegate>>,
    query: QueryParameters,
    /// `None` when the query has no remote, such as when the delegate was
    /// already gone in `init`.
    remote: Option<Box<dyn SearchQueryRemote>>,
    /// Counts the calls to `init`. Lets `get_next_page` tell whether its remote
    /// was replaced while a reply was being delivered.
    generation: u64,
}

/// A single search query to DriveFS. Dropping it stops any searches in flight.
pub struct DriveFsSearchQuery {
    inner: Rc<RefCell<Inner>>,
}

impl DriveFsSearchQuery {
    pub fn new(
        delegate: Weak<RefCell<dyn DriveFsSearchQueryDelegate>>,
        query: QueryParameters,
    ) -> Self {
        let inner = Rc::new(RefCell::new(Inner {
            first_page_returned: false,
            delegate,
            query,
            remote: None,
            generation: 0,
        }));
        init(&inner);
        Self { inner }
    }

    /// The source of the query. It can change after construction, when the
    /// query falls back to a local search.
    pub fn source(&self) -> QuerySource {
        self.inner.borrow().query.query_source
    }

    /// Asks for the next page. `callback` is always called, unless the
    /// query is dropped first.
    pub fn get_next_page(&self, callback: PageCallback) {
        get_next_page(&self.inner, callback);
    }

    /// Asks for the next page and keeps the query alive until the page has
    /// been delivered. Used for searches that the caller does not hold on to.
    pub fn into_get_next_page(self, callback: PageCallback) {
        let keep_alive = Rc::clone(&self.inner);
        get_next_page(
            &self.inner,
            Box::new(move |error, items| {
                callback(error, items);
                drop(keep_alive);
            }),
        );
    }
}

/// `IsCloudSharedWithMeQuery`: the only query whose result is cached.
fn is_cloud_shared_with_me(query: &QueryParameters) -> bool {
    query.query_source == QuerySource::CloudOnly
        && query.shared_with_me
        && query.text_content.is_none()
        && query.title.is_none()
}

/// Adjusts the query for an offline search. Does not start a new remote.
fn adjust_query_for_offline(query: &mut QueryParameters) {
    query.query_source = QuerySource::LocalOnly;
    // Full-text searches are not supported offline, so the text is searched as
    // the title instead. The old title is dropped, as in the C++ swap.
    if let Some(text) = query.text_content.take() {
        query.title = Some(text);
    }
}

/// Sets up the remote from the query and the offline status. Can be called
/// again to replace the remote.
fn init(this: &Rc<RefCell<Inner>>) {
    // Drop the old remote before borrowing again. Dropping it can run a reply
    // that borrows this query.
    let old_remote = {
        let mut inner = this.borrow_mut();
        inner.generation += 1;
        inner.remote.take()
    };
    drop(old_remote);

    let delegate = this.borrow().delegate.upgrade();
    let Some(delegate) = delegate else {
        return;
    };
    let mut delegate = delegate.borrow_mut();

    // The only cacheable query is 'shared with me'.
    let shared_with_me = is_cloud_shared_with_me(&this.borrow().query);
    if shared_with_me && delegate.within_query_cache_ttl() {
        this.borrow_mut().query.query_source = QuerySource::LocalOnly;
    }

    let offline = delegate.is_offline();
    let source = this.borrow().query.query_source;
    if offline && source != QuerySource::LocalOnly {
        // No point trying a cloud query if we know we are offline.
        adjust_query_for_offline(&mut this.borrow_mut().query);
    }

    let params = this.borrow().query.clone();
    let remote = delegate.start_mojo_search_query(params);
    this.borrow_mut().remote = Some(remote);
}

fn get_next_page(this: &Rc<RefCell<Inner>>, callback: PageCallback) {
    // Take the remote out while it is asked. A reply can be delivered during
    // the call, for example when the remote is disconnected, and that reply
    // borrows this query.
    let (remote, generation) = {
        let mut inner = this.borrow_mut();
        (inner.remote.take(), inner.generation)
    };
    let Some(mut remote) = remote else {
        // The remote is not bound, so this page fails at once.
        on_get_next_page(this, callback, FileError::Abort, None);
        return;
    };
    let weak = Rc::downgrade(this);
    remote.get_next_page(PageReply::new(Box::new(move |error, items| {
        // If the query is gone, the callback is dropped without running.
        if let Some(this) = weak.upgrade() {
            on_get_next_page(&this, callback, error, items);
        }
    })));
    // Keep the remote only if `init` has not replaced it meanwhile.
    let mut inner = this.borrow_mut();
    if inner.generation == generation {
        inner.remote = Some(remote);
    }
}

fn on_get_next_page(
    this: &Rc<RefCell<Inner>>,
    callback: PageCallback,
    error: FileError,
    items: Option<Vec<QueryItem>>,
) {
    let retry = {
        let inner = this.borrow();
        !inner.first_page_returned
            && error == FileError::NoConnection
            && inner.query.query_source != QuerySource::LocalOnly
    };
    if retry {
        // Retry as an offline query, but only if no page has come back yet.
        adjust_query_for_offline(&mut this.borrow_mut().query);
        init(this);
        get_next_page(this, callback);
        return;
    }

    let delegate = this.borrow().delegate.upgrade();
    if let Some(delegate) = delegate {
        let shared_with_me = is_cloud_shared_with_me(&this.borrow().query);
        if error == FileError::Ok && shared_with_me {
            // DriveFS should now have the required info cached.
            delegate.borrow_mut().update_last_shared_with_me_response();
        }
    }

    if is_file_error_ok(error) {
        this.borrow_mut().first_page_returned = true;
    }
    callback(error, items);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file_path::FilePath;
    use crate::mojom::{CanPinStatus, FileMetadata, ItemType};
    use std::collections::VecDeque;

    /// The server side of a fake remote. It holds the replies it is given, so
    /// that a test can run them, or drop them to disconnect.
    #[derive(Default)]
    struct FakeServer {
        pending: VecDeque<PageReply>,
    }

    impl FakeServer {
        fn take_callback(&mut self) -> PageReply {
            self.pending.pop_front().expect("a pending GetNextPage")
        }
    }

    struct FakeRemote {
        server: Rc<RefCell<FakeServer>>,
    }

    impl SearchQueryRemote for FakeRemote {
        fn get_next_page(&mut self, reply: PageReply) {
            self.server.borrow_mut().pending.push_back(reply);
        }
    }

    /// A remote whose receiver was never bound. Every page fails at once with
    /// Abort, as a disconnected pipe does.
    struct DisconnectedRemote;

    impl SearchQueryRemote for DisconnectedRemote {
        fn get_next_page(&mut self, reply: PageReply) {
            drop(reply);
        }
    }

    #[derive(Default)]
    struct MockDelegate {
        offline: bool,
        within_ttl: bool,
        /// Whether every start is a disconnected remote, as with a no-op
        /// `StartSearchQuery`.
        disconnect_all: bool,
        shared_updates: usize,
        started: Vec<QueryParameters>,
        servers: Vec<Rc<RefCell<FakeServer>>>,
    }

    impl DriveFsSearchQueryDelegate for MockDelegate {
        fn is_offline(&mut self) -> bool {
            self.offline
        }
        fn update_last_shared_with_me_response(&mut self) {
            self.shared_updates += 1;
        }
        fn within_query_cache_ttl(&mut self) -> bool {
            self.within_ttl
        }
        fn start_mojo_search_query(
            &mut self,
            query_params: QueryParameters,
        ) -> Box<dyn SearchQueryRemote> {
            self.started.push(query_params);
            if self.disconnect_all {
                return Box::new(DisconnectedRemote);
            }
            let server = Rc::new(RefCell::new(FakeServer::default()));
            self.servers.push(Rc::clone(&server));
            Box::new(FakeRemote { server })
        }
    }

    /// Holds the delegate the way its owner does, and hands out the weak
    /// handle that a query takes.
    struct Owner {
        delegate: Rc<RefCell<MockDelegate>>,
    }

    impl Owner {
        fn new(delegate: MockDelegate) -> Self {
            Self {
                delegate: Rc::new(RefCell::new(delegate)),
            }
        }

        fn weak(&self) -> Weak<RefCell<dyn DriveFsSearchQueryDelegate>> {
            let shared: Rc<RefCell<dyn DriveFsSearchQueryDelegate>> = self.delegate.clone();
            Rc::downgrade(&shared)
        }

        /// The server of the nth remote this delegate started.
        fn server(&self, index: usize) -> Rc<RefCell<FakeServer>> {
            Rc::clone(&self.delegate.borrow().servers[index])
        }
    }

    fn populate(count: usize) -> Vec<QueryItem> {
        (0..count)
            .map(|_| QueryItem {
                metadata: FileMetadata {
                    item_type: ItemType::File,
                    size: 0,
                    available_offline: false,
                    pinned: false,
                    trashed: false,
                    stable_id: 0,
                    can_pin: CanPinStatus::Ok,
                    shortcut_details: None,
                },
                path: FilePath::new("/root/file"),
            })
            .collect()
    }

    fn params(source: QuerySource) -> QueryParameters {
        QueryParameters {
            query_source: source,
            ..QueryParameters::default()
        }
    }

    fn foobar(source: QuerySource) -> QueryParameters {
        QueryParameters {
            query_source: source,
            text_content: Some("foobar".to_owned()),
            ..QueryParameters::default()
        }
    }

    type Answer = Rc<RefCell<Option<(FileError, Option<Vec<QueryItem>>)>>>;

    /// Returns the slot that receives the next page, and the callback that
    /// fills it. This plays the role of `TestFuture`.
    fn next_page_future() -> (Answer, PageCallback) {
        let slot: Answer = Rc::new(RefCell::new(None));
        let writer = Rc::clone(&slot);
        (
            slot,
            Box::new(move |error, items| {
                *writer.borrow_mut() = Some((error, items));
            }),
        )
    }

    fn take(slot: &Answer) -> (FileError, Option<Vec<QueryItem>>) {
        slot.borrow_mut().take().expect("the page callback ran")
    }

    fn count(items: &Option<Vec<QueryItem>>) -> Option<usize> {
        items.as_ref().map(Vec::len)
    }

    #[test]
    fn search() {
        let owner = Owner::new(MockDelegate::default());
        let query = DriveFsSearchQuery::new(owner.weak(), params(QuerySource::LocalOnly));
        assert_eq!(query.source(), QuerySource::LocalOnly);

        let (slot, callback) = next_page_future();
        query.get_next_page(callback);
        owner
            .server(0)
            .borrow_mut()
            .take_callback()
            .run(FileError::Ok, Some(populate(3)));
        let (error, items) = take(&slot);
        assert_eq!(error, FileError::Ok);
        assert_eq!(count(&items), Some(3));
    }

    #[test]
    fn search_fail() {
        let owner = Owner::new(MockDelegate::default());
        let query = DriveFsSearchQuery::new(owner.weak(), params(QuerySource::CloudOnly));
        assert_eq!(query.source(), QuerySource::CloudOnly);

        let (slot, callback) = next_page_future();
        query.get_next_page(callback);
        owner
            .server(0)
            .borrow_mut()
            .take_callback()
            .run(FileError::AccessDenied, None);
        assert_eq!(take(&slot).0, FileError::AccessDenied);
    }

    #[test]
    fn search_with_multiple_pages() {
        let owner = Owner::new(MockDelegate::default());
        let query = DriveFsSearchQuery::new(owner.weak(), params(QuerySource::LocalOnly));
        assert_eq!(query.source(), QuerySource::LocalOnly);
        let server = owner.server(0);

        let pages = [
            (FileError::OkWithMoreResults, 3),
            (FileError::OkWithMoreResults, 3),
            (FileError::Ok, 1),
            (FileError::Ok, 0),
        ];
        for (error, size) in pages {
            let (slot, callback) = next_page_future();
            query.get_next_page(callback);
            server
                .borrow_mut()
                .take_callback()
                .run(error, Some(populate(size)));
            let (got_error, items) = take(&slot);
            assert_eq!(got_error, error);
            assert_eq!(count(&items), Some(size));
        }
    }

    #[test]
    fn online_to_offline() {
        let owner = Owner::new(MockDelegate {
            offline: true,
            ..MockDelegate::default()
        });
        let query = DriveFsSearchQuery::new(owner.weak(), params(QuerySource::CloudOnly));
        assert_eq!(query.source(), QuerySource::LocalOnly);
    }

    #[test]
    fn search_online_to_offline_fallback_first_page() {
        let owner = Owner::new(MockDelegate::default());
        let query = DriveFsSearchQuery::new(owner.weak(), foobar(QuerySource::CloudOnly));
        assert_eq!(query.source(), QuerySource::CloudOnly);

        let (slot, callback) = next_page_future();
        query.get_next_page(callback);
        owner
            .server(0)
            .borrow_mut()
            .take_callback()
            .run(FileError::NoConnection, None);

        // The retry is a local query, with the text searched as the title.
        assert_eq!(query.source(), QuerySource::LocalOnly);
        let retry = owner.delegate.borrow().started[1].clone();
        assert_eq!(retry.query_source, QuerySource::LocalOnly);
        assert_eq!(retry.title.as_deref(), Some("foobar"));

        owner
            .server(1)
            .borrow_mut()
            .take_callback()
            .run(FileError::Ok, Some(populate(3)));
        let (error, items) = take(&slot);
        assert_eq!(error, FileError::Ok);
        assert_eq!(count(&items), Some(3));
    }

    #[test]
    fn search_online_to_offline_fallback_first_page_abort_null_delegate() {
        let owner = Owner::new(MockDelegate::default());
        let query = DriveFsSearchQuery::new(owner.weak(), foobar(QuerySource::CloudOnly));
        assert_eq!(query.source(), QuerySource::CloudOnly);

        let (slot, callback) = next_page_future();
        query.get_next_page(callback);
        let reply = owner.server(0).borrow_mut().take_callback();

        // The delegate is gone, so the retry has no remote and fails.
        drop(owner);
        reply.run(FileError::NoConnection, None);

        let (error, items) = take(&slot);
        assert_eq!(error, FileError::Abort);
        assert_eq!(items, None);
        assert_eq!(query.source(), QuerySource::LocalOnly);
    }

    #[test]
    fn search_online_to_offline_fallback_first_page_abort_noop_start_search_query() {
        let owner = Owner::new(MockDelegate::default());
        let query = DriveFsSearchQuery::new(owner.weak(), foobar(QuerySource::CloudOnly));
        assert_eq!(query.source(), QuerySource::CloudOnly);

        // The local query that the retry starts is never bound.
        let (slot, callback) = next_page_future();
        query.get_next_page(callback);
        owner.delegate.borrow_mut().disconnect_all = true;
        owner
            .server(0)
            .borrow_mut()
            .take_callback()
            .run(FileError::NoConnection, None);

        let (error, items) = take(&slot);
        assert_eq!(error, FileError::Abort);
        assert_eq!(items, None);
        assert_eq!(query.source(), QuerySource::LocalOnly);
    }

    #[test]
    fn search_online_to_offline_fallback_first_page_abort_disconnected() {
        let owner = Owner::new(MockDelegate::default());
        let query = DriveFsSearchQuery::new(owner.weak(), foobar(QuerySource::CloudOnly));

        let (slot, callback) = next_page_future();
        query.get_next_page(callback);
        owner
            .server(0)
            .borrow_mut()
            .take_callback()
            .run(FileError::NoConnection, None);

        // The local query disconnects before it answers.
        let local = owner.server(1);
        let pending = local.borrow_mut().take_callback();
        drop(local);
        drop(pending);

        let (error, items) = take(&slot);
        assert_eq!(error, FileError::Abort);
        assert_eq!(items, None);
        assert_eq!(query.source(), QuerySource::LocalOnly);
    }

    #[test]
    fn search_online_to_offline_fallback_error_then_first_page() {
        let owner = Owner::new(MockDelegate::default());
        let query = DriveFsSearchQuery::new(owner.weak(), foobar(QuerySource::CloudOnly));

        let (slot, callback) = next_page_future();
        query.get_next_page(callback);
        owner
            .server(0)
            .borrow_mut()
            .take_callback()
            .run(FileError::InUse, None);
        let (error, items) = take(&slot);
        assert_eq!(error, FileError::InUse);
        assert_eq!(items, None);
        assert_eq!(query.source(), QuerySource::CloudOnly);

        // Only the first page can fall back, so this one tries again in the
        // cloud and then falls back.
        let (slot, callback) = next_page_future();
        query.get_next_page(callback);
        owner
            .server(0)
            .borrow_mut()
            .take_callback()
            .run(FileError::NoConnection, None);
        assert_eq!(query.source(), QuerySource::LocalOnly);

        owner
            .server(1)
            .borrow_mut()
            .take_callback()
            .run(FileError::Ok, Some(populate(3)));
        let (error, items) = take(&slot);
        assert_eq!(error, FileError::Ok);
        assert_eq!(count(&items), Some(3));
    }

    #[test]
    fn search_online_to_offline_fallback_error_then_first_page_abort_null_delegate() {
        let owner = Owner::new(MockDelegate::default());
        let query = DriveFsSearchQuery::new(owner.weak(), foobar(QuerySource::CloudOnly));

        let (slot, callback) = next_page_future();
        query.get_next_page(callback);
        owner
            .server(0)
            .borrow_mut()
            .take_callback()
            .run(FileError::InUse, None);
        let (error, _) = take(&slot);
        assert_eq!(error, FileError::InUse);
        assert_eq!(query.source(), QuerySource::CloudOnly);

        let (slot, callback) = next_page_future();
        query.get_next_page(callback);
        let reply = owner.server(0).borrow_mut().take_callback();
        drop(owner);
        reply.run(FileError::NoConnection, None);

        let (error, _) = take(&slot);
        assert_eq!(error, FileError::Abort);
        assert_eq!(query.source(), QuerySource::LocalOnly);
    }

    #[test]
    fn search_online_to_offline_fallback_error_then_first_page_abort_noop_start_search_query() {
        let owner = Owner::new(MockDelegate::default());
        let query = DriveFsSearchQuery::new(owner.weak(), foobar(QuerySource::CloudOnly));

        let (slot, callback) = next_page_future();
        query.get_next_page(callback);
        owner
            .server(0)
            .borrow_mut()
            .take_callback()
            .run(FileError::InUse, None);
        let (error, items) = take(&slot);
        assert_eq!(error, FileError::InUse);
        assert_eq!(items, None);
        assert_eq!(query.source(), QuerySource::CloudOnly);

        // The local query that the retry starts is never bound.
        let (slot, callback) = next_page_future();
        query.get_next_page(callback);
        owner.delegate.borrow_mut().disconnect_all = true;
        owner
            .server(0)
            .borrow_mut()
            .take_callback()
            .run(FileError::NoConnection, None);
        let (error, items) = take(&slot);
        assert_eq!(error, FileError::Abort);
        assert_eq!(items, None);
        assert_eq!(query.source(), QuerySource::LocalOnly);
    }

    #[test]
    fn search_online_to_offline_fallback_error_then_first_page_abort_disconnected() {
        let owner = Owner::new(MockDelegate::default());
        let query = DriveFsSearchQuery::new(owner.weak(), foobar(QuerySource::CloudOnly));

        let (slot, callback) = next_page_future();
        query.get_next_page(callback);
        owner
            .server(0)
            .borrow_mut()
            .take_callback()
            .run(FileError::InUse, None);
        let (error, items) = take(&slot);
        assert_eq!(error, FileError::InUse);
        assert_eq!(items, None);

        let (slot, callback) = next_page_future();
        query.get_next_page(callback);
        owner
            .server(0)
            .borrow_mut()
            .take_callback()
            .run(FileError::NoConnection, None);
        assert_eq!(query.source(), QuerySource::LocalOnly);

        // The local query disconnects before it answers.
        let local = owner.server(1);
        let pending = local.borrow_mut().take_callback();
        drop(local);
        drop(pending);
        let (error, items) = take(&slot);
        assert_eq!(error, FileError::Abort);
        assert_eq!(items, None);
    }

    #[test]
    fn online_search_does_not_fall_back_to_offline_after_first_page() {
        let owner = Owner::new(MockDelegate::default());
        let query = DriveFsSearchQuery::new(owner.weak(), foobar(QuerySource::CloudOnly));
        let server = owner.server(0);

        let (slot, callback) = next_page_future();
        query.get_next_page(callback);
        server
            .borrow_mut()
            .take_callback()
            .run(FileError::OkWithMoreResults, Some(populate(3)));
        let (error, items) = take(&slot);
        assert_eq!(error, FileError::OkWithMoreResults);
        assert_eq!(count(&items), Some(3));
        assert_eq!(query.source(), QuerySource::CloudOnly);

        let (slot, callback) = next_page_future();
        query.get_next_page(callback);
        server
            .borrow_mut()
            .take_callback()
            .run(FileError::NoConnection, None);
        let (error, items) = take(&slot);
        assert_eq!(error, FileError::NoConnection);
        assert_eq!(items, None);
    }

    #[test]
    fn shared_with_me_caching_within_ttl() {
        let owner = Owner::new(MockDelegate {
            within_ttl: true,
            ..MockDelegate::default()
        });
        let query = DriveFsSearchQuery::new(
            owner.weak(),
            QueryParameters {
                query_source: QuerySource::CloudOnly,
                shared_with_me: true,
                ..QueryParameters::default()
            },
        );
        assert_eq!(query.source(), QuerySource::LocalOnly);
        let started = owner.delegate.borrow().started[0].clone();
        assert_eq!(started.query_source, QuerySource::LocalOnly);
        assert!(started.shared_with_me);
    }

    #[test]
    fn shared_with_me_caching_not_within_ttl() {
        let owner = Owner::new(MockDelegate::default());
        let query = DriveFsSearchQuery::new(
            owner.weak(),
            QueryParameters {
                shared_with_me: true,
                ..QueryParameters::default()
            },
        );
        assert_eq!(query.source(), QuerySource::CloudOnly);
        let started = owner.delegate.borrow().started[0].clone();
        assert_eq!(started.query_source, QuerySource::CloudOnly);
        assert!(started.shared_with_me);
    }

    #[test]
    fn search_updates_last_share_with_me_response_on_success() {
        let owner = Owner::new(MockDelegate::default());
        let query = DriveFsSearchQuery::new(
            owner.weak(),
            QueryParameters {
                shared_with_me: true,
                ..QueryParameters::default()
            },
        );
        let (slot, callback) = next_page_future();
        query.get_next_page(callback);
        owner
            .server(0)
            .borrow_mut()
            .take_callback()
            .run(FileError::Ok, Some(populate(3)));
        let (error, items) = take(&slot);
        assert_eq!(error, FileError::Ok);
        assert_eq!(count(&items), Some(3));
        assert_eq!(owner.delegate.borrow().shared_updates, 1);
    }

    #[test]
    fn search_does_not_update_last_share_with_me_response_on_error() {
        let owner = Owner::new(MockDelegate::default());
        let query = DriveFsSearchQuery::new(
            owner.weak(),
            QueryParameters {
                shared_with_me: true,
                ..QueryParameters::default()
            },
        );
        let (slot, callback) = next_page_future();
        query.get_next_page(callback);
        owner
            .server(0)
            .borrow_mut()
            .take_callback()
            .run(FileError::Failed, None);
        assert_eq!(take(&slot).0, FileError::Failed);
        assert_eq!(owner.delegate.borrow().shared_updates, 0);
    }

    #[test]
    fn get_next_page_calls_callback_on_unbound_by_null_delegate() {
        let delegate: Weak<RefCell<dyn DriveFsSearchQueryDelegate>> =
            Weak::<RefCell<MockDelegate>>::new();
        let query = DriveFsSearchQuery::new(delegate, QueryParameters::default());

        let (slot, callback) = next_page_future();
        query.get_next_page(callback);
        let (error, items) = take(&slot);
        assert_eq!(error, FileError::Abort);
        assert_eq!(items, None);
    }

    #[test]
    fn get_next_page_calls_callback_on_unbound_by_noop_start_search_query() {
        let owner = Owner::new(MockDelegate {
            disconnect_all: true,
            ..MockDelegate::default()
        });
        let query = DriveFsSearchQuery::new(owner.weak(), QueryParameters::default());

        let (slot, callback) = next_page_future();
        query.get_next_page(callback);
        let (error, items) = take(&slot);
        assert_eq!(error, FileError::Abort);
        assert_eq!(items, None);
    }

    #[test]
    fn get_next_page_calls_callback_on_disconnect() {
        let owner = Owner::new(MockDelegate::default());
        let query = DriveFsSearchQuery::new(owner.weak(), params(QuerySource::LocalOnly));
        assert_eq!(query.source(), QuerySource::LocalOnly);

        let (slot, callback) = next_page_future();
        query.get_next_page(callback);
        // Dropping the server's pending replies disconnects the remote.
        owner.server(0).borrow_mut().pending.clear();
        let (error, items) = take(&slot);
        assert_eq!(error, FileError::Abort);
        assert_eq!(items, None);
    }
}
