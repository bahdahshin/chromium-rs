// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Prewarms the compression dictionary metadata of the default search engine
//! (`SearchEngineDictionaryPrewarmer` and the `features` of its cleanup).
//!
//! The Network Service is reached through the traits `NetworkContext` and
//! `PreloadedSharedDictionaryInfoHandle`. A handle that the service drops
//! calls its disconnect handler, which the owner passes on with
//! `SearchEngineDictionaryPrewarmer::on_handle_disconnected`. In the C++ this
//! is the Mojo disconnect handler.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::feature::{EnumFeatureParam, Feature, FeatureList, FeatureParam};
use chromium_base::metrics::Histograms;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use url_s2::gurl::GURL;

/// `features::kSearchEnginePrewarmDictionaryOnPreconnect`, disabled by default.
pub const SEARCH_ENGINE_PREWARM_DICTIONARY_ON_PRECONNECT: Feature = Feature {
    name: "SearchEnginePrewarmDictionaryOnPreconnect",
    enabled_by_default: false,
};

/// `features::SearchEnginePrewarmDictionaryCleanupMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchEnginePrewarmDictionaryCleanupMode {
    EventsOnly = 0,
    TimerOnly = 1,
    Hybrid = 2,
}

impl SearchEnginePrewarmDictionaryCleanupMode {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Hybrid;
}

/// The parameter `SearchEnginePrewarmDictionaryCleanupMode`, with its options
/// and the default `hybrid`.
pub const SEARCH_ENGINE_PREWARM_DICTIONARY_CLEANUP_MODE: EnumFeatureParam<
    SearchEnginePrewarmDictionaryCleanupMode,
> = EnumFeatureParam {
    feature: &SEARCH_ENGINE_PREWARM_DICTIONARY_ON_PRECONNECT,
    name: "SearchEnginePrewarmDictionaryCleanupMode",
    default: SearchEnginePrewarmDictionaryCleanupMode::Hybrid,
    options: &[
        (
            "events_only",
            SearchEnginePrewarmDictionaryCleanupMode::EventsOnly,
        ),
        (
            "timer_only",
            SearchEnginePrewarmDictionaryCleanupMode::TimerOnly,
        ),
        ("hybrid", SearchEnginePrewarmDictionaryCleanupMode::Hybrid),
    ],
};

/// The default timeout of the expiry timer: 30 seconds.
pub const DEFAULT_PREWARM_DICTIONARY_TIMEOUT: TimeDelta = TimeDelta::from_secs(30);

/// The parameter `SearchEnginePrewarmDictionaryTimeout`.
pub const SEARCH_ENGINE_PREWARM_DICTIONARY_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &SEARCH_ENGINE_PREWARM_DICTIONARY_ON_PRECONNECT,
    name: "SearchEnginePrewarmDictionaryTimeout",
    default: DEFAULT_PREWARM_DICTIONARY_TIMEOUT,
};

/// The histogram of the events below.
pub const PREWARM_DICTIONARY_EVENT_HISTOGRAM: &str =
    "NavigationPredictor.SearchEnginePreconnector.PrewarmDictionary.Event";

/// Why the prewarmed dictionary was released. The values are persisted to logs.
/// Entries should not be renumbered and numeric values should never be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchEnginePrewarmDictionaryEvent {
    /// A request was issued to prewarm the dictionary metadata, and a handle
    /// was pinned.
    Prewarmed = 0,
    /// The DSE URL was already pinned; its expiry timer was refreshed.
    Refreshed = 1,
    /// The fallback timer fired without connection closure.
    Expired = 2,
    /// The active preconnect session for the DSE closed.
    ClosedSessionClosed = 3,
    /// The preconnected socket failed.
    ClosedConnectionFailed = 4,
    /// The pipe to the network context was disconnected.
    Disconnected = 5,
    /// The prewarmer was destroyed while the handle was still pinned.
    Destroyed = 6,
}

impl SearchEnginePrewarmDictionaryEvent {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Destroyed;
}

