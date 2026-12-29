// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of components/domain_reliability/context_manager.{h,cc}.
//!
//! The C++ class creates `DomainReliabilityContext`s itself. Here a factory
//! supplied by the caller creates them, because the context is implemented
//! outside this slice. The factory gets the same dependencies the C++
//! constructor gets. The contexts are keyed by the host of their origin, as in
//! C++.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::time::TimeTicks;
use net_base_s1::url_util::get_superdomain;
use url_s3::origin::Origin;

use crate::beacon::Beacon;
use crate::config::Config;
use crate::context::{
    ContextDeps, ContextFactory, DomainReliabilityContext, UploadAllowedCallback,
};
use crate::dispatcher::DomainReliabilityDispatcher;
use crate::support::Support;
use crate::uploader::SharedUploader;
use crate::util::MockableTime;

/// The host of an origin or URL, as the map key. Hosts are canonical ASCII.
fn host_key(host: &[u8]) -> String {
    String::from_utf8_lossy(host).into_owned()
}

/// Whether `origin` matches `filter`. A null filter matches everything.
fn matches(filter: Option<&dyn Fn(&Origin) -> bool>, origin: &Origin) -> bool {
    match filter {
        None => true,
        Some(filter) => filter(origin),
    }
}

/// Owns the contexts, receives beacons and queues them in the appropriate
/// context.
pub struct DomainReliabilityContextManager {
    time: Rc<dyn MockableTime>,
    upload_reporter_string: String,
    last_network_change_time: Rc<Cell<TimeTicks>>,
    upload_allowed_callback: UploadAllowedCallback,
    dispatcher: DomainReliabilityDispatcher,
    /// Set by `set_uploader`. Expected before any context is created.
    uploader: Option<SharedUploader>,
    /// Maps the hostname to the context for that origin.
    contexts: BTreeMap<String, Box<dyn DomainReliabilityContext>>,
    support: Rc<dyn Support>,
    factory: ContextFactory,
}

impl DomainReliabilityContextManager {
    /// The C++ constructor, with the context factory and the support functions
    /// that the C++ gets from its own files. `last_network_change_time` is
    /// shared with the monitor, which sets it on network changes.
    pub fn new(
        time: Rc<dyn MockableTime>,
        upload_reporter_string: String,
        last_network_change_time: Rc<Cell<TimeTicks>>,
        upload_allowed_callback: UploadAllowedCallback,
        dispatcher: DomainReliabilityDispatcher,
        support: Rc<dyn Support>,
        factory: ContextFactory,
    ) -> Self {
        Self {
            time,
            upload_reporter_string,
            last_network_change_time,
            upload_allowed_callback,
            dispatcher,
            uploader: None,
            contexts: BTreeMap::new(),
            support,
            factory,
        }
    }

    /// If the beacon's host has a context, passes the beacon to it. Otherwise
    /// does nothing, unless a Google config matches the host, in which case
    /// that config's context is created first.
    ///
    /// Prefers a context for the exact host over a subdomain-inclusive context
    /// for the beacon's superdomain.
    pub fn route_beacon(&mut self, beacon: Box<Beacon>) {
        let beacon_host = host_key(beacon.url.host());

        // An exact match for the host always takes priority.
        if let Some(context) = self.contexts.get_mut(&beacon_host) {
            context.on_beacon(beacon);
            return;
        }

        let superdomain_key = self.superdomain_key(&beacon_host);

        // Try to get a Google config which may match the host itself, or the
        // host's parent domain.
        let Some(google_config) = self.support.maybe_get_google_config(&beacon_host) else {
            if let Some(context) = superdomain_key.and_then(|key| self.contexts.get_mut(&key)) {
                context.on_beacon(beacon);
            }
            return;
        };

        let google_config_is_exact = host_key(google_config.origin.host()) == beacon_host;

        // An exact match takes priority over an existing superdomain context,
        // if any exists.
        let target = if google_config_is_exact || superdomain_key.is_none() {
            self.add_context_key_for_config(google_config)
        } else {
            superdomain_key
        };
        if let Some(context) = target.and_then(|key| self.contexts.get_mut(&key)) {
            context.on_beacon(beacon);
        }
    }

