// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/safe_browsing/incident_reporting/incident_report_uploader_impl.{h,cc}`.
//!
//! The C++ global `google_apis::GetAPIKey()` reads the process-wide API key
//! cache. Here the cache is a parameter of [`upload_report`]. The C++
//! `base::UmaHistogram*` calls go to the [`Histograms`] that the caller passes
//! in. The upload runs on the [`TaskQueue`] that the caller passes in, which the
//! C++ takes from the current sequence.
//!
//! The C++ `UploadReport` returns a `std::unique_ptr<IncidentReportUploader>`.
//! Here it returns the concrete [`IncidentReportUploaderImpl`], which contains
//! the base [`IncidentReportUploader`].
//!
//! The C++ `base::Unretained(this)` callback of the loader holds a `Weak`
//! reference to the upload state here, so the loader, which the state owns, does
//! not keep the state alive.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::escape::escape_query_param_value;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TimeTicks};
use chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_proto::components::safe_browsing::core::common::proto::csd::{
    ClientIncidentReport, ClientIncidentResponse,
};
use chromium_proto::wire::Message;
use google_apis_gaia_s1::google_api_keys::{get_api_key, ApiKeyCache};
use net_base_s2::load_flags::LOAD_DISABLE_CACHE;
use net_base_s2::net_error_list::{Error, OK};
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_status_code::HttpStatusCode;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;
use services_network_s6::resource_request::ResourceRequest;
use services_network_s7::simple_url_loader::SimpleURLLoader;
use url_parse_s1::Url;
use url_s2::gurl::GURL;

use chrome_browser_s36::incident_report_uploader::{
    IncidentReportUploader, OnResultCallback, UploadResult,
};

/// `kSbIncidentReportUrl`.
const SB_INCIDENT_REPORT_URL: &str = "https://sb-ssl.google.com/safebrowsing/clientreport/incident";

/// The histogram of the size of the serialized report.
const REPORT_PAYLOAD_SIZE_HISTOGRAM: &str = "SBIRS.ReportPayloadSize";

/// `kSafeBrowsingIncidentTrafficAnnotation`: the text of the annotation, which
/// is kept as in the C++.
const SAFE_BROWSING_INCIDENT_ANNOTATION_PROTO: &str = r#"
    semantics {
      sender: "Safe Browsing Incident Reporting"
      description:
        "Following a security incident, Chrome can report system information "
        "and possible causes to Google to improve Safe Browsing experience."
      trigger:
        "An incident on the local machine affecting the user's experience with "
        "Chrome."
      data:
        "A description of the incident, possible causes and related system "
        "information. See ClientIncidentReport in 'https://cs.chromium.org/"
        "chromium/src/components/safe_browsing/csd.proto' for more details."
      destination: GOOGLE_OWNED_SERVICE
      legacy_api_url: "https://sb-ssl.google.com/safebrowsing/clientreport/incident"
    }
    policy {
      cookies_allowed: YES
      cookies_store: "Safe Browsing cookie store"
      setting:
        "Users can control this feature via the 'Automatically report details "
        "of possible security incidents to Google' setting under Privacy."
      chrome_policy {
        SafeBrowsingExtendedReportingEnabled {
          policy_options {mode: MANDATORY}
          SafeBrowsingExtendedReportingEnabled: false
        }
      }
    })"#;

/// `kSafeBrowsingIncidentTrafficAnnotation`.
const SAFE_BROWSING_INCIDENT_TRAFFIC_ANNOTATION: NetworkTrafficAnnotationTag =
    define_network_traffic_annotation(
        StringLiteralToHash::new("safe_browsing_incident"),
        SAFE_BROWSING_INCIDENT_ANNOTATION_PROTO,
    );

/// The state that the loader's callback reaches through a `Weak` reference.
struct UploadState {
    /// The base class, which holds the callback.
    base: IncidentReportUploader,
    /// The C++ `url_loader_`. The loader is alive from construction until
    /// `OnURLLoaderComplete` takes it.
    url_loader: Option<Rc<SimpleURLLoader>>,
}

/// An uploader of incident reports. The upload can be cancelled by dropping the
/// uploader. After the callback has run, the uploader has no more work to do.
pub struct IncidentReportUploaderImpl {
    state: Rc<RefCell<UploadState>>,
    /// The time at which the upload was initiated.
    time_begin: TimeTicks,
}