/// `network::mojom::PreloadedSharedDictionaryInfoHandle`. Dropping it releases
/// the pinned dictionary metadata.
pub trait PreloadedSharedDictionaryInfoHandle {
    /// Sets the function that the handle calls when its pipe is disconnected.
    fn set_disconnect_handler(&mut self, handler: Box<dyn FnOnce()>);
}

/// `network::mojom::NetworkContext`, as far as the prewarmer uses it.
pub trait NetworkContext {
    /// `PreloadSharedDictionaryInfoForDocument`: pins the dictionary metadata
    /// of the URLs.
    fn preload_shared_dictionary_info_for_document(
        &self,
        urls: &[GURL],
    ) -> Box<dyn PreloadedSharedDictionaryInfoHandle>;
}

/// `content::BrowserContext`, as far as the prewarmer uses it.
pub trait BrowserContext {
    /// `GetDefaultStoragePartition()->GetNetworkContext()`.
    fn default_network_context(&self) -> Rc<dyn NetworkContext>;
}

/// \`RecordPrewarmDictionaryEvent\`: records one event in the histogram.
fn record_prewarm_dictionary_event(
    histograms: &Histograms,
    event: SearchEnginePrewarmDictionaryEvent,
) {
    histograms.record(PREWARM_DICTIONARY_EVENT_HISTOGRAM, event as i64);
}

/// The state that the timer and the disconnect handler change.
struct PrewarmState {
    handle: Option<Box<dyn PreloadedSharedDictionaryInfoHandle>>,
    expiry_timer: Option<TaskId>,
}

/// Shared by the prewarmer and the callbacks it gives out. The callbacks hold
/// it weakly, so that the prewarmer alone owns it.
struct Shared {
    state: RefCell<PrewarmState>,
    queue: TaskQueue,
    histograms: Histograms,
}

impl Shared {
    /// `CleanupPrewarmedDictionary`: records the event and releases the handle
    /// and the timer. Does nothing when no handle is pinned.
    fn cleanup(&self, event: SearchEnginePrewarmDictionaryEvent) {
        // The handle and the timer are taken out before anything is dropped,
        // since dropping may run code.
        let (handle, timer) = {
            let mut state = self.state.borrow_mut();
            if state.handle.is_none() {
                return;
            }
            (state.handle.take(), state.expiry_timer.take())
        };
        record_prewarm_dictionary_event(&self.histograms, event);
        if let Some(timer) = timer {
            self.queue.cancel(timer);
        }
        drop(handle);
    }

    /// \`OnPrewarmedDictionaryExpired\`: the expiry timer fired.
    fn on_prewarmed_dictionary_expired(&self) {
        // The timer has fired, so there is nothing to stop.
        self.state.borrow_mut().expiry_timer = None;
        self.cleanup(SearchEnginePrewarmDictionaryEvent::Expired);
    }

    /// \`OnPrewarmedDictionaryDisconnected\`: the pipe to the network context
    /// was disconnected.
    fn on_prewarmed_dictionary_disconnected(&self) {
        self.cleanup(SearchEnginePrewarmDictionaryEvent::Disconnected);
    }
}

/// Manages the prewarming of the dictionary metadata of the default search
/// engine. The metadata is pinned while preconnected sockets are active, or
/// until the expiry timer fires.
pub struct SearchEngineDictionaryPrewarmer {
    prewarm_url: GURL,
    browser_context: Rc<dyn BrowserContext>,
    cleanup_mode: SearchEnginePrewarmDictionaryCleanupMode,
    timeout: TimeDelta,
    shared: Rc<Shared>,
}