    /// Calls `clear_beacons` on all contexts whose origin matches
    /// `origin_filter`, and leaves the contexts in place. A null filter matches
    /// all contexts.
    pub fn clear_beacons(&mut self, origin_filter: Option<&dyn Fn(&Origin) -> bool>) {
        for context in self.contexts.values_mut() {
            if matches(origin_filter, &context.config().origin) {
                context.clear_beacons();
            }
        }
    }

    /// Creates and stores a context for `config`, which must be for an origin
    /// distinct from any existing ones. Returns the inserted context, or `None`
    /// if no uploader has been set.
    pub fn add_context_for_config(
        &mut self,
        config: Config,
    ) -> Option<&dyn DomainReliabilityContext> {
        let key = self.add_context_key_for_config(config)?;
        self.contexts.get(&key).map(Box::as_ref)
    }

    /// Removes all contexts whose origin matches `origin_filter`, discarding
    /// their queued beacons. A null filter matches all contexts.
    pub fn remove_contexts(&mut self, origin_filter: Option<&dyn Fn(&Origin) -> bool>) {
        match origin_filter {
            None => self.contexts.clear(),
            Some(filter) => self
                .contexts
                .retain(|_, context| !filter(&context.config().origin)),
        }
    }

    /// The context for the exact domain `host`, if any.
    pub fn get_context(&self, host: &str) -> Option<&dyn DomainReliabilityContext> {
        self.contexts.get(host).map(Box::as_ref)
    }

    /// The context for the parent domain of `host`, if it includes subdomains.
    pub fn get_superdomain_context(&self, host: &str) -> Option<&dyn DomainReliabilityContext> {
        let key = self.superdomain_key(host)?;
        self.get_context(&key)
    }

    /// Records the time of a network change.
    pub fn on_network_changed(&self, now: TimeTicks) {
        self.last_network_change_time.set(now);
    }

    /// Sets the uploader. Called by the monitor once, before any context is
    /// created.
    pub fn set_uploader(&mut self, uploader: SharedUploader) {
        debug_assert!(self.uploader.is_none());
        self.uploader = Some(uploader);
    }

    /// The number of contexts.
    pub fn contexts_size_for_testing(&self) -> usize {
        self.contexts.len()
    }

    /// The key of the context for the parent domain of `host`, if that context
    /// includes subdomains (`GetSuperdomainContext`).
    fn superdomain_key(&self, host: &str) -> Option<String> {
        // The C++ notes that the parent should be checked against the public
        // suffix list before use. That check is not done here either.
        let parent_host = get_superdomain(host);
        if parent_host.is_empty() {
            return None;
        }
        let context = self.contexts.get(&parent_host)?;
        if context.config().include_subdomains {
            Some(parent_host)
        } else {
            None
        }
    }

    /// `AddContextForConfig`, returning the key of the context. If the key
    /// already exists (a DCHECK in C++), returns the existing key.
    fn add_context_key_for_config(&mut self, config: Config) -> Option<String> {
        let key = host_key(config.origin.host());
        if self.contexts.contains_key(&key) {
            debug_assert!(false, "a context for this origin already exists");
            return Some(key);
        }
        let context = self.create_context_for_config(config)?;
        self.contexts.insert(key.clone(), context);
        Some(key)
    }

