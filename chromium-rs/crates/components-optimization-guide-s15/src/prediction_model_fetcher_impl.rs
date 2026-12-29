// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/delivery/prediction_model_fetcher_impl.{h,cc}`.
//!
//! The C++ creates a `network::SimpleURLLoader` with the variations header and
//! uploads the serialized `GetModelsRequest` with `DownloadToStringOfUnboundedSizeUntilCrashAndDie`.
//! The request goes through the [`ModelsUrlLoader`] trait instead. A loader
//! starts the request and calls back once with the body, the net error and the
//! response code. Dropping the returned [`ModelsLoadInFlight`] cancels the
//! request, as destroying the C++ `url_loader_` does. The completion must not
//! run inside `start`, because the fetcher stores the in-flight handle only
//! after `start` returns.
//!
//! The fetcher state is in an `Rc<RefCell<_>>`, and the completion holds a
//! `Weak` to it, so a completion that arrives after the fetcher is dropped does
//! nothing. No `RefCell` borrow is held while a callback runs.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_proto::components::optimization_guide::proto::common_types::RequestContext;
use chromium_proto::components::optimization_guide::proto::models::{
    GetModelsRequest, GetModelsResponse, ModelInfo,
};
use chromium_proto::wire::Message;
use components_optimization_guide_s2::model_util::get_string_name_for_optimization_target;
use components_optimization_guide_s4::prediction_model_fetcher::{
    ModelsFetchedCallback, PredictionModelFetchError, PredictionModelFetcher,
};
use components_optimization_guide_s6::optimization_guide_util::get_client_origin_info;
use components_prefs_s1::pref_registry_simple::LanguageTag;
use net_base_s1::url_util::append_or_replace_query_parameter;
use net_base_s2::net_error_list::{Error, OK};
use net_http_s1::http_status_code::HttpStatusCode;
use url_parse_s1::Url;
use url_s2::gurl::GURL;

/// `"OptimizationGuide.PredictionModelFetcher.GetModelsResponse.Status"`.
pub const GET_MODELS_RESPONSE_STATUS_HISTOGRAM: &str =
    "OptimizationGuide.PredictionModelFetcher.GetModelsResponse.Status";
/// `"OptimizationGuide.PredictionModelFetcher.GetModelsResponse.NetErrorCode"`.
pub const GET_MODELS_RESPONSE_NET_ERROR_CODE_HISTOGRAM: &str =
    "OptimizationGuide.PredictionModelFetcher.GetModelsResponse.NetErrorCode";
/// The content type of the upload, `"application/x-protobuf"`.
pub const GET_MODELS_REQUEST_CONTENT_TYPE: &str = "application/x-protobuf";

/// The request that the C++ builds in `FetchOptimizationGuideServiceModels`:
/// a POST of the serialized `GetModelsRequest`, sent without credentials.
#[derive(Clone, Debug, PartialEq)]
pub struct ModelsRequest {
    /// `resource_request->url`: the URL with the `key` query parameter.
    pub url: GURL,
    /// `resource_request->method`, always `"POST"`.
    pub method: &'static str,
    /// `credentials_mode`: `kOmit` in the C++, so this is always `false`.
    pub include_credentials: bool,
    /// The body that `AttachStringForUpload` sends.
    pub body: Vec<u8>,
    /// The content type of the body.
    pub content_type: &'static str,
}

/// What the C++ reads from the finished `SimpleURLLoader` in
/// `OnURLLoadComplete`.
#[derive(Clone, Debug, PartialEq)]
pub struct ModelsLoadResult {
    /// The response body. `None` where the C++ gives `std::nullopt`.
    pub body: Option<Vec<u8>>,
    /// `url_loader_->NetError()`.
    pub net_error: Error,
    /// `ResponseInfo()->headers->response_code()`. `None` where the C++ has no
    /// response info or no headers, so the fetcher uses -1.
    pub response_code: Option<i32>,
}

/// The request in progress. Dropping it cancels the request.
pub trait ModelsLoadInFlight {}

