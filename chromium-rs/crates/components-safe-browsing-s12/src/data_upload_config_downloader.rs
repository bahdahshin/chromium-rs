// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/private_metrics/data_upload_config_downloader.{h,cc}`.
//!
//! The C++ class parses a `fcp::confidentialcompute::DataUploadConfig` proto
//! from the `third_party/federated_compute` tree, which no crate has. The
//! downloader is generic over the message type, and the caller supplies the
//! parser as a [`DataUploadConfigMessage`].
//!
//! The C++ histogram is recorded in the global histogram store. Here the
//! caller passes a [`Histograms`] handle.

use std::cell::RefCell;
use std::marker::PhantomData;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use net_http_s1::http_status_code::HttpStatusCode;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, StringLiteralToHash,
};
use services_network_s6::resource_request::ResourceRequest;
use services_network_s7::simple_url_loader::SimpleURLLoader;
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

use crate::http_util::response_code_of;

/// The largest body that the download keeps: 4 MiB.
const MAX_DOWNLOAD_BYTES: usize = 4 * 1024 * 1024;

/// Max number of retries for fetching the configuration.
const MAX_RETRIES: i32 = 3;

/// The conditions for which a retry will trigger.
const RETRY_MODE: i32 = SimpleURLLoader::RETRY_ON_5XX
    | SimpleURLLoader::RETRY_ON_NETWORK_CHANGE
    | SimpleURLLoader::RETRY_ON_NAME_NOT_RESOLVED;

/// The text of `kPrivateMetricsKeyNetworkTag`, which annotates the request.
const PRIVATE_METRICS_KEY_NETWORK_TAG_TEXT: &str = r#"
        semantics {
          sender: "Private Metrics Encryption Key"
          description:
            "Retrieves a public key and its signed endorsements in the form "
            "of a serialized DataUploadConfig. The public key will be used to "
            "encrypt PrivateMetricReport prior to uploading to Google "
            "servers. The private key will only be granted in a trusted "
            "execution environment, and the signed endorsements can be used "
            "to verify the attestation."
          trigger:
            "Private Metric encryption keys will automatically be fetched "
            "while Chrome is running with usage statistics and 'Make searches "
            "and browsing better' settings enabled."
          data: "None"
          user_data {
            type: NONE
          }
          internal {
            contacts {
              email: "//components/metrics/OWNERS"
            }
          }
          destination: GOOGLE_OWNED_SERVICE
          static_content: true
          last_reviewed: "2025-08-21"
        }
        policy {
         cookies_allowed: NO
         setting:
            "Users can enable or disable this feature by disabling 'Make "
            "searches and browsing better' in Chrome's settings under Advanced "
            "Settings, Privacy. This has to be enabled for all active "
            "profiles. This is only enabled if the user has 'Help improve "
            "Chrome's features and performance' enabled in the same settings "
            "menu."
        chrome_policy {
          MetricsReportingEnabled {
            policy_options {mode: MANDATORY}
            MetricsReportingEnabled: false
          }
          UrlKeyedAnonymizedDataCollectionEnabled {
            policy_options {mode: MANDATORY}
            UrlKeyedAnonymizedDataCollectionEnabled: false
          }
        }
        "#;

/// `kDataUploadConfigGstaticUrl`.
const DATA_UPLOAD_CONFIG_GSTATIC_URL: &str =
    "https://www.gstatic.com/chrome/private-metrics/data-upload-config";

/// A serialized protocol buffer that the downloader parses. The message type
/// is a `DataUploadConfig` of `third_party/federated_compute`, which the caller
/// provides.
pub trait DataUploadConfigMessage: Sized + 'static {
    /// `ParseFromString`: the message, or `None` if `bytes` is not one.
    fn parse_from_string(bytes: &[u8]) -> Option<Self>;
}

/// The callback of [`DataUploadConfigDownloader::fetch_data_upload_config`].
pub type DataUploadConfigCallback<C> = Box<dyn FnOnce(Option<C>)>;

/// `CreateSimpleURLLoader(url)`: a GET of `url` without credentials, with the
/// private metrics annotation.
pub fn create_simple_url_loader(queue: &TaskQueue, url: &GURL) -> SimpleURLLoader {
    let request = ResourceRequest {
        method: b"GET".to_vec(),
        url: url.clone(),
        credentials_mode: CredentialsMode::kOmit,
        ..ResourceRequest::default()
    };
    let tag = define_network_traffic_annotation(
        StringLiteralToHash::new("private_metrics_encryption_key"),
        PRIVATE_METRICS_KEY_NETWORK_TAG_TEXT,
    );
    let mojom_tag = MutableNetworkTrafficAnnotationTag {
        unique_id_hash_code: tag.unique_id_hash_code as u32,
    };
    SimpleURLLoader::create(queue.clone(), Box::new(request), mojom_tag)
}