impl SearchEngineDictionaryPrewarmer {
    /// # Panics
    ///
    /// Panics when the feature is off, or when the URL is not a valid HTTPS
    /// URL (`CHECK`). The parameters are read from `features`.
    pub fn new(
        prewarm_url: GURL,
        browser_context: Rc<dyn BrowserContext>,
        features: &FeatureList,
        queue: TaskQueue,
        histograms: Histograms,
    ) -> Self {
        assert!(
            features.is_enabled(&SEARCH_ENGINE_PREWARM_DICTIONARY_ON_PRECONNECT),
            "the prewarm feature is off"
        );
        assert!(prewarm_url.is_valid(), "the prewarm URL is not valid");
        assert!(
            prewarm_url.scheme_is(b"https"),
            "the prewarm URL is not HTTPS"
        );
        Self {
            prewarm_url,
            browser_context,
            cleanup_mode: SEARCH_ENGINE_PREWARM_DICTIONARY_CLEANUP_MODE.get(features),
            timeout: SEARCH_ENGINE_PREWARM_DICTIONARY_TIMEOUT.get(features),
            shared: Rc::new(Shared {
                state: RefCell::new(PrewarmState {
                    handle: None,
                    expiry_timer: None,
                }),
                queue,
                histograms,
            }),
        }
    }

    /// Initiates prewarming of the dictionary metadata of the URL.
    ///
    /// # Panics
    ///
    /// Panics when a handle is already pinned or the timer is running (`CHECK`).
    pub fn prewarm(&self) {
        {
            let state = self.shared.state.borrow();
            assert!(state.handle.is_none(), "a dictionary is already prewarmed");
            assert!(state.expiry_timer.is_none(), "the expiry timer is running");
        }
        record_prewarm_dictionary_event(
            &self.shared.histograms,
            SearchEnginePrewarmDictionaryEvent::Prewarmed,
        );
        let network_context = self.browser_context.default_network_context();
        let mut handle = network_context
            .preload_shared_dictionary_info_for_document(std::slice::from_ref(&self.prewarm_url));
        let weak = Rc::downgrade(&self.shared);
        handle.set_disconnect_handler(Box::new(move || {
            if let Some(shared) = weak.upgrade() {
                shared.on_prewarmed_dictionary_disconnected();
            }
        }));
        self.shared.state.borrow_mut().handle = Some(handle);
        self.maybe_start_expiry_timer();
    }

    /// If already prewarmed for the same URL, refreshes the expiry timer.
    /// Otherwise prewarms it.
    pub fn refresh(&self) {
        if self.shared.state.borrow().handle.is_none() {
            self.prewarm();
            return;
        }
        record_prewarm_dictionary_event(
            &self.shared.histograms,
            SearchEnginePrewarmDictionaryEvent::Refreshed,
        );
        self.maybe_start_expiry_timer();
    }

    /// Called when the active preconnect session closes.
    pub fn on_session_closed(&self) {
        self.maybe_cleanup_prewarmed_dictionary(true);
    }

    /// Called when the preconnected socket fails.
    pub fn on_connection_failed(&self) {
        self.maybe_cleanup_prewarmed_dictionary(false);
    }

    /// Called when the pipe to the network context was disconnected. The
    /// disconnect handler of the handle does the same.
    pub fn on_handle_disconnected(&self) {
        self.shared.on_prewarmed_dictionary_disconnected();
    }

    pub fn prewarm_url(&self) -> &GURL {
        &self.prewarm_url
    }

    pub fn has_prewarmed_dictionary_for_testing(&self) -> bool {
        self.shared.state.borrow().handle.is_some()
    }

    pub fn is_timer_running_for_testing(&self) -> bool {
        self.shared
            .state
            .borrow()
            .expiry_timer
            .is_some_and(|timer| self.shared.queue.is_pending(timer))
    }

    pub fn simulate_disconnect_for_testing(&self) {
        self.on_handle_disconnected();
    }

    /// Starts, or restarts, the expiry timer when the cleanup mode uses it.
    fn maybe_start_expiry_timer(&self) {
        if self.cleanup_mode == SearchEnginePrewarmDictionaryCleanupMode::TimerOnly
            || self.cleanup_mode == SearchEnginePrewarmDictionaryCleanupMode::Hybrid
        {
            let weak = Rc::downgrade(&self.shared);
            let timer = self.shared.queue.post_delayed(self.timeout, move || {
                if let Some(shared) = weak.upgrade() {
                    shared.on_prewarmed_dictionary_expired();
                }
            });
            let previous = self.shared.state.borrow_mut().expiry_timer.replace(timer);
            if let Some(previous) = previous {
                self.shared.queue.cancel(previous);
            }
        }
    }