/// Stands in for the `SharedURLLoaderFactory` and the `SimpleURLLoader` that the
/// C++ creates. `start` creates the loader with the variations header for a
/// request that is not incognito and not signed in, as
/// `variations::CreateSimpleURLLoaderWithVariationsHeader` does, and sends the
/// request. `on_complete` runs once, later, with the outcome.
///
/// The body is read whole, with no limit of its own. The only bound is the
/// largest size that `base::ByteSize::Max()` gives, which is `i64::MAX` bytes:
/// the C++ `DownloadToStringOfUnboundedSizeUntilCrashAndDie` uses that bound.
/// An implementation must give the body as `Some(bytes)` only if it read all of
/// the response within that bound, and must not truncate it.
pub trait ModelsUrlLoader {
    fn start(
        &self,
        request: ModelsRequest,
        on_complete: Box<dyn FnOnce(ModelsLoadResult)>,
    ) -> Box<dyn ModelsLoadInFlight>;
}

/// The values that the C++ constructor and `FetchOptimizationGuideServiceModels`
/// read from the features, the version info and the platform.
#[derive(Clone, Debug, PartialEq)]
pub struct PredictionModelFetcherConfig {
    /// `optimization_guide_service_get_models_url`, before the key is added.
    pub optimization_guide_service_get_models_url: GURL,
    /// `features::GetOptimizationGuideServiceAPIKey()`. The caller computes it
    /// from the command line and the API key cache.
    pub api_key: String,
    /// `version_info::GetVersionNumber()`.
    pub version_number: String,
    /// The `BUILDFLAG(IS_CHROMEOS)` of `GetClientOriginInfo`.
    pub is_chromeos: bool,
}

/// Shared state. The completion holds a `Weak` to it.
struct FetcherState {
    /// `models_fetched_callback_`.
    models_fetched_callback: Option<ModelsFetchedCallback>,
    /// `pending_models_request_`. The C++ keeps it after the response, until the
    /// next fetch replaces it.
    pending_models_request: Option<GetModelsRequest>,
    /// `url_loader_`: set while a request is in progress.
    url_loader: Option<Box<dyn ModelsLoadInFlight>>,
    histograms: Histograms,
}

/// `optimization_guide::PredictionModelFetcherImpl`.
pub struct PredictionModelFetcherImpl {
    state: Rc<RefCell<FetcherState>>,
    /// `optimization_guide_service_get_models_url_`, with the key added.
    optimization_guide_service_get_models_url: GURL,
    /// `url_loader_factory_`.
    url_loader: Rc<dyn ModelsUrlLoader>,
    version_number: String,
    is_chromeos: bool,
}

impl PredictionModelFetcherImpl {
    /// `PredictionModelFetcherImpl(url_loader_factory, url)`. The constructor
    /// adds the `key` query parameter to the URL, as the C++ does.
    ///
    /// # Panics
    ///
    /// Panics if the URL is not https, as the C++ `CHECK` does.
    pub fn new(
        url_loader: Rc<dyn ModelsUrlLoader>,
        histograms: Histograms,
        config: PredictionModelFetcherConfig,
    ) -> Self {
        let url = append_or_replace_query_parameter(
            &Url::default(),
            &config.optimization_guide_service_get_models_url,
            "key",
            Some(&config.api_key),
        );
        assert!(url.scheme_is(b"https"), "the get models URL must be https");
        Self {
            state: Rc::new(RefCell::new(FetcherState {
                models_fetched_callback: None,
                pending_models_request: None,
                url_loader: None,
                histograms,
            })),
            optimization_guide_service_get_models_url: url,
            url_loader,
            version_number: config.version_number,
            is_chromeos: config.is_chromeos,
        }
    }

    /// The URL that the requests are sent to, with the `key` parameter.
    pub fn get_models_url(&self) -> &GURL {
        &self.optimization_guide_service_get_models_url
    }