/// The state that the download's callback also changes.
struct State {
    /// The request in progress, if any. Taken out when it completes.
    pending_request: Option<Rc<SimpleURLLoader>>,
    histograms: Histograms,
}

/// Downloads a serialized DataUploadConfig from Gstatic for private metrics.
///
/// The config holds the public key that encrypts private metric reports, and
/// the signed endorsements of the keys for attestation verification. The
/// caller decides when to download it: the download is allowed only while
/// usage statistics and "Make searches and browsing better" are on.
pub struct DataUploadConfigDownloader<C: DataUploadConfigMessage> {
    queue: TaskQueue,
    /// The factory for the request. `None` makes [`Self::fetch_data_upload_config`]
    /// a no-op, as in unit tests.
    url_loader_factory: Option<Rc<dyn URLLoaderFactory>>,
    state: Rc<RefCell<State>>,
    _message: PhantomData<fn() -> C>,
}

impl<C: DataUploadConfigMessage> DataUploadConfigDownloader<C> {
    /// `DataUploadConfigDownloader(url_loader_factory)`. `queue` is the sequence
    /// that the requests run on, and `histograms` receives the download size.
    pub fn new(
        queue: TaskQueue,
        url_loader_factory: Option<Rc<dyn URLLoaderFactory>>,
        histograms: Histograms,
    ) -> Self {
        Self {
            queue,
            url_loader_factory,
            state: Rc::new(RefCell::new(State {
                pending_request: None,
                histograms,
            })),
            _message: PhantomData,
        }
    }

    /// `FetchDataUploadConfig`: starts an asynchronous download. `callback` runs
    /// with the config, or with `None` if the download fails or the config is
    /// invalid. Does nothing if there is no factory or a download is in
    /// progress, and then `callback` is dropped without running.
    pub fn fetch_data_upload_config(&self, callback: DataUploadConfigCallback<C>) {
        let Some(factory) = self.url_loader_factory.clone() else {
            return;
        };
        if self.state.borrow().pending_request.is_some() {
            return;
        }
        let destination = gurl(DATA_UPLOAD_CONFIG_GSTATIC_URL);
        let request = Rc::new(create_simple_url_loader(&self.queue, &destination));
        request.set_retry_options(MAX_RETRIES, RETRY_MODE);
        self.state.borrow_mut().pending_request = Some(request.clone());
        let weak: Weak<RefCell<State>> = Rc::downgrade(&self.state);
        let handler = Box::new(move |response_body: Option<Vec<u8>>| {
            // The C++ callback is bound to a weak pointer of the downloader,
            // so it does nothing once the downloader is gone.
            if let Some(state) = weak.upgrade() {
                handle_serialized_data_upload_config::<C>(&state, callback, response_body);
            }
        });
        request.download_to_string(Some(factory), handler, MAX_DOWNLOAD_BYTES);
    }

    /// `GetPendingRequestForTesting()`. Whether a request is in progress. The C++
    /// returns the request itself; here only the presence is reported.
    pub fn has_pending_request_for_testing(&self) -> bool {
        self.state.borrow().pending_request.is_some()
    }
}