/// `GetIncidentReportUrl()`: the report URL, with the API key as the `key`
/// query parameter when there is one.
fn get_incident_report_url(api_key_cache: &dyn ApiKeyCache) -> GURL {
    let url = url_parse_s1::gurl(SB_INCIDENT_REPORT_URL);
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

/// `UploadReport()`. Returns `None` if `report` cannot be serialized for
/// transmission, in which case `callback` is not run.
///
/// `queue` is the sequence of the loader. `histograms` receives the
/// `SBIRS.ReportPayloadSize` sample, and `api_key_cache` gives the API key.
pub fn upload_report(
    queue: &TaskQueue,
    clock: &dyn Clock,
    callback: OnResultCallback,
    url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
    report: &ClientIncidentReport,
    api_key_cache: &dyn ApiKeyCache,
    histograms: &Histograms,
) -> Option<IncidentReportUploaderImpl> {
    // `SerializeToString` fails only if a required field is missing.
    if !report.is_initialized() {
        return None;
    }
    let post_data = report.encode();
    Some(IncidentReportUploaderImpl::new(
        queue,
        clock,
        callback,
        url_loader_factory,
        &post_data,
        api_key_cache,
        histograms,
    ))
}

impl IncidentReportUploaderImpl {
    /// `kTestUrlFetcherId`: the id that tests give the URL fetcher.
    pub const TEST_URL_FETCHER_ID: i32 = 47;

    /// The C++ private constructor, which starts the request.
    fn new(
        queue: &TaskQueue,
        clock: &dyn Clock,
        callback: OnResultCallback,
        url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
        post_data: &[u8],
        api_key_cache: &dyn ApiKeyCache,
        histograms: &Histograms,
    ) -> Self {
        let state = Rc::new(RefCell::new(UploadState {
            base: IncidentReportUploader::new(callback),
            url_loader: None,
        }));

        let mut resource_request = Box::<ResourceRequest>::default();
        resource_request.url = get_incident_report_url(api_key_cache);
        resource_request.method = b"POST".to_vec();
        resource_request.load_flags = LOAD_DISABLE_CACHE;
        resource_request.credentials_mode = CredentialsMode::kOmit;
        let url_loader = Rc::new(SimpleURLLoader::create(
            queue.clone(),
            resource_request,
            MutableNetworkTrafficAnnotationTag {
                unique_id_hash_code: SAFE_BROWSING_INCIDENT_TRAFFIC_ANNOTATION.unique_id_hash_code
                    as u32,
            },
        ));
        url_loader.attach_string_for_upload(post_data.to_vec(), Some(b"application/octet-stream"));
        // The loader is stored before the download starts, as in the C++, so that a
        // completion that runs at once finds it.
        state.borrow_mut().url_loader = Some(Rc::clone(&url_loader));

        let weak: Weak<RefCell<UploadState>> = Rc::downgrade(&state);
        let factory: Rc<dyn URLLoaderFactory> = url_loader_factory;
        url_loader.download_to_string_of_unbounded_size(
            Some(factory),
            Box::new(move |response_body| {
                // The state is released when the uploader is dropped, and then the
                // upload is cancelled.
                if let Some(state) = weak.upgrade() {
                    on_url_loader_complete(&state, response_body);
                }
            }),
        );
        histograms.record(REPORT_PAYLOAD_SIZE_HISTOGRAM, post_data.len() as i64);

        Self {
            state,
            time_begin: clock.now_ticks(),
        }
    }

    /// The time at which the upload was initiated (`time_begin_`).
    pub fn time_begin(&self) -> TimeTicks {
        self.time_begin
    }

    /// `OnURLLoaderCompleteInternal()`, for the response that the loader has
    /// delivered. Runs the callback once, with the result and the response.
    pub fn on_url_loader_complete_internal(
        &self,
        response_body: &[u8],
        response_code: i32,
        net_error: Error,
    ) {
        on_url_loader_complete_internal(&self.state, response_body, response_code, net_error);
    }
}

/// `OnURLLoaderComplete()`: takes the loader, reads its result and passes it on.
fn on_url_loader_complete(state: &Rc<RefCell<UploadState>>, response_body: Option<Vec<u8>>) {
    // Take ownership of the loader in this scope, as the C++ does. The borrow of
    // `state` is released before the callback runs, which may drop the uploader.
    let url_loader = state.borrow_mut().url_loader.take();
    let Some(url_loader) = url_loader else {
        return;
    };
    let response_code = url_loader.with_response_info(|head| {
        head.and_then(|head| head.headers.as_ref())
            .map_or(0, |headers| {
                HttpResponseHeaders::new(&RawHeaderDeps, &headers.headers).response_code()
            })
    });

    on_url_loader_complete_internal(
        state,
        &response_body.unwrap_or_default(),
        response_code,
        url_loader.net_error(),
    );
}

/// `OnURLLoaderCompleteInternal()`.
fn on_url_loader_complete_internal(
    state: &Rc<RefCell<UploadState>>,
    response_body: &[u8],
    response_code: i32,
    net_error: Error,
) {
    let mut result = UploadResult::UploadRequestFailed;
    let mut response = None;
    if net_error == OK && response_code == HttpStatusCode::HTTP_OK.0 {
        match ClientIncidentResponse::decode(response_body) {
            Ok(parsed) => {
                response = Some(Box::new(parsed));
                result = UploadResult::UploadSuccess;
            }
            Err(_) => {
                result = UploadResult::UploadInvalidResponse;
            }
        }
    }

    // Callbacks have a tendency to delete the uploader, so the borrow of the
    // state is released before the callback runs.
    let callback = state.borrow_mut().base.take_callback();
    if let Some(callback) = callback {
        callback(result, response);
    }
}

/// The header deps of `OnURLLoaderComplete`: the response code is the only value
/// read.
struct RawHeaderDeps;

impl ResponseHeadersDeps for RawHeaderDeps {
    fn time_from_utc_string(&self, _text: &[u8]) -> Option<chromium_base::time::Time> {
        None
    }

    fn time_from_string(&self, _text: &[u8]) -> Option<chromium_base::time::Time> {
        None
    }

    fn parse_content_type(
        &self,
        _value: &[u8],
        _mime_type: &mut Vec<u8>,
        _charset: &mut Vec<u8>,
        _had_charset: &mut bool,
    ) {
    }

    fn cache_control_immutable_enabled(&self) -> bool {
        false
    }

    fn record_enumeration(
        &self,
        _histogram: &str,
        _sample: HttpStatusCode,
        _boundary: HttpStatusCode,
    ) {
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;
    use chromium_mojom::bindings::{
        DataPipeConsumer, DataPipeProducer, PendingReceiver, PendingRemote,
    };
    use chromium_mojom::services::network::public::mojom::http_request_headers::HttpRequestHeaders;
    use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag as MojomTag;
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

    /// A factory that accepts requests and never answers them. The tests call the
    /// completion of the loader themselves.
    struct SilentFactory;

    impl MojomUrlLoaderFactory for SilentFactory {
        fn create_loader_and_start(
            &self,
            _loader: PendingReceiver<dyn URLLoader>,
            _request_id: i32,
            _options: u32,
            _request: URLRequest,
            _client: PendingRemote<dyn URLLoaderClient>,
            _traffic_annotation: MojomTag,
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

    type Received = Rc<RefCell<Option<(UploadResult, Option<Box<ClientIncidentResponse>>)>>>;

    fn recording_callback(received: &Received) -> OnResultCallback {
        let received = Rc::clone(received);
        Box::new(move |result, response| {
            *received.borrow_mut() = Some((result, response));
        })
    }

    #[test]
    fn success() {
        SimpleURLLoader::set_environment(Rc::new(TestEnvironment));
        let queue = TaskQueue::default();
        let clock = TestClock::default();
        let histograms = Histograms::default();
        let received: Received = Rc::new(RefCell::new(None));

        let Some(uploader) = upload_report(
            &queue,
            &clock,
            recording_callback(&received),
            Rc::new(SilentFactory),
            &ClientIncidentReport::default(),
            &NoKeys,
            &histograms,
        ) else {
            panic!("an empty report serializes");
        };

        let response = ClientIncidentResponse::default().encode();
        uploader.on_url_loader_complete_internal(&response, HttpStatusCode::HTTP_OK.0, OK);

        let Some((result, response)) = received.borrow_mut().take() else {
            panic!("the callback ran");
        };
        assert_eq!(result, UploadResult::UploadSuccess);
        assert!(response.is_some());
        assert_eq!(
            histograms.samples(REPORT_PAYLOAD_SIZE_HISTOGRAM),
            vec![ClientIncidentReport::default().encode().len() as i64]
        );
    }
}
