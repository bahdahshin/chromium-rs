// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `DriveFsSearch`: starts search queries to DriveFS, and remembers when the
//! "shared with me" results were last fetched from the cloud.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::time::{Clock, Time, TimeDelta};

use crate::file_error::FileError;
use crate::mojom::{QueryItem, QueryParameters, QuerySource};
use crate::search_query::DriveFsSearchQuery;
use crate::search_query::{PageCallback, SearchQueryRemote};
use crate::search_query_delegate::DriveFsSearchQueryDelegate;

/// How long a "shared with me" response stays cached.
const QUERY_CACHE_TTL: TimeDelta = TimeDelta::from_minutes(5);

/// What `DriveFsSearch` needs from DriveFS: the `StartSearchQuery` call. The
/// returned remote is the end the query talks through.
pub trait DriveFsSearchBackend {
    fn start_search_query(&mut self, params: QueryParameters) -> Box<dyn SearchQueryRemote>;
}

/// Whether the network is offline. Stands in for `NetworkConnectionTracker`.
pub trait NetworkConnectionStatus {
    fn is_offline(&self) -> bool;
}

struct Inner {
    drivefs: Box<dyn DriveFsSearchBackend>,
    network: Box<dyn NetworkConnectionStatus>,
    clock: Rc<dyn Clock>,
    last_shared_with_me_response: Time,
}

impl DriveFsSearchQueryDelegate for Inner {
    fn is_offline(&mut self) -> bool {
        self.network.is_offline()
    }

    fn update_last_shared_with_me_response(&mut self) {
        self.last_shared_with_me_response = self.clock.now();
    }

    fn within_query_cache_ttl(&mut self) -> bool {
        self.clock.now() - self.last_shared_with_me_response <= QUERY_CACHE_TTL
    }

    fn start_mojo_search_query(
        &mut self,
        query_params: QueryParameters,
    ) -> Box<dyn SearchQueryRemote> {
        self.drivefs.start_search_query(query_params)
    }
}

/// Handles search queries to DriveFS. The queries hold this object only weakly.
pub struct DriveFsSearch {
    inner: Rc<RefCell<Inner>>,
}

impl DriveFsSearch {
    pub fn new(
        drivefs: Box<dyn DriveFsSearchBackend>,
        network: Box<dyn NetworkConnectionStatus>,
        clock: Rc<dyn Clock>,
    ) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                drivefs,
                network,
                clock,
                last_shared_with_me_response: Time::default(),
            })),
        }
    }

    /// Starts a new query, but does not ask for a page. The query can be
    /// dropped at any time to stop any page requests in flight.
    pub fn create_query(&self, params: QueryParameters) -> DriveFsSearchQuery {
        let delegate: Rc<RefCell<dyn DriveFsSearchQueryDelegate>> = self.inner.clone();
        DriveFsSearchQuery::new(Rc::downgrade(&delegate), params)
    }

    /// Starts a query and asks for its first page. Returns whether the query
    /// runs locally or in the cloud. The query is kept alive until its first
    /// page has been delivered to `callback`.
    pub fn perform_search(&self, params: QueryParameters, callback: PageCallback) -> QuerySource {
        let query = self.create_query(params);
        let source = query.source();
        query.into_get_next_page(callback);
        source
    }
}