    /// Releases the dictionary on a closed session or a failed connection, when
    /// the cleanup mode reacts to events.
    fn maybe_cleanup_prewarmed_dictionary(&self, is_session_closed: bool) {
        if self.shared.state.borrow().handle.is_none() {
            return;
        }
        if self.cleanup_mode == SearchEnginePrewarmDictionaryCleanupMode::EventsOnly
            || self.cleanup_mode == SearchEnginePrewarmDictionaryCleanupMode::Hybrid
        {
            self.shared.cleanup(if is_session_closed {
                SearchEnginePrewarmDictionaryEvent::ClosedSessionClosed
            } else {
                SearchEnginePrewarmDictionaryEvent::ClosedConnectionFailed
            });
        }
    }
}

impl Drop for SearchEngineDictionaryPrewarmer {
    fn drop(&mut self) {
        self.shared
            .cleanup(SearchEnginePrewarmDictionaryEvent::Destroyed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// The disconnect handler that a handle was given, shared with the test.
    type DisconnectSlot = Rc<RefCell<Option<Box<dyn FnOnce()>>>>;

    /// The disconnect handler of each handle that the fake network gave out.
    type Slots = Rc<RefCell<Vec<DisconnectSlot>>>;

    struct FakeHandle {
        released: Rc<RefCell<u32>>,
        disconnect: DisconnectSlot,
    }

    impl PreloadedSharedDictionaryInfoHandle for FakeHandle {
        fn set_disconnect_handler(&mut self, handler: Box<dyn FnOnce()>) {
            *self.disconnect.borrow_mut() = Some(handler);
        }
    }

    impl Drop for FakeHandle {
        fn drop(&mut self) {
            *self.released.borrow_mut() += 1;
        }
    }

    #[derive(Default)]
    struct FakeNetwork {
        requested_urls: RefCell<Vec<String>>,
        released: Rc<RefCell<u32>>,
        slots: Slots,
    }

    impl NetworkContext for FakeNetwork {
        fn preload_shared_dictionary_info_for_document(
            &self,
            urls: &[GURL],
        ) -> Box<dyn PreloadedSharedDictionaryInfoHandle> {
            self.requested_urls.borrow_mut().extend(
                urls.iter()
                    .map(|url| String::from_utf8_lossy(url.spec()).into_owned()),
            );
            let disconnect = Rc::new(RefCell::new(None));
            self.slots.borrow_mut().push(Rc::clone(&disconnect));
            Box::new(FakeHandle {
                released: Rc::clone(&self.released),
                disconnect,
            })
        }
    }

    struct FakeBrowserContext {
        network: Rc<FakeNetwork>,
    }

    impl BrowserContext for FakeBrowserContext {
        fn default_network_context(&self) -> Rc<dyn NetworkContext> {
            self.network.clone()
        }
    }

    struct Fixture {
        prewarmer: SearchEngineDictionaryPrewarmer,
        network: Rc<FakeNetwork>,
        queue: TaskQueue,
        histograms: Histograms,
    }

    fn fixture(cleanup_mode: &str) -> Fixture {
        let mut features = FeatureList::default();
        features.set_enabled(&SEARCH_ENGINE_PREWARM_DICTIONARY_ON_PRECONNECT, true);
        features.set_param(
            &SEARCH_ENGINE_PREWARM_DICTIONARY_ON_PRECONNECT,
            "SearchEnginePrewarmDictionaryCleanupMode",
            cleanup_mode,
        );
        let network = Rc::new(FakeNetwork::default());
        let queue = TaskQueue::default();
        let histograms = Histograms::default();
        let prewarmer = SearchEngineDictionaryPrewarmer::new(
            url_parse_s1::gurl("https://search.example/"),
            Rc::new(FakeBrowserContext {
                network: Rc::clone(&network),
            }),
            &features,
            queue.clone(),
            histograms.clone(),
        );
        Fixture {
            prewarmer,
            network,
            queue,
            histograms,
        }
    }

    fn events(histograms: &Histograms) -> Vec<i64> {
        histograms.samples(PREWARM_DICTIONARY_EVENT_HISTOGRAM)
    }

    fn event(event: SearchEnginePrewarmDictionaryEvent) -> i64 {
        event as i64
    }

    #[test]
    fn feature_defaults_are_hybrid_and_thirty_seconds() {
        let features = FeatureList::default();
        assert!(!features.is_enabled(&SEARCH_ENGINE_PREWARM_DICTIONARY_ON_PRECONNECT));
        assert_eq!(
            SEARCH_ENGINE_PREWARM_DICTIONARY_CLEANUP_MODE.get(&features),
            SearchEnginePrewarmDictionaryCleanupMode::Hybrid
        );
        assert_eq!(
            SEARCH_ENGINE_PREWARM_DICTIONARY_TIMEOUT.get(&features),
            TimeDelta::from_secs(30)
        );
    }

    #[test]
    fn prewarm_pins_the_url_and_starts_the_timer() {
        let fixture = fixture("hybrid");
        fixture.prewarmer.prewarm();
        assert!(fixture.prewarmer.has_prewarmed_dictionary_for_testing());
        assert!(fixture.prewarmer.is_timer_running_for_testing());
        assert_eq!(
            *fixture.network.requested_urls.borrow(),
            vec!["https://search.example/".to_owned()]
        );
        assert_eq!(
            events(&fixture.histograms),
            vec![event(SearchEnginePrewarmDictionaryEvent::Prewarmed)]
        );
    }

    #[test]
    fn refresh_restarts_the_timer_of_a_pinned_url() {
        let fixture = fixture("hybrid");
        fixture.prewarmer.prewarm();
        fixture.queue.fast_forward_by(TimeDelta::from_secs(20));
        fixture.prewarmer.refresh();
        // 20 seconds later the first timer would have fired, but it was restarted.
        fixture.queue.fast_forward_by(TimeDelta::from_secs(20));
        assert!(fixture.prewarmer.has_prewarmed_dictionary_for_testing());
        assert_eq!(
            events(&fixture.histograms),
            vec![
                event(SearchEnginePrewarmDictionaryEvent::Prewarmed),
                event(SearchEnginePrewarmDictionaryEvent::Refreshed),
            ]
        );
        assert_eq!(fixture.network.requested_urls.borrow().len(), 1);
    }

    #[test]
    fn refresh_without_a_pin_prewarms() {
        let fixture = fixture("hybrid");
        fixture.prewarmer.refresh();
        assert!(fixture.prewarmer.has_prewarmed_dictionary_for_testing());
        assert_eq!(fixture.network.requested_urls.borrow().len(), 1);
    }

    #[test]
    fn timer_expiry_releases_the_pin() {
        let fixture = fixture("hybrid");
        fixture.prewarmer.prewarm();
        fixture.queue.fast_forward_by(TimeDelta::from_secs(30));
        assert!(!fixture.prewarmer.has_prewarmed_dictionary_for_testing());
        assert!(!fixture.prewarmer.is_timer_running_for_testing());
        assert_eq!(*fixture.network.released.borrow(), 1);
        assert_eq!(
            events(&fixture.histograms).last(),
            Some(&event(SearchEnginePrewarmDictionaryEvent::Expired))
        );
    }

    #[test]
    fn closed_session_releases_the_pin_in_hybrid_mode() {
        let fixture = fixture("hybrid");
        fixture.prewarmer.prewarm();
        fixture.prewarmer.on_session_closed();
        assert!(!fixture.prewarmer.has_prewarmed_dictionary_for_testing());
        assert!(!fixture.prewarmer.is_timer_running_for_testing());
        assert_eq!(
            events(&fixture.histograms).last(),
            Some(&event(
                SearchEnginePrewarmDictionaryEvent::ClosedSessionClosed
            ))
        );
    }

    #[test]
    fn failed_connection_releases_the_pin_in_events_only_mode() {
        let fixture = fixture("events_only");
        fixture.prewarmer.prewarm();
        assert!(!fixture.prewarmer.is_timer_running_for_testing());
        fixture.prewarmer.on_connection_failed();
        assert!(!fixture.prewarmer.has_prewarmed_dictionary_for_testing());
        assert_eq!(
            events(&fixture.histograms).last(),
            Some(&event(
                SearchEnginePrewarmDictionaryEvent::ClosedConnectionFailed
            ))
        );
    }

    #[test]
    fn timer_only_mode_ignores_session_events() {
        let fixture = fixture("timer_only");
        fixture.prewarmer.prewarm();
        assert!(fixture.prewarmer.is_timer_running_for_testing());
        fixture.prewarmer.on_session_closed();
        fixture.prewarmer.on_connection_failed();
        assert!(fixture.prewarmer.has_prewarmed_dictionary_for_testing());
        fixture.queue.fast_forward_by(TimeDelta::from_secs(30));
        assert!(!fixture.prewarmer.has_prewarmed_dictionary_for_testing());
    }

    #[test]
    fn disconnect_releases_the_pin_immediately() {
        let fixture = fixture("hybrid");
        fixture.prewarmer.prewarm();
        fixture.prewarmer.simulate_disconnect_for_testing();
        assert!(!fixture.prewarmer.has_prewarmed_dictionary_for_testing());
        assert!(!fixture.prewarmer.is_timer_running_for_testing());
        assert_eq!(
            events(&fixture.histograms).last(),
            Some(&event(SearchEnginePrewarmDictionaryEvent::Disconnected))
        );
    }

    #[test]
    fn handle_disconnect_handler_reaches_the_prewarmer() {
        let fixture = fixture("hybrid");
        fixture.prewarmer.prewarm();
        let handler = fixture.network.slots.borrow()[0]
            .borrow_mut()
            .take()
            .expect("the handler was set");
        handler();
        assert!(!fixture.prewarmer.has_prewarmed_dictionary_for_testing());
        assert_eq!(
            events(&fixture.histograms).last(),
            Some(&event(SearchEnginePrewarmDictionaryEvent::Disconnected))
        );
    }

    #[test]
    fn destruction_releases_the_pin_and_records_destroyed() {
        let fixture = fixture("hybrid");
        fixture.prewarmer.prewarm();
        let histograms = fixture.histograms.clone();
        let network = Rc::clone(&fixture.network);
        drop(fixture);
        assert_eq!(*network.released.borrow(), 1);
        assert_eq!(
            events(&histograms).last(),
            Some(&event(SearchEnginePrewarmDictionaryEvent::Destroyed))
        );
    }

    #[test]
    fn prewarm_url_is_kept() {
        let fixture = fixture("hybrid");
        assert_eq!(
            fixture.prewarmer.prewarm_url().spec(),
            b"https://search.example/"
        );
    }

    #[test]
    #[should_panic(expected = "not HTTPS")]
    fn http_url_is_rejected() {
        let mut features = FeatureList::default();
        features.set_enabled(&SEARCH_ENGINE_PREWARM_DICTIONARY_ON_PRECONNECT, true);
        let _ = SearchEngineDictionaryPrewarmer::new(
            url_parse_s1::gurl("http://search.example/"),
            Rc::new(FakeBrowserContext {
                network: Rc::new(FakeNetwork::default()),
            }),
            &features,
            TaskQueue::default(),
            Histograms::default(),
        );
    }

    #[test]
    #[should_panic(expected = "feature is off")]
    fn disabled_feature_is_rejected() {
        let _ = SearchEngineDictionaryPrewarmer::new(
            url_parse_s1::gurl("https://search.example/"),
            Rc::new(FakeBrowserContext {
                network: Rc::new(FakeNetwork::default()),
            }),
            &FeatureList::default(),
            TaskQueue::default(),
            Histograms::default(),
        );
    }
}
