// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/profile_resetter/reset_report_uploader.{h,cc}`.
//!
//! The report is the `reset_report::ChromeResetReport` message of
//! `profile_reset_report.proto`. No crate has that message yet, and the proto
//! generator output is not in `chromium-proto`, so the report is taken as the
//! [`ChromeResetReport`] trait. Its one method is `SerializeToString`.
//!
//! The C++ `google_apis::GetAPIKey()` reads the process-wide API key cache.
//! Here the cache is given to the uploader, as an `Rc<dyn ApiKeyCache>`.
//!
//! The C++ `std::list` of loaders is a `VecDeque` of `(id, loader)` pairs. The
//! callback of each loader finds its entry by id, so that it does not depend on
//! the position of the entry.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::escape::escape_query_param_value;
use chromium_base::task::TaskQueue;
use chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use google_apis_gaia_s1::google_api_keys::{get_api_key, ApiKeyCache};
use net_base_s2::load_flags::LOAD_DISABLE_CACHE;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;
use services_network_s6::resource_request::ResourceRequest;
use services_network_s7::simple_url_loader::SimpleURLLoader;
use url_parse_s1::Url;
use url_s2::gurl::GURL;

/// `kResetReportUrl`.
const RESET_REPORT_URL: &str = "https://sb-ssl.google.com/safebrowsing/clientreport/chrome-reset";

/// The traffic annotation of the upload, with the text of the C++ annotation.
const PROFILE_RESETTER_UPLOAD_ANNOTATION_PROTO: &str = r#"
        semantics {
          sender: "Profile Resetter"
          description:
            "When users choose to reset their profile, they are offered the "
            "choice to report to Google the settings and their values that are "
            "affected by the reset. The user can inspect the values before "
            "they are sent to Google and needs to consent to sending them."
          trigger:
            "Users reset their profile in Chrome settings and consent to "
            "sending a report."
          data:
            "Startup URLs, homepage URL, default search engine, installed "
            "extensions, Chrome shortcut on the desktop and the Windows start "
            "menu, some settings. See "
            "chrome/browser/profile_resetter/profile_reset_report.proto "
            "for details."
          destination: GOOGLE_OWNED_SERVICE
          legacy_api_url: "https://sb-ssl.google.com/safebrowsing/clientreport/chrome-reset"
        }
        policy {
          cookies_allowed: NO
          setting: "None, the user needs to actively send the data."
          policy_exception_justification:
            "None, considered not useful because the user needs to actively "
            "send the data."
        })"#;

/// `profile_resetter_upload`: the traffic annotation of the upload.
const PROFILE_RESETTER_UPLOAD_TRAFFIC_ANNOTATION: NetworkTrafficAnnotationTag =
    define_network_traffic_annotation(
        StringLiteralToHash::new("profile_resetter_upload"),
        PROFILE_RESETTER_UPLOAD_ANNOTATION_PROTO,
    );

/// The `reset_report::ChromeResetReport` message. Its `SerializeToString`
/// returns `None` where the C++ returns false.
pub trait ChromeResetReport {
    /// `SerializeToString`: the serialized message, or `None` if it cannot be
    /// serialized.
    fn serialize_to_string(&self) -> Option<Vec<u8>>;
}

/// The loaders that are in progress, with the id of each.
#[derive(Default)]
struct Loaders {
    next_id: u64,
    loaders: VecDeque<(u64, Rc<SimpleURLLoader>)>,
}

/// Service whose job is to upload `ChromeResetReport`s.
pub struct ResetReportUploader {
    queue: TaskQueue,
    url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
    api_key_cache: Rc<dyn ApiKeyCache>,
    /// The C++ `simple_url_loaders_`. The callbacks of the loaders hold a `Weak`
    /// reference to it.
    simple_url_loaders: Rc<RefCell<Loaders>>,
}

/// `GetClientReportUrl()`: the report URL, with the API key as the `key` query
/// parameter when there is one.
fn get_client_report_url(api_key_cache: &dyn ApiKeyCache, report_url: &str) -> GURL {
    let url = url_parse_s1::gurl(report_url);
    let api_key = get_api_key(api_key_cache);
    if api_key.is_empty() {
        return url;
    }
    let query = format!(
        "?key={}",
        escape_query_param_value(api_key.as_bytes(), true)
    );
    url.resolve(&Url::default(), query.as_bytes())
}

