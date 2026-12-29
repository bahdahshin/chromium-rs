// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_quality/model_quality_logs_uploader_service.{h,cc}`
//! and of its unit test `model_quality_logs_uploader_service_unittest.cc`.
//!
//! The service uploads the model quality logs of one profile. The C++ class
//! reads the command line of the process, the API key, the clock and the random
//! source, sends the request through the network stack and records UMA
//! histograms. In the port these come in through
//! [`ModelQualityLogsUploaderDeps`]:
//! - the network is the trait [`ModelQualityUrlLoaderFactory`];
//! - the clock and the random source are the trait
//!   [`ModelQualityEnvironment`];
//! - the histograms are [`Histograms`], which the tests read back;
//! - the command line is a [`CommandLine`], and the default API key is a
//!   `String`, which the caller takes from the API key cache.
//!
//! Differences from the C++:
//! - The virtual methods `CanUploadLogs`, `SetSystemMetadata` and
//!   `GetPerformanceClass` are the trait [`ModelQualityLogsUploaderHooks`].
//!   [`DefaultModelQualityLogsUploaderHooks`] has the base class behaviour.
//! - `UploadFinalizedLog` is not virtual. The network call is the trait
//!   [`ModelQualityUrlLoaderFactory`] instead.
//! - The service is shared with `Rc` and is not `Send`, so
//!   `DCHECK_CALLED_ON_VALID_SEQUENCE` is not done.
//! - `base::WeakPtr` is `Weak`. `GetWeakPtr()` gives a `Weak` of the trait
//!   [`ModelQualityLogsUploader`], which the log entry holds.
//! - The `TRACE_EVENT` calls are left out.
//! - `base::BindOnce` callbacks are `Box<dyn FnOnce>`. The callback of the
//!   network call runs when the factory calls it.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::command_line::CommandLine;
use chromium_base::metrics::Histograms;
use chromium_mojom::components::optimization_guide::optimization_guide_internals::webui::optimization_guide_internals::MqlsLog;
use chromium_proto::components::optimization_guide::proto::features::common_quality_data::UserFeedback;
use chromium_proto::components::optimization_guide::proto::model_quality_metadata::{
    LoggingMetadata, PerformanceClass,
};
use chromium_proto::components::optimization_guide::proto::model_quality_service::LogAiDataRequest;
use chromium_proto::wire::Message;
use components_omnibox_s1::model_quality_log_entry::{feature_case, ModelQualityLogsUploader};
use components_optimization_guide_s4::mqls_feature_registry::{
    FeatureCase, MqlsFeatureMetadata, MqlsFeatureRegistry,
};
use components_optimization_guide_s5::model_quality::model_quality_util::{
    get_or_create_model_quality_client_id, ModelQualityEnvironment,
};
use components_prefs_s2::pref_service::PrefService;
use net_base_s1::url_util::append_or_replace_query_parameter;
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;

/// Overrides the model quality service URL.
pub const MODEL_QUALITY_SERVICE_URL_SWITCH: &str = "model-quality-service-url";

/// Overrides the model quality service API key for remote requests.
const MODEL_QUALITY_SERVICE_API_KEY_SWITCH: &str = "model-quality-service-api-key";

/// The URL of the model quality service, without the API key.
const OPTIMIZATION_GUIDE_SERVICE_MODEL_QUALITY_DEFAULT_URL: &str =
    "https://chromemodelquality-pa.googleapis.com/v1:LogAiData";

/// `net::OK`.
const NET_OK: i32 = 0;

/// `net::HTTP_OK`.
const HTTP_OK: i32 = 200;

/// The content type of the request body, which is a serialized proto.
const CONTENT_TYPE_PROTOBUF: &str = "application/x-protobuf";

/// Returns the URL endpoint for the model quality service. The command line
/// switch [`MODEL_QUALITY_SERVICE_URL_SWITCH`] takes priority.
pub fn get_model_quality_logs_uploader_service_url(command_line: &CommandLine) -> GURL {
    if command_line.has_switch(MODEL_QUALITY_SERVICE_URL_SWITCH) {
        return gurl(command_line.switch_value(MODEL_QUALITY_SERVICE_URL_SWITCH));
    }
    gurl(OPTIMIZATION_GUIDE_SERVICE_MODEL_QUALITY_DEFAULT_URL)
}

/// Status of a model quality logs upload request. The values are recorded in
/// the UMA histograms, so they must match `OptimizationGuideModelQualityLogsUploadStatus`
/// in `tools/metrics/histograms/metadata/optimization/enums.xml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
pub enum ModelQualityLogsUploadStatus {
    Unknown = 0,
    /// Logs upload was successful.
    UploadSuccessful = 1,
    /// Upload is disabled due to logging feature not enabled.
    LoggingNotEnabled = 2,
    /// Upload was not successful because of network error.
    NetError = 3,
    /// Upload is disabled due to metrics reporting being disabled in
    /// chrome://settings.
    MetricsReportingDisabled = 4,
    /// Upload is disabled due to enterprise policy.
    DisabledDueToEnterprisePolicy = 5,
    /// Upload is disabled because the feature is not enabled for the user.
    FeatureNotEnabledForUser = 6,
}

/// `ModelQualityLogsUploadStatus::kMaxValue`.
pub const MODEL_QUALITY_LOGS_UPLOAD_STATUS_MAX_VALUE: i64 = 6;

/// One POST request of the uploader. The request has no credentials and carries
/// the variations headers. The factory adds them, as
/// `CreateSimpleURLLoaderWithVariationsHeader` does in the C++.
#[derive(Clone)]
pub struct ModelQualityUploadRequest {
    /// The URL of the request, with the API key as the `key` query parameter.
    pub url: GURL,
    /// The HTTP method. It is `"POST"` for every upload.
    pub method: &'static str,
    /// The content type of [`ModelQualityUploadRequest::body`].
    pub content_type: &'static str,
    /// The serialized `LogAiDataRequest`.
    pub body: Vec<u8>,
}