    /// `CreateContextForConfig`. Returns `None` if no uploader has been set.
    fn create_context_for_config(
        &self,
        config: Config,
    ) -> Option<Box<dyn DomainReliabilityContext>> {
        debug_assert!(config.is_valid());
        let uploader = self.uploader.clone()?;
        let deps = ContextDeps {
            time: self.time.clone(),
            scheduler_params: self.support.scheduler_params(),
            upload_reporter_string: self.upload_reporter_string.clone(),
            last_network_change_time: self.last_network_change_time.clone(),
            upload_allowed_callback: self.upload_allowed_callback.clone(),
            dispatcher: self.dispatcher.clone(),
            uploader,
        };
        Some((self.factory)(deps, config))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use chromium_base::time::{Time, TimeDelta};
    use net_base_s1::net_error_details::QuicErrorCode;
    use net_base_s4::isolation_info::IsolationInfo;
    use net_http_9::http_connection_info::HttpConnectionInfo;
    use url_parse_s1::Url;
    use url_s2::gurl::GURL;

    use super::*;
    use crate::monitor::RequestView;
    use crate::scheduler::Params;
    use crate::uploader::{DomainReliabilityUploader, UploadCallback};
    use crate::util::Timer;

    /// A mock time whose timers never fire. The routing tests do not schedule.
    struct NoTime;

    struct NoTimer;

    impl Timer for NoTimer {
        fn start(&mut self, _delay: TimeDelta, _user_task: Box<dyn FnOnce()>) {}
        fn stop(&mut self) {}
        fn is_running(&self) -> bool {
            false
        }
    }

    impl MockableTime for NoTime {
        fn now(&self) -> Time {
            Time::default()
        }
        fn now_ticks(&self) -> TimeTicks {
            TimeTicks::default()
        }
        fn create_timer(&self) -> Box<dyn Timer> {
            Box::new(NoTimer)
        }
    }

    struct NoUploader;

    impl DomainReliabilityUploader for NoUploader {
        fn upload_report(
            &mut self,
            _report_json: &str,
            _max_beacon_depth: i32,
            _upload_url: &GURL,
            _isolation_info: &IsolationInfo,
            _callback: UploadCallback,
        ) {
        }
        fn shutdown(&mut self) {}
        fn set_discard_uploads(&mut self, _discard_uploads: bool) {}
        fn get_discarded_upload_count(&self) -> i32 {
            0
        }
    }

    /// Google configs are given by host. Everything else is neutral.
    struct FakeSupport {
        google: Vec<Config>,
    }

    impl Support for FakeSupport {
        fn beacon_status(&self, _net_error: i32, _http_response_code: i32) -> Option<String> {
            None
        }
        fn protocol(&self, _connection_info: HttpConnectionInfo, _ssl: bool) -> String {
            String::new()
        }
        fn sanitize_url_for_report(&self, beacon_url: &GURL, _: &GURL, _: &[String]) -> GURL {
            beacon_url.clone()
        }
        fn beacon_quic_error(&self, _error: QuicErrorCode) -> String {
            String::new()
        }
        fn maybe_get_google_config(&self, host: &str) -> Option<Config> {
            self.google
                .iter()
                .find(|config| config.origin.host() == host.as_bytes())
                .cloned()
        }
        fn baked_in_json_configs(&self) -> Vec<String> {
            Vec::new()
        }
        fn scheduler_params(&self) -> Params {
            Params::default()
        }
        fn url_request_upload_depth(&self, _request: &dyn RequestView) -> i32 {
            0
        }
        fn is_split_cache_enabled(&self) -> bool {
            false
        }
        fn create_upload_isolation_info(&self, _top: &Origin, _frame: &Origin) -> IsolationInfo {
            IsolationInfo::new_empty()
        }
    }

    /// Records "origin host <- beacon host" for each beacon it receives.
    struct FakeContext {
        config: Config,
        received: Rc<RefCell<Vec<String>>>,
    }

    impl DomainReliabilityContext for FakeContext {
        fn config(&self) -> &Config {
            &self.config
        }
        fn on_beacon(&mut self, beacon: Box<Beacon>) {
            let line = format!(
                "{} <- {}",
                String::from_utf8_lossy(self.config.origin.host()),
                String::from_utf8_lossy(beacon.url.host())
            );
            self.received.borrow_mut().push(line);
        }
        fn clear_beacons(&mut self) {}
        fn get_queued_beacons_for_testing(&self) -> Vec<&Beacon> {
            Vec::new()
        }
    }

    fn origin_config(url: &str, include_subdomains: bool) -> Config {
        Config {
            origin: Origin::create(&Url::default(), &url_parse_s1::gurl(url)),
            include_subdomains,
            collectors: vec![url_parse_s1::gurl("https://collector.example/upload")],
            success_sample_rate: 1.0,
            failure_sample_rate: 1.0,
            path_prefixes: Vec::new(),
        }
    }

    fn beacon(url: &str) -> Box<Beacon> {
        let mut beacon = Beacon::default();
        beacon.url = url_parse_s1::gurl(url);
        Box::new(beacon)
    }

    fn manager(
        google: Vec<Config>,
        received: &Rc<RefCell<Vec<String>>>,
    ) -> DomainReliabilityContextManager {
        let time: Rc<dyn MockableTime> = Rc::new(NoTime);
        let received = received.clone();
        let factory: ContextFactory = Box::new(move |_deps, config| {
            Box::new(FakeContext {
                config,
                received: received.clone(),
            })
        });
        let support: Rc<dyn Support> = Rc::new(FakeSupport { google });
        let mut manager = DomainReliabilityContextManager::new(
            time.clone(),
            "reporter".to_string(),
            Rc::new(Cell::new(TimeTicks::default())),
            Rc::new(|_origin: &Origin, _callback: Box<dyn FnOnce(bool)>| {}),
            DomainReliabilityDispatcher::new(time),
            support,
            factory,
        );
        let uploader: SharedUploader = Rc::new(RefCell::new(Box::new(NoUploader)));
        manager.set_uploader(uploader);
        manager
    }

    #[test]
    fn exact_host_context_takes_the_beacon() {
        let received = Rc::new(RefCell::new(Vec::new()));
        let mut manager = manager(Vec::new(), &received);
        manager.add_context_for_config(origin_config("https://example.com/", false));
        manager.route_beacon(beacon("https://example.com/page"));
        assert_eq!(*received.borrow(), ["example.com <- example.com"]);
    }

    #[test]
    fn superdomain_context_takes_subdomain_beacons_only_when_it_includes_them() {
        let received = Rc::new(RefCell::new(Vec::new()));
        let mut manager = manager(Vec::new(), &received);
        manager.add_context_for_config(origin_config("https://b.com/", true));
        manager.add_context_for_config(origin_config("https://c.com/", false));
        manager.route_beacon(beacon("https://x.b.com/"));
        manager.route_beacon(beacon("https://x.c.com/"));
        assert_eq!(*received.borrow(), ["b.com <- x.b.com"]);
    }

    #[test]
    fn unmatched_beacon_is_dropped() {
        let received = Rc::new(RefCell::new(Vec::new()));
        let mut manager = manager(Vec::new(), &received);
        manager.route_beacon(beacon("https://nowhere.example/"));
        assert!(received.borrow().is_empty());
        assert_eq!(manager.contexts_size_for_testing(), 0);
    }

    #[test]
    fn google_config_creates_its_context_for_an_exact_host() {
        let received = Rc::new(RefCell::new(Vec::new()));
        let google = vec![origin_config("https://g.example/", false)];
        let mut manager = manager(google, &received);
        manager.route_beacon(beacon("https://g.example/"));
        assert_eq!(manager.contexts_size_for_testing(), 1);
        assert_eq!(*received.borrow(), ["g.example <- g.example"]);
    }

    #[test]
    fn without_an_uploader_no_context_is_created() {
        let time: Rc<dyn MockableTime> = Rc::new(NoTime);
        let factory: ContextFactory =
            Box::new(|_deps, _config| panic!("the factory must not be called"));
        let mut manager = DomainReliabilityContextManager::new(
            time.clone(),
            String::new(),
            Rc::new(Cell::new(TimeTicks::default())),
            Rc::new(|_origin: &Origin, _callback: Box<dyn FnOnce(bool)>| {}),
            DomainReliabilityDispatcher::new(time),
            Rc::new(FakeSupport { google: Vec::new() }),
            factory,
        );
        assert!(manager
            .add_context_for_config(origin_config("https://a.example/", false))
            .is_none());
        assert_eq!(manager.contexts_size_for_testing(), 0);
    }
}