impl ResetReportUploader {
    /// `ResetReportUploader(url_loader_factory)`. `queue` is the sequence of the
    /// loaders, and `api_key_cache` gives the API key of the request.
    pub fn new(
        queue: TaskQueue,
        url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
        api_key_cache: Rc<dyn ApiKeyCache>,
    ) -> Self {
        Self {
            queue,
            url_loader_factory,
            api_key_cache,
            simple_url_loaders: Rc::new(RefCell::new(Loaders::default())),
        }
    }

    /// `DispatchReport()`. Serializes `report` and dispatches it.
    ///
    /// # Panics
    ///
    /// Panics if `report` cannot be serialized, as the C++ `CHECK` does.
    pub fn dispatch_report(&self, report: &dyn ChromeResetReport) {
        let request_data = report.serialize_to_string();
        assert!(
            request_data.is_some(),
            "CHECK(report.SerializeToString(&request_data)) failed"
        );
        if let Some(request_data) = request_data {
            self.dispatch_report_internal(&request_data);
        }
    }

    /// `DispatchReportInternal()`: starts a POST of `request_data` to the report
    /// URL. The loader is kept until its headers have arrived.
    pub fn dispatch_report_internal(&self, request_data: &[u8]) {
        let mut resource_request = Box::<ResourceRequest>::default();
        resource_request.url = get_client_report_url(&*self.api_key_cache, RESET_REPORT_URL);
        resource_request.load_flags = LOAD_DISABLE_CACHE;
        resource_request.credentials_mode = CredentialsMode::kOmit;
        resource_request.method = b"POST".to_vec();

        let traffic_annotation = MutableNetworkTrafficAnnotationTag {
            unique_id_hash_code: PROFILE_RESETTER_UPLOAD_TRAFFIC_ANNOTATION.unique_id_hash_code
                as u32,
        };
        let simple_url_loader = Rc::new(SimpleURLLoader::create(
            self.queue.clone(),
            resource_request,
            traffic_annotation,
        ));
        simple_url_loader
            .attach_string_for_upload(request_data.to_vec(), Some(b"application/octet-stream"));

        let id = {
            let mut loaders = self.simple_url_loaders.borrow_mut();
            let id = loaders.next_id;
            loaders.next_id += 1;
            // The loader is in the list before the download starts, as in the C++.
            loaders
                .loaders
                .push_front((id, Rc::clone(&simple_url_loader)));
            id
        };
        let weak: Weak<RefCell<Loaders>> = Rc::downgrade(&self.simple_url_loaders);
        let factory: Rc<dyn URLLoaderFactory> = self.url_loader_factory.clone();
        simple_url_loader.download_headers_only(
            Some(factory),
            Box::new(move |_headers| {
                if let Some(loaders) = weak.upgrade() {
                    on_simple_loader_complete(&loaders, id);
                }
            }),
        );
    }

    /// The number of loaders that are in progress.
    pub fn simple_url_loader_count(&self) -> usize {
        self.simple_url_loaders.borrow().loaders.len()
    }
}

/// `OnSimpleLoaderComplete()`: removes the loader with `id`. The loader is
/// dropped after the borrow of the list is released.
fn on_simple_loader_complete(loaders: &Rc<RefCell<Loaders>>, id: u64) {
    let removed = {
        let mut loaders = loaders.borrow_mut();
        loaders
            .loaders
            .iter()
            .position(|(loader_id, _)| *loader_id == id)
            .and_then(|index| loaders.loaders.remove(index))
    };
    drop(removed);
}

