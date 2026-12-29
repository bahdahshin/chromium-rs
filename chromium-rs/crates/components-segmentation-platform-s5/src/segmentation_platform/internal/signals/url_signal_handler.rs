// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/signals/url_signal_handler.{h,cc}`.
//!
//! The C++ object is held by raw pointers and weak pointers. Here the state
//! is shared with `Rc` and `RefCell`, and the pending history checks hold a
//! `Weak` reference, so a check whose handler was dropped does nothing, as a
//! C++ `WeakPtr` callback does.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use components_segmentation_platform_s2::internal::database::ukm_database::UkmDatabase;
use services_metrics_s1::ukm_source_id::SourceId;
use url_s2::gurl::GURL;

/// `UrlSignalHandler::FindCallback`: receives whether the URL was found in the
/// history, and the profile ID of the history.
pub type FindCallback = Box<dyn FnOnce(bool, &str)>;

/// `UrlSignalHandler::HistoryDelegate`: a delegate, usually one per
/// `HistoryService`, that checks on demand whether a URL is part of the history
/// database. The handler only holds delegates that are added and removed by
/// the caller.
pub trait HistoryDelegate {
    /// Fast check in the local cache for the given URL. It is only an
    /// optimization. Always returning false is a valid implementation.
    fn fast_check_url(&self, _url: &GURL) -> bool {
        false
    }

    /// Queries the history database to check whether `url` is part of it. The
    /// result is given to `callback`, which may run later.
    fn find_url_in_history(&self, url: &GURL, callback: FindCallback);

    /// The profile ID of the history.
    fn profile_id(&self) -> &str;
}

/// The state that the handler and its pending history checks share.
struct State {
    ukm_database: Rc<RefCell<dyn UkmDatabase>>,
    /// The history delegates, in the order they were added. C++ keeps them in a
    /// `flat_set` of pointers, so the order there depends on addresses.
    history_delegates: Vec<Rc<dyn HistoryDelegate>>,
    /// When true, the handler only does the fast check and skips the database
    /// checks. It is possible to miss URLs in the UKM database if this is true.
    /// Nothing sets it, as in C++.
    skip_history_db_check: bool,
}

impl Drop for State {
    fn drop(&mut self) {
        // C++ checks this in the destructor of the handler.
        debug_assert!(self.history_delegates.is_empty());
    }
}

/// `UrlSignalHandler`: the URL signals from the various sources go through this
/// handler before they are written to the database.
pub struct UrlSignalHandler {
    state: Rc<RefCell<State>>,
}

impl UrlSignalHandler {
    /// `UrlSignalHandler::UrlSignalHandler`.
    pub fn new(ukm_database: Rc<RefCell<dyn UkmDatabase>>) -> Self {
        UrlSignalHandler {
            state: Rc::new(RefCell::new(State {
                ukm_database,
                history_delegates: Vec::new(),
                skip_history_db_check: false,
            })),
        }
    }

    /// `UrlSignalHandler::OnUkmSourceUpdated`. Called by the UKM observer when
    /// the source URL of `source_id` is updated. The last URL of `urls` is
    /// checked. An empty list does nothing.
    pub fn on_ukm_source_updated(&self, source_id: SourceId, urls: &[GURL]) {
        let Some(url) = urls.last() else {
            return;
        };
        // Open in C++ (haileywang): add profile_id in here.
        let weak = Rc::downgrade(&self.state);
        let url_for_callback = url.clone();
        let callback: FindCallback = Box::new(move |in_history, profile_id| {
            on_checked_history(&weak, source_id, &url_for_callback, in_history, profile_id);
        });
        check_history_for_url(&self.state, url, callback);
    }

    /// `UrlSignalHandler::OnHistoryVisit`. Called by the history service when a
    /// visit is added for `url`. The URL stays in the history URL table until
    /// `on_urls_removed_from_history` removes it.
    pub fn on_history_visit(&self, url: &GURL, profile_id: &str) {
        self.state
            .borrow()
            .ukm_database
            .borrow_mut()
            .on_url_validated(url, profile_id);
    }

    /// `UrlSignalHandler::OnUrlsRemovedFromHistory`. Called when `urls` are
    /// removed from the history database.
    pub fn on_urls_removed_from_history(&self, urls: &[GURL], all_urls: bool) {
        self.state
            .borrow()
            .ukm_database
            .borrow_mut()
            .remove_urls(urls, all_urls);
    }