/// `HandleSerializedDataUploadConfig`. Parses the response and runs `callback`
/// with the config, or with `None` for a response that is not a valid config.
/// If no request is pending, this returns without calling `callback`.
fn handle_serialized_data_upload_config<C: DataUploadConfigMessage>(
    state: &RefCell<State>,
    callback: DataUploadConfigCallback<C>,
    response_body: Option<Vec<u8>>,
) {
    // Move the pending request out, so that it is dropped when this function
    // ends. It is dropped after the callback runs, as in C++.
    let Some(request) = state.borrow_mut().pending_request.take() else {
        return;
    };
    let response_code = request.with_response_info(response_code_of);

    let body = match response_body {
        Some(body) if response_code == HttpStatusCode::HTTP_OK.0 && !body.is_empty() => body,
        // The response code is not 200, or the body is empty or missing.
        _ => {
            callback(None);
            return;
        }
    };
    state.borrow().histograms.record(
        "PrivateMetrics.DataUploadConfig.DownloadSize",
        (body.len() / 1024) as i64,
    );
    callback(C::parse_from_string(&body));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{install_simple_url_loader_environment, FakeUrlLoaderFactory};

    /// A stand-in for `DataUploadConfig`. The test bytes are the marker
    /// `DataUploadConfig:` and the key. Any other bytes are not a config, which is
    /// the wrong type of message in the C++ test.
    #[derive(Debug, PartialEq, Eq)]
    struct TestConfig {
        public_key: String,
    }

    impl DataUploadConfigMessage for TestConfig {
        fn parse_from_string(bytes: &[u8]) -> Option<Self> {
            let key = bytes.strip_prefix(b"DataUploadConfig:")?;
            Some(Self {
                public_key: String::from_utf8(key.to_vec()).ok()?,
            })
        }
    }

    fn valid_config() -> Vec<u8> {
        b"DataUploadConfig:test_public_key".to_vec()
    }

    /// The callback result, shared with the test.
    type Outcome = Rc<RefCell<Option<Option<TestConfig>>>>;

    fn recording_callback(result: &Outcome) -> DataUploadConfigCallback<TestConfig> {
        let result = result.clone();
        Box::new(move |config| *result.borrow_mut() = Some(config))
    }

    fn setup(
        queue: &TaskQueue,
    ) -> (
        Rc<FakeUrlLoaderFactory>,
        DataUploadConfigDownloader<TestConfig>,
    ) {
        install_simple_url_loader_environment(queue);
        let factory = FakeUrlLoaderFactory::new();
        let downloader = DataUploadConfigDownloader::new(
            queue.clone(),
            Some(factory.as_factory()),
            Histograms::default(),
        );
        (factory, downloader)
    }

    #[test]
    fn returns_valid_data_upload_config() {
        let queue = TaskQueue::default();
        let (factory, downloader) = setup(&queue);
        factory.add_response(DATA_UPLOAD_CONFIG_GSTATIC_URL, &valid_config(), 200);
        let result = Rc::new(RefCell::new(None));
        downloader.fetch_data_upload_config(recording_callback(&result));
        assert!(downloader.has_pending_request_for_testing());
        queue.run_until_idle();
        let config = result.borrow_mut().take().flatten();
        assert_eq!(
            config.map(|c| c.public_key),
            Some("test_public_key".to_owned())
        );
        assert!(!downloader.has_pending_request_for_testing());
    }

    #[test]
    fn returns_valid_data_upload_config_with_retry() {
        let queue = TaskQueue::default();
        let (factory, downloader) = setup(&queue);
        let result = Rc::new(RefCell::new(None));
        // The first call gets a 5XX error, which the loader retries.
        downloader.fetch_data_upload_config(recording_callback(&result));
        assert!(downloader.has_pending_request_for_testing());
        factory.simulate_response_for_pending_request(DATA_UPLOAD_CONFIG_GSTATIC_URL, b"", 500);
        // The second call, while the first request is in progress, does nothing.
        factory.add_response(DATA_UPLOAD_CONFIG_GSTATIC_URL, &valid_config(), 200);
        downloader.fetch_data_upload_config(recording_callback(&result));
        assert!(downloader.has_pending_request_for_testing());
        queue.run_until_idle();
        let config = result.borrow_mut().take().flatten();
        assert_eq!(
            config.map(|c| c.public_key),
            Some("test_public_key".to_owned())
        );
        assert!(!downloader.has_pending_request_for_testing());
    }

    #[test]
    fn returns_invalid_protocol_buffer_as_none() {
        let queue = TaskQueue::default();
        let (factory, downloader) = setup(&queue);
        // The bytes of a different message type are not a config.
        factory.add_response(
            DATA_UPLOAD_CONFIG_GSTATIC_URL,
            b"EncryptionConfig:test_public_key",
            200,
        );
        let result = Rc::new(RefCell::new(None));
        downloader.fetch_data_upload_config(recording_callback(&result));
        assert!(downloader.has_pending_request_for_testing());
        queue.run_until_idle();
        assert_eq!(result.borrow_mut().take(), Some(None));
        assert!(!downloader.has_pending_request_for_testing());
    }

    #[test]
    fn returns_empty_response_as_none() {
        let queue = TaskQueue::default();
        let (factory, downloader) = setup(&queue);
        factory.add_response(DATA_UPLOAD_CONFIG_GSTATIC_URL, b"", 200);
        let result = Rc::new(RefCell::new(None));
        downloader.fetch_data_upload_config(recording_callback(&result));
        assert!(downloader.has_pending_request_for_testing());
        queue.run_until_idle();
        assert_eq!(result.borrow_mut().take(), Some(None));
        assert!(!downloader.has_pending_request_for_testing());
    }

    #[test]
    fn fetch_without_factory_does_nothing() {
        let queue = TaskQueue::default();
        let downloader = DataUploadConfigDownloader::<TestConfig>::new(
            queue.clone(),
            None,
            Histograms::default(),
        );
        let result = Rc::new(RefCell::new(None));
        downloader.fetch_data_upload_config(recording_callback(&result));
        queue.run_until_idle();
        assert!(!downloader.has_pending_request_for_testing());
        assert!(result.borrow().is_none());
    }
}