/// `GetClientReportUrlForTesting()`.
pub fn get_client_report_url_for_testing(api_key_cache: &dyn ApiKeyCache) -> GURL {
    get_client_report_url(api_key_cache, RESET_REPORT_URL)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::bindings::{DataPipeConsumer, DataPipeProducer};
    use chromium_mojom::bindings::{PendingReceiver, PendingRemote};
    use chromium_mojom::services::network::public::mojom::http_request_headers::HttpRequestHeaders;
    use chromium_mojom::services::network::public::mojom::url_loader::{
        URLLoader, URLLoaderClient,
    };
    use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory as MojomUrlLoaderFactory;
    use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
    use chromium_mojom::url::mojom::url::Url as MojomUrl;
    use google_apis_gaia_s1::google_api_keys::OAuth2Client;
    use services_network_s1::shared_url_loader_factory::PendingSharedURLLoaderFactory;
    use services_network_s7::simple_url_loader::environment::SimpleUrlLoaderEnvironment;
    use services_network_s7::simple_watcher::{SimpleWatcher, SimpleWatcherFactory};
    use std::cell::Cell;

    /// A watcher that never reports a pipe as ready.
    struct NoWatcher;

    impl SimpleWatcher for NoWatcher {
        fn arm_or_notify(&self) {}
    }

    struct NoWatchers;

    impl SimpleWatcherFactory for NoWatchers {
        fn watch_consumer(
            &self,
            _pipe: &DataPipeConsumer,
            _on_ready: Rc<dyn Fn()>,
        ) -> Box<dyn SimpleWatcher> {
            Box::new(NoWatcher)
        }

        fn watch_producer(
            &self,
            _pipe: &DataPipeProducer,
            _on_ready: Rc<dyn Fn()>,
        ) -> Box<dyn SimpleWatcher> {
            Box::new(NoWatcher)
        }
    }

    /// The environment of the loaders in the tests. Each request is converted
    /// to its mojom form, so that the factory is called as it is in Chrome.
    struct TestEnvironment;

    impl SimpleUrlLoaderEnvironment for TestEnvironment {
        fn watcher_factory(&self) -> Rc<dyn SimpleWatcherFactory> {
            Rc::new(NoWatchers)
        }

        fn to_mojom_url_request(&self, request: &ResourceRequest) -> Option<URLRequest> {
            Some(URLRequest {
                method: String::from_utf8(request.method.clone()).ok()?,
                url: MojomUrl {
                    url: String::from_utf8(request.url.spec().to_vec()).ok()?,
                },
                headers: HttpRequestHeaders::default(),
                load_flags: request.load_flags,
                credentials_mode: request.credentials_mode,
                ..URLRequest::default()
            })
        }
    }

    /// A factory that accepts requests and never answers them. The tests do not
    /// run the task queue, so the loaders never complete.
    struct SilentFactory;

    impl MojomUrlLoaderFactory for SilentFactory {
        fn create_loader_and_start(
            &self,
            _loader: PendingReceiver<dyn URLLoader>,
            _request_id: i32,
            _options: u32,
            _request: URLRequest,
            _client: PendingRemote<dyn URLLoaderClient>,
            _traffic_annotation: MutableNetworkTrafficAnnotationTag,
        ) {
        }

        fn clone(&self, _factory: PendingReceiver<dyn MojomUrlLoaderFactory>) {
            unreachable!("the uploader does not clone the factory")
        }
    }

    impl SharedURLLoaderFactory for SilentFactory {
        fn clone_pending(&self) -> Box<dyn PendingSharedURLLoaderFactory> {
            unreachable!("the uploader does not clone the factory")
        }
    }

    /// A factory that records how many loaders the uploader holds when a
    /// request starts.
    struct RecordingFactory {
        list: Rc<RefCell<Weak<RefCell<Loaders>>>>,
        count_at_start: Rc<Cell<Option<usize>>>,
    }

    impl MojomUrlLoaderFactory for RecordingFactory {
        fn create_loader_and_start(
            &self,
            _loader: PendingReceiver<dyn URLLoader>,
            _request_id: i32,
            _options: u32,
            _request: URLRequest,
            _client: PendingRemote<dyn URLLoaderClient>,
            _traffic_annotation: MutableNetworkTrafficAnnotationTag,
        ) {
            let list = self.list.borrow().upgrade();
            if let Some(list) = list {
                self.count_at_start.set(Some(list.borrow().loaders.len()));
            }
        }

        fn clone(&self, _factory: PendingReceiver<dyn MojomUrlLoaderFactory>) {
            unreachable!("the uploader does not clone the factory")
        }
    }

    impl SharedURLLoaderFactory for RecordingFactory {
        fn clone_pending(&self) -> Box<dyn PendingSharedURLLoaderFactory> {
            unreachable!("the uploader does not clone the factory")
        }
    }

    /// An API key cache without keys.
    struct NoKeys;

    impl ApiKeyCache for NoKeys {
        fn has_api_key_configured(&self) -> bool {
            false
        }
        fn api_key(&self) -> &str {
            ""
        }
        fn api_key_non_stable(&self) -> &str {
            ""
        }
        fn api_key_remoting(&self) -> &str {
            ""
        }
        fn api_key_soda(&self) -> &str {
            ""
        }
        fn api_key_partial_translate(&self) -> &str {
            ""
        }
        fn api_key_sharing(&self) -> &str {
            ""
        }
        fn api_key_read_aloud(&self) -> &str {
            ""
        }
        fn api_key_fresnel(&self) -> &str {
            ""
        }
        fn api_key_boca(&self) -> &str {
            ""
        }
        fn api_key_cros_system_geo(&self) -> &str {
            ""
        }
        fn api_key_cros_chrome_geo(&self) -> &str {
            ""
        }
        fn cdm_server_certificate(&self) -> &str {
            ""
        }
        fn metrics_key(&self) -> &str {
            ""
        }
        fn has_oauth_client_configured(&self) -> bool {
            false
        }
        fn get_client_id(&self, _client: OAuth2Client) -> &str {
            ""
        }
        fn get_client_secret(&self, _client: OAuth2Client) -> &str {
            ""
        }
        fn is_google_chrome_api_key_used(&self) -> bool {
            false
        }
        fn set_api_key(&mut self, _api_key: &str) {}
        fn set_client_id(&mut self, _client: OAuth2Client, _client_id: &str) {}
        fn set_client_secret(&mut self, _client: OAuth2Client, _client_secret: &str) {}
    }

    /// A report that serializes to `bytes`, or not at all if `bytes` is `None`.
    struct FakeReport(Option<Vec<u8>>);

    impl ChromeResetReport for FakeReport {
        fn serialize_to_string(&self) -> Option<Vec<u8>> {
            self.0.clone()
        }
    }

    #[test]
    fn no_crash() {
        SimpleURLLoader::set_environment(Rc::new(TestEnvironment));
        let uploader = ResetReportUploader::new(
            TaskQueue::default(),
            Rc::new(SilentFactory),
            Rc::new(NoKeys),
        );
        uploader.dispatch_report_internal(b"");

        assert_eq!(uploader.simple_url_loader_count(), 1);
    }

    #[test]
    fn loader_is_kept_before_the_download_starts() {
        SimpleURLLoader::set_environment(Rc::new(TestEnvironment));
        let list_slot = Rc::new(RefCell::new(Weak::new()));
        let count_at_start = Rc::new(Cell::new(None));
        let uploader = ResetReportUploader::new(
            TaskQueue::default(),
            Rc::new(RecordingFactory {
                list: Rc::clone(&list_slot),
                count_at_start: Rc::clone(&count_at_start),
            }),
            Rc::new(NoKeys),
        );
        *list_slot.borrow_mut() = Rc::downgrade(&uploader.simple_url_loaders);

        uploader.dispatch_report_internal(b"report");

        assert_eq!(count_at_start.get(), Some(1));
    }

    #[test]
    fn dispatch_report_starts_a_request() {
        SimpleURLLoader::set_environment(Rc::new(TestEnvironment));
        let uploader = ResetReportUploader::new(
            TaskQueue::default(),
            Rc::new(SilentFactory),
            Rc::new(NoKeys),
        );
        uploader.dispatch_report(&FakeReport(Some(b"report".to_vec())));
        assert_eq!(uploader.simple_url_loader_count(), 1);
    }

    #[test]
    #[should_panic(expected = "CHECK(report.SerializeToString(&request_data)) failed")]
    fn dispatch_report_checks_serialization() {
        SimpleURLLoader::set_environment(Rc::new(TestEnvironment));
        let uploader = ResetReportUploader::new(
            TaskQueue::default(),
            Rc::new(SilentFactory),
            Rc::new(NoKeys),
        );
        uploader.dispatch_report(&FakeReport(None));
    }
}