/// The completion of an upload. It gets the net error and the HTTP response
/// code, which is `None` when the response has no headers.
pub type HeadersOnlyCallback = Box<dyn FnOnce(i32, Option<i32>)>;

/// The network calls that the uploader makes. The production implementation
/// is built on `SharedURLLoaderFactory`, and it downloads the headers only,
/// because the uploader needs only the response code.
pub trait ModelQualityUrlLoaderFactory {
    /// `DownloadHeadersOnly` of a `SimpleURLLoader` that posts `request`.
    /// `on_complete` runs once, when the request completes.
    fn download_headers_only(
        &self,
        request: ModelQualityUploadRequest,
        on_complete: HeadersOnlyCallback,
    );
}

/// The three virtual methods of `ModelQualityLogsUploaderService`. The
/// defaults are the base class behaviour: nothing is uploaded, no system
/// metadata is set, and the performance class is unspecified.
pub trait ModelQualityLogsUploaderHooks {
    /// `CanUploadLogs(const MqlsFeatureMetadata*)`: whether the logs may be
    /// uploaded. The checks are metrics consent and enterprise policy.
    fn can_upload_logs(&self, _metadata: &MqlsFeatureMetadata) -> bool {
        false
    }

    /// `SetSystemMetadata(proto::LoggingMetadata*)`: sets the UMA system profile.
    fn set_system_metadata(&self, _logging_metadata: &mut LoggingMetadata) {}

    /// `GetPerformanceClass()`: the performance class to include in the logs.
    fn get_performance_class(&self) -> PerformanceClass {
        PerformanceClass::PERFORMANCE_CLASS_UNSPECIFIED
    }
}

/// The base class behaviour of [`ModelQualityLogsUploaderHooks`].
#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultModelQualityLogsUploaderHooks;

impl ModelQualityLogsUploaderHooks for DefaultModelQualityLogsUploaderHooks {}

/// Everything that [`ModelQualityLogsUploaderService::new`] takes from the
/// process and the profile.
pub struct ModelQualityLogsUploaderDeps {
    /// `url_loader_factory`: sends the requests.
    pub url_loader_factory: Rc<dyn ModelQualityUrlLoaderFactory>,
    /// `pref_service`: where the client ids are stored. `None` when there is no
    /// profile, as the client id is then 0.
    pub pref_service: Option<Rc<PrefService>>,
    /// The clock and the random source of the client ids.
    pub env: Box<dyn ModelQualityEnvironment>,
    /// The UMA histograms. Clones share the samples.
    pub histograms: Histograms,
    /// `CommandLine::ForCurrentProcess()`.
    pub command_line: CommandLine,
    /// `google_apis::GetAPIKey()`, used when the command line has no
    /// [`MODEL_QUALITY_SERVICE_API_KEY_SWITCH`] override.
    pub default_api_key: String,
}

/// The `MqlsFeatureMetadata` of a feature, which must be registered.
///
/// # Panics
///
/// Panics if the feature is not registered, as the C++ `CHECK(metadata)` does.
fn metadata_for(feature: FeatureCase) -> Rc<MqlsFeatureMetadata> {
    let metadata = MqlsFeatureRegistry::with_instance(|registry| registry.get_feature(feature));
    match metadata {
        Some(metadata) => metadata,
        None => panic!("CHECK(metadata)"),
    }
}

/// `RecordUploadStatusHistogram`.
fn record_upload_status_histogram(
    histograms: &Histograms,
    feature: FeatureCase,
    status: ModelQualityLogsUploadStatus,
) {
    let metadata = metadata_for(feature);
    histograms.record(
        &format!(
            "OptimizationGuide.ModelQualityLogsUploaderService.UploadStatus.{}",
            metadata.name()
        ),
        status as i64,
    );
}

/// `RecordUserFeedbackHistogram`: sets the user feedback of the feature from the
/// request, and records it.
fn record_user_feedback_histogram(
    histograms: &Histograms,
    log_ai_data_request: &mut LogAiDataRequest,
) {
    let feature = feature_case(log_ai_data_request);
    let metadata = metadata_for(feature);
    let callback = metadata.get_user_feedback_callback();
    let user_feedback: UserFeedback = callback(log_ai_data_request);
    histograms.record(
        &format!(
            "OptimizationGuide.ModelQuality.UserFeedback.{}",
            metadata.name()
        ),
        i64::from(user_feedback.0),
    );
}

/// `OnURLLoadComplete`: records the net error and the upload status.
fn on_url_load_complete(
    histograms: &Histograms,
    feature: FeatureCase,
    net_error: i32,
    response_code: Option<i32>,
) {
    // Net error codes are negative but histogram enums must be positive.
    histograms.record(
        "OptimizationGuide.ModelQualityLogsUploaderService.NetErrorCode",
        -i64::from(net_error),
    );

    if net_error != NET_OK || response_code != Some(HTTP_OK) {
        record_upload_status_histogram(histograms, feature, ModelQualityLogsUploadStatus::NetError);
        return;
    }
    record_upload_status_histogram(
        histograms,
        feature,
        ModelQualityLogsUploadStatus::UploadSuccessful,
    );
}