    /// `UrlSignalHandler::AddHistoryDelegate`. The delegate must not be added
    /// twice. In a release build a second add does nothing, as the `flat_set`
    /// of C++ does not store the same delegate twice.
    pub fn add_history_delegate(&self, history_delegate: Rc<dyn HistoryDelegate>) {
        let mut state = self.state.borrow_mut();
        let already_added = state
            .history_delegates
            .iter()
            .any(|delegate| Rc::ptr_eq(delegate, &history_delegate));
        debug_assert!(!already_added);
        if !already_added {
            state.history_delegates.push(history_delegate);
        }
    }

    /// `UrlSignalHandler::RemoveHistoryDelegate`. The delegate must have been
    /// added.
    pub fn remove_history_delegate(&self, history_delegate: &Rc<dyn HistoryDelegate>) {
        let mut state = self.state.borrow_mut();
        let position = state
            .history_delegates
            .iter()
            .position(|delegate| Rc::ptr_eq(delegate, history_delegate));
        debug_assert!(position.is_some());
        if let Some(index) = position {
            state.history_delegates.remove(index);
        }
    }
}

/// `UrlSignalHandler::CheckHistoryForUrl`. Checks each history delegate for
/// `url`, and calls `callback` with the result.
fn check_history_for_url(state: &Rc<RefCell<State>>, url: &GURL, callback: FindCallback) {
    // The delegates are copied out, so that no borrow is held while a delegate
    // runs. A delegate may call back into the handler.
    let (delegates, skip_history_db_check) = {
        let state = state.borrow();
        (state.history_delegates.clone(), state.skip_history_db_check)
    };
    for history_delegate in &delegates {
        if history_delegate.fast_check_url(url) {
            callback(true, history_delegate.profile_id());
            return;
        }
    }
    if skip_history_db_check {
        callback(false, "");
    } else {
        // Open in C++ (ssid): Add metrics on what percentage of URLs will be missed if
        // we do not do this check, and wait for notifications instead.
        continue_checking_history(&Rc::downgrade(state), url, Vec::new(), callback, false, "");
    }
}

/// `UrlSignalHandler::ContinueCheckingHistory`. Asks the delegates that are not
/// checked yet, one at a time. `delegates_checked` holds the delegates that
/// were already asked, and `callback` is called when the search ends.
fn continue_checking_history(
    state: &Weak<RefCell<State>>,
    url: &GURL,
    mut delegates_checked: Vec<Rc<dyn HistoryDelegate>>,
    callback: FindCallback,
    found: bool,
    profile_id: &str,
) {
    if found {
        callback(true, profile_id);
        return;
    }
    // Without the state, the callback is dropped and does not run, as C++
    // does for a WeakPtr that was invalidated.
    let Some(state_rc) = state.upgrade() else {
        return;
    };
    let next_delegate = {
        let state = state_rc.borrow();
        state
            .history_delegates
            .iter()
            .find(|delegate| {
                !delegates_checked
                    .iter()
                    .any(|checked| Rc::ptr_eq(checked, delegate))
            })
            .cloned()
    };
    drop(state_rc);
    if let Some(next_delegate) = next_delegate {
        delegates_checked.push(Rc::clone(&next_delegate));
        let weak = state.clone();
        let url_for_callback = url.clone();
        next_delegate.find_url_in_history(
            url,
            Box::new(move |found, profile_id| {
                continue_checking_history(
                    &weak,
                    &url_for_callback,
                    delegates_checked,
                    callback,
                    found,
                    profile_id,
                );
            }),
        );
        return;
    }
    callback(false, "");
}