    /// `OnURLLoadComplete`. Runs when the transport completes the request.
    fn on_url_load_complete(state: &Rc<RefCell<FetcherState>>, result: ModelsLoadResult) {
        let response_code = result.response_code.unwrap_or(-1);
        let body = result.body.unwrap_or_default();
        Self::handle_response(state, &body, result.net_error, response_code);
        // `url_loader_.reset()`. The borrow ends first, since dropping the
        // handle may run code of the transport.
        let url_loader = state.borrow_mut().url_loader.take();
        drop(url_loader);
    }

    /// `HandleResponse`.
    fn handle_response(
        state: &Rc<RefCell<FetcherState>>,
        get_models_response_data: &[u8],
        net_status: Error,
        response_code: i32,
    ) {
        let (histograms, target_names) = {
            let borrowed = state.borrow();
            let target_names: Vec<&'static str> = borrowed
                .pending_models_request
                .as_ref()
                .map(|request| {
                    request
                        .requested_models
                        .iter()
                        .map(|model_info: &ModelInfo| {
                            get_string_name_for_optimization_target(
                                model_info.optimization_target(),
                            )
                        })
                        .collect()
                })
                .unwrap_or_default();
            (borrowed.histograms.clone(), target_names)
        };

        if (0..=HttpStatusCode::HTTP_VERSION_NOT_SUPPORTED.0).contains(&response_code) {
            histograms.record(
                GET_MODELS_RESPONSE_STATUS_HISTOGRAM,
                i64::from(response_code),
            );
        }
        // Net error codes are negative, but histogram samples must be positive.
        let sample = -i64::from(net_status);
        histograms.record(GET_MODELS_RESPONSE_NET_ERROR_CODE_HISTOGRAM, sample);
        for target_name in target_names {
            histograms.record(
                &format!("{GET_MODELS_RESPONSE_NET_ERROR_CODE_HISTOGRAM}.{target_name}"),
                sample,
            );
        }

        if net_status == OK && response_code == HttpStatusCode::HTTP_OK.0 {
            if let Ok(get_models_response) = GetModelsResponse::decode(get_models_response_data) {
                let callback = state.borrow_mut().models_fetched_callback.take();
                if let Some(callback) = callback {
                    callback(Ok(get_models_response));
                }
                return;
            }
        }

        let error = if response_code == HttpStatusCode::HTTP_BAD_REQUEST.0 {
            PredictionModelFetchError::NotRetryable
        } else {
            PredictionModelFetchError::Retryable
        };
        let callback = state.borrow_mut().models_fetched_callback.take();
        if let Some(callback) = callback {
            callback(Err(error));
        }
    }
}