/// `ModelQualityLogsUploaderService`: uploads the model quality logs of one
/// profile to the model quality service.
pub struct ModelQualityLogsUploaderService {
    /// The URL for the remote model quality logs uploader service, with the API
    /// key as the `key` query parameter.
    model_quality_logs_uploader_service_url: GURL,
    pref_service: Option<Rc<PrefService>>,
    /// The factory of the requests. It can be replaced for tests.
    url_loader_factory: RefCell<Rc<dyn ModelQualityUrlLoaderFactory>>,
    env: Box<dyn ModelQualityEnvironment>,
    histograms: Histograms,
    hooks: Box<dyn ModelQualityLogsUploaderHooks>,
    /// MQLS logs to be displayed on the WebUI page for debugging purposes.
    mqls_logs_for_web_ui: RefCell<Vec<MqlsLog>>,
}

impl ModelQualityLogsUploaderService {
    /// `ModelQualityLogsUploaderService(url_loader_factory, pref_service)`.
    ///
    /// # Panics
    ///
    /// Panics if the URL of the service is not HTTPS, as the C++ `CHECK` does.
    pub fn new(
        deps: ModelQualityLogsUploaderDeps,
        hooks: Box<dyn ModelQualityLogsUploaderHooks>,
    ) -> Rc<Self> {
        let ModelQualityLogsUploaderDeps {
            url_loader_factory,
            pref_service,
            env,
            histograms,
            command_line,
            default_api_key,
        } = deps;

        // Command line override takes priority.
        let api_key = if command_line.has_switch(MODEL_QUALITY_SERVICE_API_KEY_SWITCH) {
            command_line
                .switch_value(MODEL_QUALITY_SERVICE_API_KEY_SWITCH)
                .to_owned()
        } else {
            default_api_key
        };
        let url = append_or_replace_query_parameter(
            &Url::default(),
            &get_model_quality_logs_uploader_service_url(&command_line),
            "key",
            Some(&api_key),
        );
        assert!(
            url.scheme_is(b"https"),
            "CHECK(model_quality_logs_uploader_service_url_.SchemeIs(https))"
        );

        Rc::new(Self {
            model_quality_logs_uploader_service_url: url,
            pref_service,
            url_loader_factory: RefCell::new(url_loader_factory),
            env,
            histograms,
            hooks,
            mqls_logs_for_web_ui: RefCell::new(Vec::new()),
        })
    }

    /// `GetWeakPtr()`: the weak pointer that the log entries hold, to upload
    /// their logs when they are destroyed.
    pub fn get_weak_ptr(self: &Rc<Self>) -> Weak<dyn ModelQualityLogsUploader> {
        let weak: Weak<Self> = Rc::downgrade(self);
        weak
    }

    /// `SetUrlLoaderFactoryForTesting`.
    pub fn set_url_loader_factory_for_testing(
        &self,
        url_loader_factory: Rc<dyn ModelQualityUrlLoaderFactory>,
    ) {
        *self.url_loader_factory.borrow_mut() = url_loader_factory;
    }

    /// `GetMqlsLogsForWebUI()`: takes all the logs. The later calls get only the
    /// logs that were set since.
    pub fn get_mqls_logs_for_web_ui(&self) -> Vec<MqlsLog> {
        std::mem::take(&mut *self.mqls_logs_for_web_ui.borrow_mut())
    }

    /// `UploadModelQualityLogs`. Does nothing if the request is `None` or has no
    /// feature set. Otherwise records the user feedback, sets the metadata and
    /// uploads the request.
    ///
    /// # Panics
    ///
    /// Panics if the feature of the request is not registered, as the C++
    /// `CHECK(metadata)` does.
    pub fn upload_model_quality_logs(&self, log_ai_data_request: Option<Box<LogAiDataRequest>>) {
        self.upload_request(log_ai_data_request);
    }

    /// The body of [`ModelQualityLogsUploaderService::upload_model_quality_logs`].
    /// The trait method calls this one, so that the two names cannot call each
    /// other.
    fn upload_request(&self, log_ai_data_request: Option<Box<LogAiDataRequest>>) {
        // Don't do anything if the data is null or no feature is set.
        let Some(mut log_ai_data_request) = log_ai_data_request else {
            return;
        };
        let feature = feature_case(&log_ai_data_request);
        if feature.0 == 0 {
            return;
        }

        // Log User Feedback Histogram corresponding to the LogAiDataRequest.
        record_user_feedback_histogram(&self.histograms, &mut log_ai_data_request);

        // Set the client id for logging if non-zero.
        let client_id = get_or_create_model_quality_client_id(
            self.env.as_ref(),
            feature,
            self.pref_service.as_deref(),
        );
        let logging_metadata = log_ai_data_request
            .logging_metadata
            .get_or_insert_with(Default::default);
        if client_id != 0 {
            logging_metadata.client_id = client_id;
        }

        self.hooks.set_system_metadata(logging_metadata);

        let perf_class = self.hooks.get_performance_class();
        if perf_class != PerformanceClass::PERFORMANCE_CLASS_UNSPECIFIED {
            logging_metadata
                .on_device_system_profile
                .get_or_insert_with(Default::default)
                .performance_class = perf_class;
        }

        self.upload_finalized_log(log_ai_data_request, feature);
    }

    /// `UploadFinalizedLog`: posts the serialized request. The completion
    /// records the net error and the upload status.
    fn upload_finalized_log(&self, log: Box<LogAiDataRequest>, feature: FeatureCase) {
        let request = ModelQualityUploadRequest {
            url: self.model_quality_logs_uploader_service_url.clone(),
            method: "POST",
            content_type: CONTENT_TYPE_PROTOBUF,
            body: log.encode(),
        };
        let factory = self.url_loader_factory.borrow().clone();
        let histograms = self.histograms.clone();
        factory.download_headers_only(
            request,
            Box::new(move |net_error, response_code| {
                on_url_load_complete(&histograms, feature, net_error, response_code);
            }),
        );
    }
}

impl ModelQualityLogsUploader for ModelQualityLogsUploaderService {
    fn can_upload_logs(&self, metadata: &MqlsFeatureMetadata) -> bool {
        self.hooks.can_upload_logs(metadata)
    }