/// The error and items of one page, as a search callback receives them.
pub type SearchPage = (FileError, Option<Vec<QueryItem>>);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file_path::FilePath;
    use crate::mojom::{CanPinStatus, FileMetadata, ItemType};
    use chromium_base::time::TestClock;
    use std::collections::VecDeque;

    use crate::search_query::PageReply;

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

    /// Records each `StartSearchQuery` call, with the server that answers it.
    #[derive(Default)]
    struct FakeDriveFsState {
        started: Vec<(QueryParameters, Rc<RefCell<FakeServer>>)>,
        /// Whether the next start is never bound, so its remote disconnects.
        disconnect_next: bool,
    }

    struct FakeDriveFs(Rc<RefCell<FakeDriveFsState>>);

    impl DriveFsSearchBackend for FakeDriveFs {
        fn start_search_query(&mut self, params: QueryParameters) -> Box<dyn SearchQueryRemote> {
            let mut state = self.0.borrow_mut();
            if std::mem::take(&mut state.disconnect_next) {
                struct Disconnected;
                impl SearchQueryRemote for Disconnected {
                    fn get_next_page(&mut self, reply: PageReply) {
                        drop(reply);
                    }
                }
                return Box::new(Disconnected);
            }
            let server = Rc::new(RefCell::new(FakeServer::default()));
            state.started.push((params, Rc::clone(&server)));
            Box::new(FakeRemote { server })
        }
    }

    struct FakeNetwork(Rc<RefCell<bool>>);

    impl NetworkConnectionStatus for FakeNetwork {
        fn is_offline(&self) -> bool {
            *self.0.borrow()
        }
    }

    struct Fixture {
        search: DriveFsSearch,
        drivefs: Rc<RefCell<FakeDriveFsState>>,
        offline: Rc<RefCell<bool>>,
        clock: TestClock,
    }

    impl Fixture {
        fn new() -> Self {
            let drivefs = Rc::new(RefCell::new(FakeDriveFsState::default()));
            let offline = Rc::new(RefCell::new(false));
            let clock = TestClock::default();
            let search = DriveFsSearch::new(
                Box::new(FakeDriveFs(Rc::clone(&drivefs))),
                Box::new(FakeNetwork(Rc::clone(&offline))),
                Rc::new(clock.clone()),
            );
            Self {
                search,
                drivefs,
                offline,
                clock,
            }
        }

        /// The server that answers the nth started query.
        fn server(&self, index: usize) -> Rc<RefCell<FakeServer>> {
            Rc::clone(&self.drivefs.borrow().started[index].1)
        }

        /// The parameters of the nth started query.
        fn started(&self, index: usize) -> QueryParameters {
            self.drivefs.borrow().started[index].0.clone()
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

    /// The callback a test passes to `perform_search`. It records that it ran,
    /// and the page it received.
    fn recording_callback() -> (Rc<RefCell<Option<SearchPage>>>, PageCallback) {
        let slot = Rc::new(RefCell::new(None));
        let writer = Rc::clone(&slot);
        (
            slot,
            Box::new(move |error, items| {
                *writer.borrow_mut() = Some((error, items));
            }),
        )
    }

    fn query(source: QuerySource, text: Option<&str>, shared: bool) -> QueryParameters {
        QueryParameters {
            query_source: source,
            text_content: text.map(str::to_owned),
            shared_with_me: shared,
            ..QueryParameters::default()
        }
    }

    #[test]
    fn search() {
        let fixture = Fixture::new();
        let (slot, callback) = recording_callback();
        let source = fixture
            .search
            .perform_search(query(QuerySource::LocalOnly, None, false), callback);
        assert_eq!(source, QuerySource::LocalOnly);
        assert_eq!(fixture.started(0).query_source, QuerySource::LocalOnly);

        fixture
            .server(0)
            .borrow_mut()
            .take_callback()
            .run(FileError::Ok, Some(populate(3)));
        let (error, items) = slot.borrow_mut().take().expect("the callback ran");
        assert_eq!(error, FileError::Ok);
        assert_eq!(items.map(|v| v.len()), Some(3));
    }

    #[test]
    fn search_fail() {
        let fixture = Fixture::new();
        let (slot, callback) = recording_callback();
        let source = fixture
            .search
            .perform_search(query(QuerySource::CloudOnly, None, false), callback);
        assert_eq!(source, QuerySource::CloudOnly);

        fixture
            .server(0)
            .borrow_mut()
            .take_callback()
            .run(FileError::AccessDenied, None);
        let (error, _) = slot.borrow_mut().take().expect("the callback ran");
        assert_eq!(error, FileError::AccessDenied);
    }

    #[test]
    fn search_online_to_offline() {
        let fixture = Fixture::new();
        *fixture.offline.borrow_mut() = true;
        let (slot, callback) = recording_callback();
        let source = fixture
            .search
            .perform_search(query(QuerySource::CloudOnly, None, false), callback);
        assert_eq!(source, QuerySource::LocalOnly);
        assert_eq!(fixture.started(0).query_source, QuerySource::LocalOnly);

        fixture
            .server(0)
            .borrow_mut()
            .take_callback()
            .run(FileError::Ok, Some(populate(3)));
        let (error, _) = slot.borrow_mut().take().expect("the callback ran");
        assert_eq!(error, FileError::Ok);
    }

    #[test]
    fn search_online_to_offline_fallback() {
        let fixture = Fixture::new();
        let (slot, callback) = recording_callback();
        let source = fixture.search.perform_search(
            query(QuerySource::CloudOnly, Some("foobar"), false),
            callback,
        );
        assert_eq!(source, QuerySource::CloudOnly);
        assert_eq!(fixture.started(0).text_content.as_deref(), Some("foobar"));

        fixture
            .server(0)
            .borrow_mut()
            .take_callback()
            .run(FileError::NoConnection, None);
        let retry = fixture.started(1);
        assert_eq!(retry.query_source, QuerySource::LocalOnly);
        assert_eq!(retry.title.as_deref(), Some("foobar"));
        assert_eq!(retry.text_content, None);

        fixture
            .server(1)
            .borrow_mut()
            .take_callback()
            .run(FileError::Ok, Some(populate(3)));
        let (error, _) = slot.borrow_mut().take().expect("the callback ran");
        assert_eq!(error, FileError::Ok);
    }

    #[test]
    fn search_shared_with_me_caching() {
        let fixture = Fixture::new();

        let (slot, callback) = recording_callback();
        let source = fixture
            .search
            .perform_search(query(QuerySource::CloudOnly, None, true), callback);
        assert_eq!(source, QuerySource::CloudOnly);
        fixture
            .server(0)
            .borrow_mut()
            .take_callback()
            .run(FileError::Ok, Some(populate(3)));
        assert_eq!(slot.borrow_mut().take().map(|p| p.0), Some(FileError::Ok));

        // The cached response is used for the next query, which is local.
        let (slot, callback) = recording_callback();
        let source = fixture
            .search
            .perform_search(query(QuerySource::CloudOnly, None, true), callback);
        assert_eq!(source, QuerySource::LocalOnly);
        assert_eq!(fixture.started(1).query_source, QuerySource::LocalOnly);
        fixture
            .server(1)
            .borrow_mut()
            .take_callback()
            .run(FileError::Ok, Some(populate(3)));
        assert_eq!(slot.borrow_mut().take().map(|p| p.0), Some(FileError::Ok));

        // Time has passed, so the cache is no longer used.
        fixture.clock.advance(TimeDelta::from_hours(1));
        let (slot, callback) = recording_callback();
        let source = fixture
            .search
            .perform_search(query(QuerySource::CloudOnly, None, true), callback);
        assert_eq!(source, QuerySource::CloudOnly);
        fixture
            .server(2)
            .borrow_mut()
            .take_callback()
            .run(FileError::Ok, Some(populate(3)));
        assert_eq!(slot.borrow_mut().take().map(|p| p.0), Some(FileError::Ok));
    }

    #[test]
    fn search_no_error_caching() {
        let fixture = Fixture::new();

        let (slot, callback) = recording_callback();
        let source = fixture
            .search
            .perform_search(query(QuerySource::CloudOnly, None, true), callback);
        assert_eq!(source, QuerySource::CloudOnly);
        fixture
            .server(0)
            .borrow_mut()
            .take_callback()
            .run(FileError::Failed, None);
        assert_eq!(
            slot.borrow_mut().take().map(|p| p.0),
            Some(FileError::Failed)
        );

        // The failed call did not cache anything, so this one goes to the cloud.
        let (slot, callback) = recording_callback();
        let source = fixture
            .search
            .perform_search(query(QuerySource::CloudOnly, None, true), callback);
        assert_eq!(source, QuerySource::CloudOnly);
        fixture
            .server(1)
            .borrow_mut()
            .take_callback()
            .run(FileError::Ok, Some(populate(3)));
        assert_eq!(slot.borrow_mut().take().map(|p| p.0), Some(FileError::Ok));
    }

    #[test]
    fn search_search_query_remote_disconnected() {
        let fixture = Fixture::new();
        let (slot, callback) = recording_callback();
        let source = fixture
            .search
            .perform_search(query(QuerySource::CloudOnly, None, false), callback);
        assert_eq!(source, QuerySource::CloudOnly);

        // Dropping the server's pending replies disconnects the query.
        fixture.server(0).borrow_mut().pending.clear();
        let (error, items) = slot.borrow_mut().take().expect("the callback ran");
        assert_eq!(error, FileError::Abort);
        assert_eq!(items, None);
    }

    #[test]
    fn disconnected_start_fails_at_once() {
        let fixture = Fixture::new();
        fixture.drivefs.borrow_mut().disconnect_next = true;
        let (slot, callback) = recording_callback();
        fixture
            .search
            .perform_search(query(QuerySource::CloudOnly, None, false), callback);
        let (error, _) = slot.borrow_mut().take().expect("the callback ran");
        assert_eq!(error, FileError::Abort);
    }
}