impl PredictionModelFetcher for PredictionModelFetcherImpl {
    /// `FetchOptimizationGuideServiceModels`. Returns whether a request was
    /// started. A request is not started while another one is in progress, or
    /// when there are no models to request. In the second case the callback
    /// runs at once with a retryable error.
    fn fetch_optimization_guide_service_models(
        &mut self,
        models_request_info: &[ModelInfo],
        request_context: RequestContext,
        locale: &dyn LanguageTag,
        models_fetched_callback: ModelsFetchedCallback,
    ) -> bool {
        if self.state.borrow().url_loader.is_some() {
            return false;
        }

        // If there are no models to request, do not make a GetModelsRequest.
        if models_request_info.is_empty() {
            models_fetched_callback(Err(PredictionModelFetchError::Retryable));
            return false;
        }

        let mut get_models_request = GetModelsRequest {
            request_context: Some(request_context),
            locale: Some(locale.tag_string().to_owned()),
            ..GetModelsRequest::default()
        };
        let mut origin_info = get_client_origin_info(self.is_chromeos);
        origin_info.version = Some(self.version_number.clone());
        get_models_request.origin_info = Some(origin_info);
        get_models_request
            .requested_models
            .extend(models_request_info.iter().cloned());
        let body = get_models_request.encode();

        let request = ModelsRequest {
            url: self.optimization_guide_service_get_models_url.clone(),
            method: "POST",
            include_credentials: false,
            body,
            content_type: GET_MODELS_REQUEST_CONTENT_TYPE,
        };

        {
            let mut state = self.state.borrow_mut();
            state.pending_models_request = Some(get_models_request);
            state.models_fetched_callback = Some(models_fetched_callback);
        }

        let weak: Weak<RefCell<FetcherState>> = Rc::downgrade(&self.state);
        let on_complete = Box::new(move |result: ModelsLoadResult| {
            if let Some(state) = weak.upgrade() {
                Self::on_url_load_complete(&state, result);
            }
        });
        let url_loader = self.url_loader.start(request, on_complete);
        self.state.borrow_mut().url_loader = Some(url_loader);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::rc::Weak;

    use chromium_proto::components::optimization_guide::proto::models::OptimizationTarget;
    use net_base_s1::url_util::get_value_for_key_in_query;
    use net_base_s2::net_error_list::ERR_HTTP_RESPONSE_CODE_FAILURE;
    use net_http_s1::http_status_code::HttpStatusCode;
    use url_parse_s1::gurl;

    const OPTIMIZATION_GUIDE_SERVICE_URL: &str = "https://optimizationguideservice.com/";
    const NET_ERROR_CODE_PAINFUL_PAGE_LOAD_HISTOGRAM: &str =
        "OptimizationGuide.PredictionModelFetcher.GetModelsResponse.NetErrorCode.PainfulPageLoad";

    /// `base::i18n::GetKnownLanguageTag("en-US")`.
    struct EnUs;

    impl LanguageTag for EnUs {
        fn tag_string(&self) -> &str {
            "en-US"
        }
    }

    /// One request that has not completed.
    struct PendingRequest {
        id: u64,
        request: ModelsRequest,
        on_complete: Box<dyn FnOnce(ModelsLoadResult)>,
    }

    #[derive(Default)]
    struct FakeLoaderState {
        next_id: u64,
        pending: Vec<PendingRequest>,
    }

    /// Stands in for `network::TestURLLoaderFactory`. A request stays pending
    /// until a test answers it with `simulate_response_for_pending_request`.
    #[derive(Clone, Default)]
    struct FakeModelsUrlLoader {
        state: Rc<RefCell<FakeLoaderState>>,
    }

    /// The handle of a pending request. Dropping it removes the request, as
    /// destroying the C++ `SimpleURLLoader` cancels it.
    struct FakeInFlight {
        id: u64,
        state: Weak<RefCell<FakeLoaderState>>,
    }

    impl ModelsLoadInFlight for FakeInFlight {}

    impl Drop for FakeInFlight {
        fn drop(&mut self) {
            let Some(state) = self.state.upgrade() else {
                return;
            };
            let removed = {
                let mut borrowed = state.borrow_mut();
                let index = borrowed
                    .pending
                    .iter()
                    .position(|entry| entry.id == self.id);
                index.map(|index| borrowed.pending.remove(index))
            };
            drop(removed);
        }
    }

    impl ModelsUrlLoader for FakeModelsUrlLoader {
        fn start(
            &self,
            request: ModelsRequest,
            on_complete: Box<dyn FnOnce(ModelsLoadResult)>,
        ) -> Box<dyn ModelsLoadInFlight> {
            let id = {
                let mut state = self.state.borrow_mut();
                state.next_id += 1;
                let id = state.next_id;
                state.pending.push(PendingRequest {
                    id,
                    request,
                    on_complete,
                });
                id
            };
            Box::new(FakeInFlight {
                id,
                state: Rc::downgrade(&self.state),
            })
        }
    }

    impl FakeModelsUrlLoader {
        fn num_pending(&self) -> usize {
            self.state.borrow().pending.len()
        }

        fn pending_requests(&self) -> Vec<ModelsRequest> {
            self.state
                .borrow()
                .pending
                .iter()
                .map(|entry| entry.request.clone())
                .collect()
        }

        /// `SimulateResponseForPendingRequest` with `kUrlMatchPrefix`. The
        /// answer mirrors the `SimpleURLLoader`: a status of 400 or more is a net
        /// error, and then the body is not given.
        fn simulate_response_for_pending_request(
            &self,
            url_prefix: &str,
            content: &[u8],
            http_status: HttpStatusCode,
        ) -> bool {
            let entry = {
                let mut state = self.state.borrow_mut();
                let index = state
                    .pending
                    .iter()
                    .position(|entry| entry.request.url.spec().starts_with(url_prefix.as_bytes()));
                index.map(|index| state.pending.remove(index))
            };
            let Some(entry) = entry else {
                return false;
            };
            let net_error = if http_status.0 >= 400 {
                ERR_HTTP_RESPONSE_CODE_FAILURE
            } else {
                OK
            };
            let body = (net_error == OK).then(|| content.to_vec());
            (entry.on_complete)(ModelsLoadResult {
                body,
                net_error,
                response_code: Some(http_status.0),
            });
            true
        }
    }

    /// The test fixture: `PredictionModelFetcherTest`.
    struct Fixture {
        loader: FakeModelsUrlLoader,
        histograms: Histograms,
        prediction_model_fetcher: PredictionModelFetcherImpl,
        models_fetched: Rc<Cell<bool>>,
        last_fetch_error: Rc<Cell<Option<PredictionModelFetchError>>>,
    }

    impl Fixture {
        fn new() -> Self {
            let loader = FakeModelsUrlLoader::default();
            let histograms = Histograms::default();
            let prediction_model_fetcher = PredictionModelFetcherImpl::new(
                Rc::new(loader.clone()),
                histograms.clone(),
                PredictionModelFetcherConfig {
                    optimization_guide_service_get_models_url: gurl(OPTIMIZATION_GUIDE_SERVICE_URL),
                    api_key: "test-api-key".to_owned(),
                    version_number: "1.0.0.0".to_owned(),
                    is_chromeos: false,
                },
            );
            Self {
                loader,
                histograms,
                prediction_model_fetcher,
                models_fetched: Rc::new(Cell::new(false)),
                last_fetch_error: Rc::new(Cell::new(None)),
            }
        }

        /// `OnModelsFetched`.
        fn on_models_fetched_callback(&self) -> ModelsFetchedCallback {
            let models_fetched = self.models_fetched.clone();
            let last_fetch_error = self.last_fetch_error.clone();
            Box::new(move |get_models_response| match get_models_response {
                Ok(_) => models_fetched.set(true),
                Err(error) => last_fetch_error.set(Some(error)),
            })
        }

        /// `FetchModels`: fetches and runs until idle.
        fn fetch_models(
            &mut self,
            models_request_info: &[ModelInfo],
            request_context: RequestContext,
            locale: &dyn LanguageTag,
        ) -> bool {
            let callback = self.on_models_fetched_callback();
            self.prediction_model_fetcher
                .fetch_optimization_guide_service_models(
                    models_request_info,
                    request_context,
                    locale,
                    callback,
                )
        }

        /// `SimulateResponse`: a response to any pending request with the URL prefix.
        fn simulate_response(&self, content: &[u8], http_status: HttpStatusCode) -> bool {
            self.loader.simulate_response_for_pending_request(
                OPTIMIZATION_GUIDE_SERVICE_URL,
                content,
                http_status,
            )
        }

        /// `VerifyHasPendingFetchRequests`.
        fn verify_has_pending_fetch_requests(&self) {
            assert!(self.loader.num_pending() >= 1);
            for pending_request in self.loader.pending_requests() {
                assert_eq!(pending_request.method, "POST");
                assert!(get_value_for_key_in_query(&pending_request.url, "key").is_some());
            }
        }

        fn painful_page_load_model() -> ModelInfo {
            ModelInfo {
                optimization_target: Some(
                    OptimizationTarget::OPTIMIZATION_TARGET_PAINFUL_PAGE_LOAD,
                ),
                ..ModelInfo::default()
            }
        }
    }

    #[test]
    fn fetch_optimization_guide_service_models() {
        let mut fixture = Fixture::new();
        assert!(fixture.fetch_models(
            &[Fixture::painful_page_load_model()],
            RequestContext::CONTEXT_BATCH_UPDATE_MODELS,
            &EnUs,
        ));
        fixture.verify_has_pending_fetch_requests();

        assert!(fixture.simulate_response(b"", HttpStatusCode::HTTP_OK));
        assert!(fixture.models_fetched.get());
    }

    /// Tests 404 response from request.
    #[test]
    fn fetch_returned_404() {
        let mut fixture = Fixture::new();
        assert!(fixture.fetch_models(
            &[Fixture::painful_page_load_model()],
            RequestContext::CONTEXT_BATCH_UPDATE_MODELS,
            &EnUs,
        ));
        // Send a 404 to HintsFetcher.
        fixture.simulate_response(b"", HttpStatusCode::HTTP_NOT_FOUND);
        assert!(!fixture.models_fetched.get());
        assert_eq!(
            fixture.last_fetch_error.get(),
            Some(PredictionModelFetchError::Retryable)
        );
        assert_eq!(
            fixture
                .histograms
                .samples(GET_MODELS_RESPONSE_STATUS_HISTOGRAM),
            vec![i64::from(HttpStatusCode::HTTP_NOT_FOUND.0)]
        );

        // Net error codes are negative but UMA histograms require positive values.
        assert_eq!(
            fixture
                .histograms
                .samples(GET_MODELS_RESPONSE_NET_ERROR_CODE_HISTOGRAM),
            vec![-ERR_HTTP_RESPONSE_CODE_FAILURE as i64]
        );
        assert_eq!(
            fixture
                .histograms
                .samples(NET_ERROR_CODE_PAINFUL_PAGE_LOAD_HISTOGRAM),
            vec![-ERR_HTTP_RESPONSE_CODE_FAILURE as i64]
        );
    }

    /// Tests 400 Bad Request response from request.
    #[test]
    fn fetch_returned_400() {
        let mut fixture = Fixture::new();
        assert!(fixture.fetch_models(
            &[Fixture::painful_page_load_model()],
            RequestContext::CONTEXT_BATCH_UPDATE_MODELS,
            &EnUs,
        ));
        fixture.simulate_response(b"", HttpStatusCode::HTTP_BAD_REQUEST);
        assert!(!fixture.models_fetched.get());
        assert_eq!(
            fixture.last_fetch_error.get(),
            Some(PredictionModelFetchError::NotRetryable)
        );
        assert_eq!(
            fixture
                .histograms
                .samples(GET_MODELS_RESPONSE_STATUS_HISTOGRAM),
            vec![i64::from(HttpStatusCode::HTTP_BAD_REQUEST.0)]
        );

        // Net error codes are negative but UMA histograms require positive values.
        assert_eq!(
            fixture
                .histograms
                .samples(GET_MODELS_RESPONSE_NET_ERROR_CODE_HISTOGRAM),
            vec![-ERR_HTTP_RESPONSE_CODE_FAILURE as i64]
        );
        assert_eq!(
            fixture
                .histograms
                .samples(NET_ERROR_CODE_PAINFUL_PAGE_LOAD_HISTOGRAM),
            vec![-ERR_HTTP_RESPONSE_CODE_FAILURE as i64]
        );
    }

    #[test]
    fn fetch_return_bad_response() {
        let mut fixture = Fixture::new();
        assert!(fixture.fetch_models(
            &[Fixture::painful_page_load_model()],
            RequestContext::CONTEXT_BATCH_UPDATE_MODELS,
            &EnUs,
        ));
        fixture.verify_has_pending_fetch_requests();
        assert!(fixture.simulate_response(b"not proto", HttpStatusCode::HTTP_OK));
        assert!(!fixture.models_fetched.get());
        assert_eq!(
            fixture.last_fetch_error.get(),
            Some(PredictionModelFetchError::Retryable)
        );
    }

    #[test]
    fn empty_model_info() {
        let mut fixture = Fixture::new();
        assert!(!fixture.fetch_models(&[], RequestContext::CONTEXT_BATCH_UPDATE_MODELS, &EnUs,));

        assert!(!fixture.models_fetched.get());
        assert_eq!(
            fixture.last_fetch_error.get(),
            Some(PredictionModelFetchError::Retryable)
        );
    }
}