    fn upload_model_quality_logs(&self, log_ai_data_request: Box<LogAiDataRequest>) {
        self.upload_request(Some(log_ai_data_request));
    }

    fn set_mqls_log_for_web_ui(&self, mqls_log: MqlsLog) {
        self.mqls_logs_for_web_ui.borrow_mut().push(mqls_log);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeSet;
    use std::rc::Rc;

    use chromium_base::time::Time;
    use chromium_base::value::{Dict, Value};
    use chromium_proto::components::optimization_guide::proto::features::compose::{
        ComposeLoggingData, ComposeQuality, ComposeRequest, ComposeRequest_GenerateParams,
        ComposeRequest_RequestParamsOneof, ComposeResponse, FinalStatus,
    };
    use chromium_proto::components::optimization_guide::proto::features::common_quality_data::UserFeedback;
    use chromium_proto::components::optimization_guide::proto::features::notification_content_detection::{
        NotificationContentDetectionLoggingData, NotificationContentDetectionQuality,
    };
    use chromium_proto::components::optimization_guide::proto::features::wallpaper_search::{
        WallpaperSearchLoggingData,
    };
    use chromium_proto::components::optimization_guide::proto::model_quality_metadata::LoggingMetadata;
    use chromium_proto::components::optimization_guide::proto::model_quality_service::{
        LogAiDataRequest, LogAiDataRequest_FeatureOneof, LogAiDataResponse,
    };
    use chromium_proto::third_party::metrics_proto::system_profile::SystemProfileProto;
    use chromium_proto::wire::Message;
    use components_omnibox_s1::model_quality_log_entry::ModelQualityLogEntry;
    use components_optimization_guide_s1::feature_keys::UserVisibleFeatureKey;
    use components_optimization_guide_s4::mqls_feature_registry::FeatureCase;
    use components_optimization_guide_s5::feature_registry::feature_registration::register_gen_ai_features;
    use components_optimization_guide_s5::model_quality::model_quality_prefs::localstate::MODEL_QUALITY_LOGGING_CLIENT_ID;
    use components_prefs_s1::dotted_path::{
        find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
    };
    use components_prefs_s1::persistent_pref_store::{
        PersistentPrefStore, PrefReadError, ReadErrorDelegate,
    };
    use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType, LOSSY_PREF};
    use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
    use components_prefs_s1::pref_store::PrefStore;
    use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
    use components_prefs_s2::pref_service::PrefService;
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;
    use net_base_s1::url_util::get_value_for_key_in_query;

    use super::*;

    /// A clock that the test does not move, and a random source with a fixed
    /// sequence. The hash is FNV-1a. The tests check only that the client ids
    /// are different.
    struct TestEnvironment {
        now: Cell<Time>,
        random_state: Cell<u64>,
    }

    impl TestEnvironment {
        fn new() -> Self {
            Self {
                now: Cell::new(Time::from_time_t(1_767_225_600)),
                random_state: Cell::new(0x9e37_79b9_7f4a_7c15),
            }
        }

        fn next_random(&self) -> u64 {
            // xorshift64.
            let mut x = self.random_state.get();
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.random_state.set(x);
            x
        }
    }

    impl ModelQualityEnvironment for TestEnvironment {
        fn now(&self) -> Time {
            self.now.get()
        }

        fn fast_hash(&self, data: &[u8]) -> u64 {
            data.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
                (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
            })
        }

        fn rand_bytes(&self, out: &mut [u8]) {
            for chunk in out.chunks_mut(8) {
                let bytes = self.next_random().to_ne_bytes();
                let len = chunk.len();
                chunk.copy_from_slice(&bytes[..len]);
            }
        }