/// `UrlSignalHandler::OnCheckedHistory`. Called when all the history delegates
/// were checked. The result is written to the UKM database.
fn on_checked_history(
    state: &Weak<RefCell<State>>,
    source_id: SourceId,
    url: &GURL,
    in_history: bool,
    profile_id: &str,
) {
    let Some(state) = state.upgrade() else {
        return;
    };
    debug_assert!(!in_history || !profile_id.is_empty());
    let ukm_database = Rc::clone(&state.borrow().ukm_database);
    ukm_database
        .borrow_mut()
        .update_url_for_ukm_source(source_id, url, in_history, profile_id);
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use chromium_base::time::Time;
    use chromium_mojom::services::metrics::public::mojom::ukm_interface::UkmEntry;
    use components_segmentation_platform_s1::internal::database::ukm_types::{
        CleanupItem, UmaMetricEntry,
    };
    use components_segmentation_platform_s2::internal::database::ukm_database::{
        QueryCallback, QueryList, SuccessCallback, UkmDatabase,
    };
    use url_parse_s1::gurl;

    use super::*;

    /// The UKM database, which records the calls that the tests check.
    #[derive(Default)]
    struct RecordingUkmDatabase {
        /// `UpdateUrlForUkmSource`: source ID, URL, validated, profile ID.
        updates: Vec<(SourceId, Vec<u8>, bool, String)>,
        /// `OnUrlValidated`: URL and profile ID.
        validated: Vec<(Vec<u8>, String)>,
        /// `RemoveUrls`: URLs and whether all URLs are removed.
        removed: Vec<(Vec<Vec<u8>>, bool)>,
    }

    impl UkmDatabase for RecordingUkmDatabase {
        // The methods below are not called by the URL signal handler.
        fn init_database(&mut self, _callback: SuccessCallback) {}

        fn store_ukm_entry(&mut self, _ukm_entry: Box<UkmEntry>) {}

        fn update_url_for_ukm_source(
            &mut self,
            source_id: SourceId,
            url: &GURL,
            is_validated: bool,
            profile_id: &str,
        ) {
            self.updates.push((
                source_id,
                url.spec().to_vec(),
                is_validated,
                profile_id.to_string(),
            ));
        }

        fn on_url_validated(&mut self, url: &GURL, profile_id: &str) {
            self.validated
                .push((url.spec().to_vec(), profile_id.to_string()));
        }

        fn remove_urls(&mut self, urls: &[GURL], all_urls: bool) {
            let specs = urls.iter().map(|url| url.spec().to_vec()).collect();
            self.removed.push((specs, all_urls));
        }

        fn add_uma_metric(&mut self, _profile_id: &str, _row: &UmaMetricEntry) {}

        fn run_read_only_queries(&mut self, _queries: QueryList, _callback: QueryCallback) {}

        fn cleanup_old_entries(&mut self, _ukm_time_limit: Time, _uma_time_limit: Time) {}

        fn cleanup_items(&mut self, _profile_id: &str, _cleanup_items: Vec<CleanupItem>) {}

        fn commit_transaction_for_testing(&mut self) {}
    }

    /// A history delegate. `fast_urls` are the URLs for which the fast check
    /// finds the URL, and `found_urls` the URLs that the history search finds.
    struct FakeHistoryDelegate {
        profile_id: String,
        fast_urls: Vec<Vec<u8>>,
        found_urls: Vec<Vec<u8>>,
        fast_checks: RefCell<Vec<Vec<u8>>>,
        history_searches: RefCell<Vec<Vec<u8>>>,
    }

    impl FakeHistoryDelegate {
        fn new(profile_id: &str, fast_urls: &[&str], found_urls: &[&str]) -> Rc<Self> {
            Rc::new(FakeHistoryDelegate {
                profile_id: profile_id.to_string(),
                fast_urls: fast_urls
                    .iter()
                    .map(|url| gurl(url).spec().to_vec())
                    .collect(),
                found_urls: found_urls
                    .iter()
                    .map(|url| gurl(url).spec().to_vec())
                    .collect(),
                fast_checks: RefCell::new(Vec::new()),
                history_searches: RefCell::new(Vec::new()),
            })
        }
    }

    impl HistoryDelegate for FakeHistoryDelegate {
        fn fast_check_url(&self, url: &GURL) -> bool {
            self.fast_checks.borrow_mut().push(url.spec().to_vec());
            self.fast_urls.iter().any(|fast| fast == url.spec())
        }

        fn find_url_in_history(&self, url: &GURL, callback: FindCallback) {
            self.history_searches.borrow_mut().push(url.spec().to_vec());
            if self.found_urls.iter().any(|found| found == url.spec()) {
                // As in the C++ test, the found callback gives this profile ID.
                callback(true, "found_callback_id");
            } else {
                callback(false, "");
            }
        }

        fn profile_id(&self) -> &str {
            &self.profile_id
        }
    }

    struct Fixture {
        database: Rc<RefCell<RecordingUkmDatabase>>,
        handler: UrlSignalHandler,
    }

    fn fixture() -> Fixture {
        let database = Rc::new(RefCell::new(RecordingUkmDatabase::default()));
        let dyn_database: Rc<RefCell<dyn UkmDatabase>> = database.clone();
        Fixture {
            database,
            handler: UrlSignalHandler::new(dyn_database),
        }
    }

    fn as_delegate(delegate: &Rc<FakeHistoryDelegate>) -> Rc<dyn HistoryDelegate> {
        delegate.clone()
    }

    const SOURCE_ID1: SourceId = 10;
    const SOURCE_ID2: SourceId = 10;

    #[test]
    fn test_no_history_delegate() {
        let fixture = fixture();
        let url1 = gurl("https://www.url1.com");
        fixture
            .handler
            .on_ukm_source_updated(SOURCE_ID1, std::slice::from_ref(&url1));
        assert_eq!(
            fixture.database.borrow().updates,
            vec![(SOURCE_ID1, url1.spec().to_vec(), false, String::new())]
        );
    }

    #[test]
    fn test_fast_check_success() {
        let fixture = fixture();
        let url1 = gurl("https://www.url1.com");
        let delegate = FakeHistoryDelegate::new("test_id", &["https://www.url1.com"], &[]);
        let dyn_delegate = as_delegate(&delegate);
        fixture.handler.add_history_delegate(dyn_delegate.clone());
        fixture
            .handler
            .on_ukm_source_updated(SOURCE_ID1, std::slice::from_ref(&url1));
        fixture.handler.remove_history_delegate(&dyn_delegate);

        assert_eq!(
            delegate.fast_checks.borrow().as_slice(),
            &[url1.spec().to_vec()]
        );
        assert!(delegate.history_searches.borrow().is_empty());
        assert_eq!(
            fixture.database.borrow().updates,
            vec![(
                SOURCE_ID1,
                url1.spec().to_vec(),
                true,
                "test_id".to_string()
            )]
        );
    }

    #[test]
    fn test_multiple_delegates() {
        let fixture = fixture();
        let url1 = gurl("https://www.url1.com");
        let url2 = gurl("https://www.url2.com");
        let delegate1 = FakeHistoryDelegate::new("profile1", &[], &[]);
        let delegate2 = FakeHistoryDelegate::new("test_id", &["https://www.url2.com"], &[]);
        let dyn_delegate1 = as_delegate(&delegate1);
        let dyn_delegate2 = as_delegate(&delegate2);
        fixture.handler.add_history_delegate(dyn_delegate1.clone());
        fixture.handler.add_history_delegate(dyn_delegate2.clone());

        // URL1 is not found in either history delegate.
        fixture
            .handler
            .on_ukm_source_updated(SOURCE_ID1, std::slice::from_ref(&url1));
        // URL2 is found by the fast check of the second delegate.
        fixture
            .handler
            .on_ukm_source_updated(SOURCE_ID2, std::slice::from_ref(&url2));

        fixture.handler.remove_history_delegate(&dyn_delegate1);
        fixture.handler.remove_history_delegate(&dyn_delegate2);

        assert_eq!(
            delegate1.history_searches.borrow().as_slice(),
            &[url1.spec().to_vec()]
        );
        assert_eq!(
            delegate2.history_searches.borrow().as_slice(),
            &[url1.spec().to_vec()]
        );
        assert_eq!(
            fixture.database.borrow().updates,
            vec![
                (SOURCE_ID1, url1.spec().to_vec(), false, String::new()),
                (
                    SOURCE_ID2,
                    url2.spec().to_vec(),
                    true,
                    "test_id".to_string()
                ),
            ]
        );
    }

    #[test]
    fn find_in_history() {
        let fixture = fixture();
        let url1 = gurl("https://www.url1.com");
        let url2 = gurl("https://www.url2.com");
        // URL1 is found by the history search of the first delegate, so the
        // second delegate is not asked for it.
        let delegate1 = FakeHistoryDelegate::new("profile1", &[], &["https://www.url1.com"]);
        let delegate2 = FakeHistoryDelegate::new("profile2", &[], &[]);
        let dyn_delegate1 = as_delegate(&delegate1);
        let dyn_delegate2 = as_delegate(&delegate2);
        fixture.handler.add_history_delegate(dyn_delegate1.clone());
        fixture.handler.add_history_delegate(dyn_delegate2.clone());

        fixture
            .handler
            .on_ukm_source_updated(SOURCE_ID1, std::slice::from_ref(&url1));
        // URL2 is not found in either history delegate.
        fixture
            .handler
            .on_ukm_source_updated(SOURCE_ID2, std::slice::from_ref(&url2));

        fixture.handler.remove_history_delegate(&dyn_delegate1);
        fixture.handler.remove_history_delegate(&dyn_delegate2);

        assert_eq!(
            fixture.database.borrow().updates,
            vec![
                (
                    SOURCE_ID1,
                    url1.spec().to_vec(),
                    true,
                    "found_callback_id".to_string()
                ),
                (SOURCE_ID2, url2.spec().to_vec(), false, String::new()),
            ]
        );
    }

    #[test]
    fn observation() {
        let fixture = fixture();
        let url1 = gurl("https://www.url1.com");
        let url2 = gurl("https://www.url2.com");
        fixture.handler.on_history_visit(&url1, "");
        fixture.handler.on_history_visit(&url2, "");
        fixture
            .handler
            .on_urls_removed_from_history(&[url1.clone(), url2.clone()], false);

        assert_eq!(
            fixture.database.borrow().validated,
            vec![
                (url1.spec().to_vec(), String::new()),
                (url2.spec().to_vec(), String::new()),
            ]
        );
        assert_eq!(
            fixture.database.borrow().removed,
            vec![(vec![url1.spec().to_vec(), url2.spec().to_vec()], false)]
        );
    }
}