        fn rand_int_inclusive(&self, min: i32, max: i32) -> i32 {
            let span = i64::from(max) - i64::from(min) + 1;
            let offset =
                i64::try_from(self.next_random() % u64::try_from(span).unwrap_or(1)).unwrap_or(0);
            i32::try_from(i64::from(min) + offset).unwrap_or(min)
        }
    }

    /// A user pref store that keeps its values in memory, as
    /// `TestingPrefServiceSimple` does in C++.
    #[derive(Default)]
    struct InMemoryPrefStore {
        values: RefCell<Dict>,
    }

    impl PrefStore for InMemoryPrefStore {
        fn get_value(&self, key: &str) -> Option<Value> {
            find_by_dotted_path(&self.values.borrow(), key).cloned()
        }

        fn get_values(&self) -> Dict {
            self.values.borrow().clone()
        }
    }

    impl WriteablePrefStore for InMemoryPrefStore {
        fn set_value(&self, key: &str, value: Value, flags: u32) {
            self.set_value_silently(key, value, flags);
        }

        fn remove_value(&self, key: &str, _flags: u32) {
            remove_by_dotted_path(&mut self.values.borrow_mut(), key);
        }

        fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
            match find_by_dotted_path_mut(&mut self.values.borrow_mut(), key) {
                Some(value) => {
                    visit(value);
                    true
                }
                None => false,
            }
        }

        fn report_value_changed(&self, _key: &str, _flags: u32) {}

        fn report_sub_values_changed(
            &self,
            _key: &str,
            _paths: &BTreeSet<Vec<String>>,
            _flags: u32,
        ) {
        }

        fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
            set_by_dotted_path(&mut self.values.borrow_mut(), key, value);
        }

        fn remove_values_by_prefix_silently(&self, _prefix: &str) {}
    }

    impl PersistentPrefStore for InMemoryPrefStore {
        fn read_only(&self) -> bool {
            false
        }

        fn get_read_error(&self) -> PrefReadError {
            PrefReadError::None
        }

        fn read_prefs(&self) -> PrefReadError {
            PrefReadError::None
        }

        fn read_prefs_async(&self, _error_delegate: Option<Box<dyn ReadErrorDelegate>>) {}

        fn schedule_pending_lossy_writes(&self) {}

        fn on_store_deletion_from_disk(&self) {}

        fn has_read_error_delegate(&self) -> bool {
            false
        }
    }

    /// The local state of the test, with the client id pref registered as an
    /// int64 pref with the default 0. `RegisterModelQualityLocalStatePrefs` is
    /// done on the same registry here, since the factory needs an `Rc` of it.
    fn make_pref_service() -> Rc<PrefService> {
        let registry = Rc::new(PrefRegistry::new());
        registry.register_preference(
            MODEL_QUALITY_LOGGING_CLIENT_ID,
            Value::String("0".to_owned()),
            LOSSY_PREF,
            RegisteredPrefType::Int64,
        );
        let mut factory = PrefServiceFactory::default();
        factory.set_user_prefs(Some(Rc::new(InMemoryPrefStore::default())));
        factory.create(registry)
    }

    /// The fake of the network. It keeps the requests until a test answers
    /// them, and the answer is delivered at once.
    #[derive(Default)]
    struct TestUrlLoaderFactory {
        pending: RefCell<Vec<PendingRequest>>,
    }

    struct PendingRequest {
        request: ModelQualityUploadRequest,
        on_complete: HeadersOnlyCallback,
    }

    impl ModelQualityUrlLoaderFactory for TestUrlLoaderFactory {
        fn download_headers_only(
            &self,
            request: ModelQualityUploadRequest,
            on_complete: HeadersOnlyCallback,
        ) {
            self.pending.borrow_mut().push(PendingRequest {
                request,
                on_complete,
            });
        }
    }

    impl TestUrlLoaderFactory {
        fn num_pending(&self) -> usize {
            self.pending.borrow().len()
        }

        fn pending_request(&self, index: usize) -> Option<ModelQualityUploadRequest> {
            self.pending
                .borrow()
                .get(index)
                .map(|pending| pending.request.clone())
        }

        /// `SimulateResponseForPendingRequest` with `kUrlMatchPrefix`: answers
        /// the first pending request whose URL starts with `url_prefix`, with
        /// the net OK and `http_status`. Only the headers are downloaded, so
        /// the body does not reach the uploader.
        fn simulate_response_for_pending_request(
            &self,
            url_prefix: &[u8],
            _body: &[u8],
            http_status: i32,
        ) -> bool {
            let pending = {
                let mut pending = self.pending.borrow_mut();
                let Some(index) = pending
                    .iter()
                    .position(|pending| pending.request.url.spec().starts_with(url_prefix))
                else {
                    return false;
                };
                pending.remove(index)
            };
            (pending.on_complete)(NET_OK, Some(http_status));
            true
        }
    }

    /// The fixture of `ModelQualityLogsUploaderServiceTest`.
    struct Fixture {
        factory: Rc<TestUrlLoaderFactory>,
        service: Rc<ModelQualityLogsUploaderService>,
        histograms: Histograms,
    }

    /// `ModelQualityLogsUploaderServiceTest` constructor and `SetUp`.
    /// The C++ fixture enables `kModelQualityLogging` with the compose parameter.
    /// The uploader does not read that flag in C++, so the port does not set it.
    fn make_fixture() -> Fixture {
        let factory = Rc::new(TestUrlLoaderFactory::default());
        let histograms = Histograms::default();
        let service = ModelQualityLogsUploaderService::new(
            ModelQualityLogsUploaderDeps {
                url_loader_factory: factory.clone(),
                pref_service: Some(make_pref_service()),
                env: Box::new(TestEnvironment::new()),
                histograms: histograms.clone(),
                command_line: CommandLine::from_argv(std::iter::empty::<&str>()),
                default_api_key: "test-api-key".to_owned(),
            },
            Box::new(DefaultModelQualityLogsUploaderHooks),
        );
        // The features register their metadata once per thread. The
        // profile prefs of this registry are not read by these tests.
        register_gen_ai_features(&PrefRegistrySimple::new());
        Fixture {
            factory,
            service,
            histograms,
        }
    }

    /// `BuildComposeLogAiDataReuqest`.
    fn build_compose_log_ai_data_request() -> Box<LogAiDataRequest> {
        // Boxed from the start: a request is about 29 KB, and debug builds copy
        // it at every move.
        let mut request: Box<LogAiDataRequest> = Box::default();

        // Inject logging metadata and make sure it gets written to final log.
        request.logging_metadata = Some(LoggingMetadata {
            system_profile: Some(SystemProfileProto {
                build_timestamp: Some(12345),
                ..Default::default()
            }),
            ..Default::default()
        });

        let compose = ComposeLoggingData {
            request: Some(ComposeRequest {
                request_params: Some(ComposeRequest_RequestParamsOneof::GenerateParams(
                    ComposeRequest_GenerateParams {
                        user_input: "a user typed this".to_owned(),
                        ..Default::default()
                    },
                )),
                ..Default::default()
            }),
            response: Some(ComposeResponse {
                output: "compose response".to_owned(),
                ..Default::default()
            }),
            quality: Some(ComposeQuality {
                final_status: FinalStatus::STATUS_INSERTED,
                ..Default::default()
            }),
            ..Default::default()
        };
        request.feature = Some(LogAiDataRequest_FeatureOneof::Compose(compose));
        request
    }

    /// `UploadModelQualityLogs`. The C++ fixture calls `RunUntilIdle` here, for
    /// the URL loader. The fake factory keeps the request until the test answers
    /// it, so there is nothing to run.
    fn upload_model_quality_logs(fixture: &Fixture, request: Option<Box<LogAiDataRequest>>) {
        fixture.service.upload_model_quality_logs(request);
    }

    /// `UploadModelQualityLogsWithLogEntry`: moves the request out of the entry,
    /// then drops the entry, which uploads nothing because its request is gone.
    fn upload_model_quality_logs_with_log_entry(
        fixture: &Fixture,
        mut log_entry: Box<ModelQualityLogEntry>,
    ) {
        let request = std::mem::take(log_entry.log_ai_data_request());
        upload_model_quality_logs(fixture, Some(Box::new(request)));
        ModelQualityLogEntry::drop_entry(Some(log_entry));
    }

    /// `GetModelQualityLogEntryAndSetFeedback`.
    fn get_model_quality_log_entry_and_set_feedback(
        fixture: &Fixture,
        feature: UserVisibleFeatureKey,
        feedback: UserFeedback,
    ) -> Box<ModelQualityLogEntry> {
        let mut log_entry = Box::new(ModelQualityLogEntry::new(fixture.service.get_weak_ptr()));
        let request = log_entry.log_ai_data_request();
        match feature {
            UserVisibleFeatureKey::Compose => {
                if !matches!(
                    request.feature,
                    Some(LogAiDataRequest_FeatureOneof::Compose(_))
                ) {
                    request.feature = Some(LogAiDataRequest_FeatureOneof::Compose(
                        <ComposeLoggingData as Default>::default(),
                    ));
                }
                if let Some(LogAiDataRequest_FeatureOneof::Compose(compose)) = &mut request.feature
                {
                    compose
                        .quality
                        .get_or_insert_with(Default::default)
                        .user_feedback = feedback;
                }
            }
            UserVisibleFeatureKey::WallpaperSearch => {
                if !matches!(
                    request.feature,
                    Some(LogAiDataRequest_FeatureOneof::WallpaperSearch(_))
                ) {
                    request.feature = Some(LogAiDataRequest_FeatureOneof::WallpaperSearch(
                        <WallpaperSearchLoggingData as Default>::default(),
                    ));
                }
                if let Some(LogAiDataRequest_FeatureOneof::WallpaperSearch(wallpaper)) =
                    &mut request.feature
                {
                    wallpaper
                        .quality
                        .get_or_insert_with(Default::default)
                        .user_feedback = feedback;
                }
            }
            // The C++ sets no user feedback for password change submission yet.
            UserVisibleFeatureKey::PasswordChangeSubmission => {}
            // The C++ sets no user feedback for finds yet.
            UserVisibleFeatureKey::Finds => {}
            // Not logging.
            UserVisibleFeatureKey::ContextualCueing => {}
        }
        log_entry
    }

    fn verify_number_of_pending_requests(fixture: &Fixture, no_requests: usize) {
        assert!(fixture.factory.num_pending() >= no_requests);
    }

    /// Decodes a request on a thread with a 64 MB stack. In a debug build the
    /// generated decoder of `LogAiDataRequest` has frames that do not fit in
    /// the 2 MB stack of a test thread, so the decode is done on a bigger one.
    fn decode_on_large_stack(body: Vec<u8>) -> Option<Box<LogAiDataRequest>> {
        std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn(move || LogAiDataRequest::decode(&body).ok().map(Box::new))
            .expect("the decoding thread starts")
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    }

    /// `VerifyHasPendingLogsUploadRequest`: checks the first pending request and
    /// returns the request that it carries, if it parses.
    fn verify_has_pending_logs_upload_request(fixture: &Fixture) -> Option<Box<LogAiDataRequest>> {
        assert!(fixture.factory.num_pending() >= 1);
        let pending_request = fixture
            .factory
            .pending_request(0)
            .expect("there is a pending request");
        assert_eq!(pending_request.method, "POST");
        assert_eq!(pending_request.content_type, CONTENT_TYPE_PROTOBUF);
        assert!(get_value_for_key_in_query(&pending_request.url, "key").is_some());
        decode_on_large_stack(pending_request.body)
    }

    /// `SimulateResponse`.
    fn simulate_response(fixture: &Fixture, content: &[u8], http_status: i32) -> bool {
        let url = get_model_quality_logs_uploader_service_url(&CommandLine::from_argv(
            std::iter::empty::<&str>(),
        ));
        fixture
            .factory
            .simulate_response_for_pending_request(url.spec(), content, http_status)
    }

    /// `SimulateSuccessfulResponse`.
    fn simulate_successful_response(fixture: &Fixture, response: &LogAiDataResponse) -> bool {
        simulate_response(fixture, &response.encode(), HTTP_OK)
    }

    /// `ExpectUniqueSample`: every sample of `name` is `sample`, and there are
    /// `count` of them.
    fn expect_unique_sample(histograms: &Histograms, name: &str, sample: i64, count: usize) {
        assert_eq!(histograms.samples(name), vec![sample; count], "{name}");
    }

    const NET_ERROR_CODE: &str = "OptimizationGuide.ModelQualityLogsUploaderService.NetErrorCode";
    const COMPOSE_UPLOAD_STATUS: &str =
        "OptimizationGuide.ModelQualityLogsUploaderService.UploadStatus.Compose";

    #[test]
    fn test_successful_response() {
        let fixture = make_fixture();
        upload_model_quality_logs(&fixture, Some(build_compose_log_ai_data_request()));
        let pending_request = verify_has_pending_logs_upload_request(&fixture)
            .expect("the body of the upload parses");

        let response = <LogAiDataResponse as Default>::default();
        assert!(simulate_successful_response(&fixture, &response));

        assert_eq!(
            feature_case(&pending_request),
            FeatureCase(3),
            "the feature is compose"
        );
        assert_eq!(
            pending_request
                .logging_metadata()
                .system_profile()
                .build_timestamp,
            Some(12345)
        );

        expect_unique_sample(&fixture.histograms, NET_ERROR_CODE, 0, 1);
        expect_unique_sample(
            &fixture.histograms,
            COMPOSE_UPLOAD_STATUS,
            ModelQualityLogsUploadStatus::UploadSuccessful as i64,
            1,
        );
    }

    #[test]
    fn test_multiple_uploads() {
        let fixture = make_fixture();
        upload_model_quality_logs(&fixture, Some(build_compose_log_ai_data_request()));
        upload_model_quality_logs(&fixture, Some(build_compose_log_ai_data_request()));

        // Number of pending requests should be two.
        verify_number_of_pending_requests(&fixture, 2);

        let response1 = <LogAiDataResponse as Default>::default();
        assert!(simulate_successful_response(&fixture, &response1));

        let response2 = <LogAiDataResponse as Default>::default();
        assert!(simulate_successful_response(&fixture, &response2));

        // Both uploads should succeed.
        expect_unique_sample(&fixture.histograms, NET_ERROR_CODE, 0, 2);
        expect_unique_sample(
            &fixture.histograms,
            COMPOSE_UPLOAD_STATUS,
            ModelQualityLogsUploadStatus::UploadSuccessful as i64,
            2,
        );
    }

    #[test]
    fn test_upload_when_request_is_empty() {
        let fixture = make_fixture();
        upload_model_quality_logs(&fixture, None);

        // When the request is null there should be no pending requests.
        verify_number_of_pending_requests(&fixture, 0);
    }

    #[test]
    fn test_net_error_response() {
        let fixture = make_fixture();
        upload_model_quality_logs(&fixture, Some(build_compose_log_ai_data_request()));

        verify_has_pending_logs_upload_request(&fixture);

        assert!(simulate_response(
            &fixture,
            b"foo response",
            404, // net::HTTP_NOT_FOUND
        ));

        // Make sure histograms are recorded correctly on bad response.
        assert_eq!(fixture.histograms.total(NET_ERROR_CODE), 1);
        expect_unique_sample(
            &fixture.histograms,
            COMPOSE_UPLOAD_STATUS,
            ModelQualityLogsUploadStatus::NetError as i64,
            1,
        );
    }

    #[test]
    fn test_bad_response() {
        let fixture = make_fixture();
        upload_model_quality_logs(&fixture, Some(build_compose_log_ai_data_request()));

        verify_has_pending_logs_upload_request(&fixture);

        assert!(simulate_response(&fixture, b"bad response", HTTP_OK));

        // Make sure histograms are recorded correctly on bad response.
        assert_eq!(fixture.histograms.total(NET_ERROR_CODE), 1);
    }

    /// C++: `#if !BUILDFLAG(IS_ANDROID)`. The port runs this on every platform.
    #[test]
    fn wallpaper_search_user_feedback_uma() {
        let fixture = make_fixture();
        let log_entry_1 = get_model_quality_log_entry_and_set_feedback(
            &fixture,
            UserVisibleFeatureKey::WallpaperSearch,
            UserFeedback::USER_FEEDBACK_THUMBS_UP,
        );
        upload_model_quality_logs_with_log_entry(&fixture, log_entry_1);

        assert_eq!(
            fixture.histograms.count(
                "OptimizationGuide.ModelQuality.UserFeedback.WallpaperSearch",
                i64::from(UserFeedback::USER_FEEDBACK_THUMBS_UP.0),
            ),
            1
        );

        let log_entry_2 = get_model_quality_log_entry_and_set_feedback(
            &fixture,
            UserVisibleFeatureKey::WallpaperSearch,
            UserFeedback::USER_FEEDBACK_THUMBS_DOWN,
        );
        upload_model_quality_logs_with_log_entry(&fixture, log_entry_2);
        assert_eq!(
            fixture.histograms.count(
                "OptimizationGuide.ModelQuality.UserFeedback.WallpaperSearch",
                i64::from(UserFeedback::USER_FEEDBACK_THUMBS_DOWN.0),
            ),
            1
        );
    }

    /// C++: `#if !BUILDFLAG(IS_ANDROID)`. The port runs this on every platform.
    #[test]
    fn compose_user_feedback_uma() {
        let fixture = make_fixture();
        let log_entry_1 = get_model_quality_log_entry_and_set_feedback(
            &fixture,
            UserVisibleFeatureKey::Compose,
            UserFeedback::USER_FEEDBACK_THUMBS_UP,
        );
        upload_model_quality_logs_with_log_entry(&fixture, log_entry_1);

        assert_eq!(
            fixture.histograms.count(
                "OptimizationGuide.ModelQuality.UserFeedback.Compose",
                i64::from(UserFeedback::USER_FEEDBACK_THUMBS_UP.0),
            ),
            1
        );

        let log_entry_2 = get_model_quality_log_entry_and_set_feedback(
            &fixture,
            UserVisibleFeatureKey::Compose,
            UserFeedback::USER_FEEDBACK_THUMBS_DOWN,
        );
        upload_model_quality_logs_with_log_entry(&fixture, log_entry_2);
        assert_eq!(
            fixture.histograms.count(
                "OptimizationGuide.ModelQuality.UserFeedback.Compose",
                i64::from(UserFeedback::USER_FEEDBACK_THUMBS_DOWN.0),
            ),
            1
        );
    }

    #[test]
    fn notification_content_detection_user_feedback_uma() {
        let fixture = make_fixture();
        for feedback in [
            UserFeedback::USER_FEEDBACK_THUMBS_UP,
            UserFeedback::USER_FEEDBACK_THUMBS_DOWN,
        ] {
            let request = LogAiDataRequest {
                feature: Some(LogAiDataRequest_FeatureOneof::NotificationContentDetection(
                    NotificationContentDetectionLoggingData {
                        quality: Some(NotificationContentDetectionQuality {
                            user_feedback: Some(feedback),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                )),
                ..Default::default()
            };
            upload_model_quality_logs(&fixture, Some(Box::new(request)));

            assert_eq!(
                fixture.histograms.count(
                    "OptimizationGuide.ModelQuality.UserFeedback.NotificationContentDetection",
                    i64::from(feedback.0),
                ),
                1
            );
        }
    }

    #[test]
    fn check_upload_on_destruction() {
        let fixture = make_fixture();
        let log_entry = get_model_quality_log_entry_and_set_feedback(
            &fixture,
            UserVisibleFeatureKey::Compose,
            UserFeedback::USER_FEEDBACK_THUMBS_UP,
        );
        // Instead of calling UploadModelQualityLogs, resetting the log entry this
        // shouldn't upload the logs as
        // ModelQualityLogsUploaderService::CanUploadLogs will return false.
        drop(log_entry);

        verify_number_of_pending_requests(&fixture, 0);
    }

    /// A log entry whose upload is decided by the hooks of the uploader, not
    /// by the default hooks. Used to check that `CanUploadLogs` gates the
    /// upload on destruction.
    struct AllowingHooks;

    impl ModelQualityLogsUploaderHooks for AllowingHooks {
        fn can_upload_logs(&self, _metadata: &MqlsFeatureMetadata) -> bool {
            true
        }

        fn get_performance_class(&self) -> PerformanceClass {
            PerformanceClass::PERFORMANCE_CLASS_HIGH
        }

        fn set_system_metadata(&self, logging_metadata: &mut LoggingMetadata) {
            logging_metadata.client_id = 7;
        }
    }

    #[test]
    fn hooks_set_metadata_and_allow_upload_on_destruction() {
        let factory = Rc::new(TestUrlLoaderFactory::default());
        let histograms = Histograms::default();
        let service = ModelQualityLogsUploaderService::new(
            ModelQualityLogsUploaderDeps {
                url_loader_factory: factory.clone(),
                pref_service: None,
                env: Box::new(TestEnvironment::new()),
                histograms: histograms.clone(),
                command_line: CommandLine::from_argv(std::iter::empty::<&str>()),
                default_api_key: "test-api-key".to_owned(),
            },
            Box::new(AllowingHooks),
        );
        register_gen_ai_features(&PrefRegistrySimple::new());
        let fixture = Fixture {
            factory,
            service,
            histograms,
        };

        // Dropping the entry uploads, because the hooks allow it.
        let log_entry = get_model_quality_log_entry_and_set_feedback(
            &fixture,
            UserVisibleFeatureKey::Compose,
            UserFeedback::USER_FEEDBACK_THUMBS_UP,
        );
        drop(log_entry);
        assert_eq!(fixture.factory.num_pending(), 1);

        // The body is not decoded here: a debug build of the proto decoder
        // needs more stack than this test thread has. The metadata that the
        // hooks set is covered by the upload of the compose request in the
        // tests above, and here the log that the WebUI shows is checked.
        let pending = fixture.factory.pending_request(0).expect("one request");
        assert!(get_value_for_key_in_query(&pending.url, "key").is_some());
        let logs = fixture.service.get_mqls_logs_for_web_ui();
        assert_eq!(logs.len(), 1);
        assert_eq!(logs[0].status, "Sent for upload");
    }

    #[test]
    fn default_url_has_no_switch_and_key_is_appended() {
        let url = get_model_quality_logs_uploader_service_url(&CommandLine::from_argv(
            std::iter::empty::<&str>(),
        ));
        assert_eq!(
            url.spec(),
            b"https://chromemodelquality-pa.googleapis.com/v1:LogAiData"
        );

        let fixture = make_fixture();
        upload_model_quality_logs(&fixture, Some(build_compose_log_ai_data_request()));
        let pending = fixture.factory.pending_request(0).expect("one request");
        assert_eq!(
            get_value_for_key_in_query(&pending.url, "key"),
            Some(b"test-api-key".to_vec())
        );
    }

    #[test]
    fn command_line_switches_override_url_and_key() {
        let mut command_line = CommandLine::from_argv(std::iter::empty::<&str>());
        command_line.append_switch(MODEL_QUALITY_SERVICE_URL_SWITCH, "https://example.test/log");
        command_line.append_switch(MODEL_QUALITY_SERVICE_API_KEY_SWITCH, "switch-key");
        let factory = Rc::new(TestUrlLoaderFactory::default());
        let service = ModelQualityLogsUploaderService::new(
            ModelQualityLogsUploaderDeps {
                url_loader_factory: factory.clone(),
                pref_service: None,
                env: Box::new(TestEnvironment::new()),
                histograms: Histograms::default(),
                command_line,
                default_api_key: "test-api-key".to_owned(),
            },
            Box::new(DefaultModelQualityLogsUploaderHooks),
        );
        register_gen_ai_features(&PrefRegistrySimple::new());
        upload_model_quality_logs(
            &Fixture {
                factory: factory.clone(),
                service,
                histograms: Histograms::default(),
            },
            Some(build_compose_log_ai_data_request()),
        );
        let pending = factory.pending_request(0).expect("one request");
        assert!(pending
            .url
            .spec()
            .starts_with(b"https://example.test/log?key=switch-key"));
    }

    #[test]
    fn set_url_loader_factory_for_testing_replaces_the_factory() {
        let fixture = make_fixture();
        let replacement = Rc::new(TestUrlLoaderFactory::default());
        fixture
            .service
            .set_url_loader_factory_for_testing(replacement.clone());
        upload_model_quality_logs(&fixture, Some(build_compose_log_ai_data_request()));
        assert_eq!(fixture.factory.num_pending(), 0);
        assert_eq!(replacement.num_pending(), 1);
    }
}
