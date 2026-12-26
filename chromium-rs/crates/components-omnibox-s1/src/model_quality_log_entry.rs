// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_quality/model_quality_log_entry.h`
//! and `.cc`.
//!
//! The C++ entry holds a `base::WeakPtr<ModelQualityLogsUploaderService>`. That
//! service is not in a crate, so the three methods of it that the entry calls
//! are the trait [`ModelQualityLogsUploader`]. The entry holds a `Weak` to it.
//! The service's network upload is not ported.
//!
//! Differences from the C++:
//! - The `ModelQualityLogEntry::Drop` static method is [`ModelQualityLogEntry::drop_entry`],
//!   because `Drop` is the Rust destructor hook. The destructor does the upload,
//!   as in C++.
//! - `MqlsFeatureRegistry::GetInstance()` is [`MqlsFeatureRegistry::with_instance`],
//!   which is per thread.
//! - `feature_case()` is [`feature_case`], which gives the field number of the
//!   oneof member, as the generated C++ `FeatureCase` does.
//! - The `absl::StrFormat("%d")` of the feature case is `format!`.

use std::rc::{Rc, Weak};

use chromium_base::strings::base64_encode;
use chromium_mojom::components::optimization_guide::optimization_guide_internals::webui::optimization_guide_internals::MqlsLog;
use chromium_proto::components::optimization_guide::proto::model_execution::ErrorResponse;
use chromium_proto::components::optimization_guide::proto::model_quality_service::{
    LogAiDataRequest, LogAiDataRequest_FeatureOneof as F,
};
use chromium_proto::wire::Message;
use components_optimization_guide_s3::optimization_guide_model_execution_error::OptimizationGuideModelExecutionError;
use components_optimization_guide_s4::mqls_feature_registry::{
    FeatureCase, MqlsFeatureMetadata, MqlsFeatureRegistry,
};

/// The three methods of `ModelQualityLogsUploaderService` that the entry calls.
pub trait ModelQualityLogsUploader {
    /// `CanUploadLogs(const MqlsFeatureMetadata*)`: whether the logs of this
    /// feature may be uploaded.
    fn can_upload_logs(&self, metadata: &MqlsFeatureMetadata) -> bool;

    /// `UploadModelQualityLogs(std::unique_ptr<proto::LogAiDataRequest>)`.
    fn upload_model_quality_logs(&self, log_ai_data_request: Box<LogAiDataRequest>);

    /// `SetMqlsLogForWebUI(mojom::MqlsLogPtr)`: the log that the WebUI shows.
    fn set_mqls_log_for_web_ui(&self, mqls_log: MqlsLog);
}

/// `LogAiDataRequest::FeatureCase` of the request: the field number of the
/// member of the `feature` oneof, or zero for none.
pub fn feature_case(request: &LogAiDataRequest) -> FeatureCase {
    let number = match &request.feature {
        None => 0,

        Some(F::Compose(_)) => 3,
        Some(F::WallpaperSearch(_)) => 5,
        Some(F::HistoryQuery(_)) => 7,
        Some(F::HistoryAnswer(_)) => 8,
        Some(F::ProductSpecifications(_)) => 9,
        Some(F::ModelPrototyping(_)) => 12,
        Some(F::HistoryQueryIntent(_)) => 13,
        Some(F::BlingPrototyping(_)) => 14,
        Some(F::PasswordChangeSubmission(_)) => 16,
        Some(F::ScamDetection(_)) => 17,
        Some(F::FormsClassifications(_)) => 19,
        Some(F::NotificationContentDetection(_)) => 20,
        Some(F::EnhancedCalendar(_)) => 21,
        Some(F::ZeroStateSuggestions(_)) => 22,
        Some(F::WritingAssistanceApi(_)) => 23,
        Some(F::ProofreaderApi(_)) => 25,
        Some(F::PromptApi(_)) => 26,
        Some(F::Summarize(_)) => 27,
        Some(F::WalletablePassExtraction(_)) => 28,
        Some(F::AmountExtraction(_)) => 29,
        Some(F::IosSmartTabGrouping(_)) => 30,
        Some(F::ActorLogin(_)) => 31,
        Some(F::ContextualTasksContext(_)) => 32,
        Some(F::Skills(_)) => 33,
        Some(F::GeminiAntiscamProtection(_)) => 34,
        Some(F::ClassifyApi(_)) => 35,
        Some(F::Finds(_)) => 36,
        Some(F::ContentAnnotation(_)) => 37,
        Some(F::AnnotationReducerOnePResolver(_)) => 38,
        Some(F::AnnotationReducerQueryClassifier(_)) => 39,
        Some(F::ContextualCueing(_)) => 40,
        Some(F::AnnotationReducerLiveTabResolver(_)) => 41,
        Some(F::UpdaterChat(_)) => 42,
        Some(F::ReadAloudGenerateText(_)) => 45,
        Some(F::ReadAloudSynthesize(_)) => 46,
        Some(F::ContextHub(_)) => 47,
        Some(F::SmartSelectionSuggestions(_)) => 48,
        Some(F::QuickAnswers(_)) => 49,
        Some(F::AgenticAutofill(_)) => 50,
        Some(F::RecordReplay(_)) => 51,
        Some(F::GlicActionFirstSuggestions(_)) => 52,
        Some(F::Default(_)) => 1000,
    };
    FeatureCase(number)
}

/// `SetMqlsLogForWebUI(base::WeakPtr<...> uploader, ...)`: sends the log to the
/// uploader, if it still exists.
fn set_mqls_log_for_web_ui(
    uploader: Option<&Rc<dyn ModelQualityLogsUploader>>,
    feature: String,
    proto: String,
    status: &str,
) {
    let Some(uploader) = uploader else {
        return;
    };
    uploader.set_mqls_log_for_web_ui(MqlsLog {
        feature,
        proto,
        status: status.to_owned(),
    });
}

/// `ModelQualityLogEntry`: all the information required to build a
/// `LogAiDataRequest` to send to the model quality service.
///
/// The entry uploads its logs when it is destroyed, unless it was dropped.
pub struct ModelQualityLogEntry {
    /// Holds the feature's model execution and quality data. `None` after
    /// [`ModelQualityLogEntry::drop_entry`]. A dropped entry is only destroyed,
    /// so the accessors never see `None`.
    log_ai_data_request: Option<Box<LogAiDataRequest>>,
    /// The uploader that uploads the logs. It may be gone, for example when
    /// uploading is not allowed.
    uploader: Weak<dyn ModelQualityLogsUploader>,
}

impl ModelQualityLogEntry {
    /// `ModelQualityLogEntry(base::WeakPtr<ModelQualityLogsUploaderService>)`.
    pub fn new(uploader: Weak<dyn ModelQualityLogsUploader>) -> Self {
        Self {
            log_ai_data_request: Some(Box::default()),
            uploader,
        }
    }

    /// `Upload(std::unique_ptr<ModelQualityLogEntry>)`: uploads the log entry if
    /// uploading is allowed; otherwise drops it. Destroying the entry triggers
    /// the upload, so most clients need not call this.
    pub fn upload(entry: Option<Box<Self>>) {
        // Destroying the log entry triggers an upload.
        drop(entry);
    }

    /// `Drop(std::unique_ptr<ModelQualityLogEntry>)`: drops the entry, so that it
    /// is never uploaded. Useful when the content of the entry is stale.
    pub fn drop_entry(entry: Option<Box<Self>>) {
        if let Some(mut entry) = entry {
            // Clearing the data results in dropping the log.
            entry.log_ai_data_request = None;
        }
    }

    /// `set_model_execution_id(const std::string&)`.
    pub fn set_model_execution_id(&mut self, execution_id: &str) {
        self.request_mut()
            .model_execution_info
            .get_or_insert_with(Default::default)
            .execution_id = execution_id.to_owned();
    }

    /// `model_execution_id()`.
    pub fn model_execution_id(&self) -> String {
        self.log_ai_data_request
            .as_deref()
            .and_then(|request| request.model_execution_info.as_ref())
            .map(|info| info.execution_id.clone())
            .unwrap_or_default()
    }

    /// `set_error_response(const proto::ErrorResponse&)`.
    pub fn set_error_response(&mut self, error_response: &ErrorResponse) {
        self.request_mut()
            .model_execution_info
            .get_or_insert_with(Default::default)
            .error_response = Some(error_response.clone());
    }

    /// `set_model_execution_error(const OptimizationGuideModelExecutionError&)`.
    pub fn set_model_execution_error(
        &mut self,
        model_execution_error: &OptimizationGuideModelExecutionError,
    ) {
        self.request_mut()
            .model_execution_info
            .get_or_insert_with(Default::default)
            .model_execution_error_enum = model_execution_error.error() as u32;
    }

    /// `log_ai_data_request()`.
    pub fn log_ai_data_request(&mut self) -> &mut LogAiDataRequest {
        self.request_mut()
    }

    /// The request. It is only missing after [`ModelQualityLogEntry::drop_entry`],
    /// and then the entry is only destroyed, so the empty request is never seen.
    fn request_mut(&mut self) -> &mut LogAiDataRequest {
        self.log_ai_data_request
            .get_or_insert_with(Default::default)
    }
}

impl Drop for ModelQualityLogEntry {
    fn drop(&mut self) {
        // Upload logs upon destruction. Typical usage destroys a log entry
        // intentionally in order to trigger upload. Uploading upon destruction
        // also covers the case when the logs are not explicitly uploaded in the
        // feature code, for example when Chrome is closed.
        // Bail early if there is nothing to upload.
        let Some(log_ai_data_request) = self.log_ai_data_request.take() else {
            return;
        };
        let feature_case = feature_case(&log_ai_data_request);
        let metadata =
            MqlsFeatureRegistry::with_instance(|registry| registry.get_feature(feature_case));
        let serialized_proto = base64_encode(&log_ai_data_request.encode());
        let uploader = self.uploader.upgrade();

        let Some(metadata) = metadata else {
            // The feature is not configured to use MQLS, so nothing is uploaded.
            set_mqls_log_for_web_ui(
                uploader.as_ref(),
                format!("Feature case: {}", feature_case.0),
                serialized_proto,
                "Feature not configured to use MQLS",
            );
            return;
        };

        let allowed = uploader
            .as_ref()
            .is_some_and(|uploader| uploader.can_upload_logs(&metadata));
        match (uploader, allowed) {
            (Some(uploader), true) => {
                set_mqls_log_for_web_ui(
                    Some(&uploader),
                    metadata.name().to_owned(),
                    serialized_proto,
                    "Sent for upload",
                );
                uploader.upload_model_quality_logs(log_ai_data_request);
            }
            (uploader, _) => {
                set_mqls_log_for_web_ui(
                    uploader.as_ref(),
                    metadata.name().to_owned(),
                    serialized_proto,
                    "Not allowed to upload",
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    use chromium_proto::components::optimization_guide::proto::features::compose::ComposeLoggingData;
    use components_optimization_guide_s5::feature_registry::feature_registration::register_gen_ai_features;
    use components_optimization_guide_s5::model_quality::model_quality_prefs::register_model_quality_local_state_prefs;
    use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;

    /// The uploader of the tests. It records the uploads instead of sending them.
    struct RecordingUploader {
        can_upload: Cell<bool>,
        uploads: RefCell<Vec<Box<LogAiDataRequest>>>,
        statuses: RefCell<Vec<String>>,
    }

    impl RecordingUploader {
        fn new() -> Self {
            Self {
                can_upload: Cell::new(true),
                uploads: RefCell::new(Vec::new()),
                statuses: RefCell::new(Vec::new()),
            }
        }

        fn num_pending_uploads(&self) -> usize {
            self.uploads.borrow().len()
        }
    }

    impl ModelQualityLogsUploader for RecordingUploader {
        fn can_upload_logs(&self, _metadata: &MqlsFeatureMetadata) -> bool {
            self.can_upload.get()
        }

        fn upload_model_quality_logs(&self, log_ai_data_request: Box<LogAiDataRequest>) {
            self.uploads.borrow_mut().push(log_ai_data_request);
        }

        fn set_mqls_log_for_web_ui(&self, mqls_log: MqlsLog) {
            self.statuses.borrow_mut().push(mqls_log.status);
        }
    }

    /// `AddComposeLoggingData`: sets the Compose member of the request.
    fn add_compose_logging_data(log: &mut LogAiDataRequest) {
        log.feature = Some(F::Compose(ComposeLoggingData::default()));
    }

    /// The fixture of the tests: the features and prefs that the C++ fixture
    /// registers.
    struct Fixture {
        uploader: Rc<RecordingUploader>,
    }

    impl Fixture {
        fn new() -> Self {
            let prefs = PrefRegistrySimple::new();
            register_gen_ai_features(&prefs);
            register_model_quality_local_state_prefs(&prefs);
            Self {
                uploader: Rc::new(RecordingUploader::new()),
            }
        }

        fn uploader(&self) -> Weak<dyn ModelQualityLogsUploader> {
            let uploader: Rc<dyn ModelQualityLogsUploader> = self.uploader.clone();
            Rc::downgrade(&uploader)
        }
    }

    #[test]
    fn feature_case_of_compose_is_its_field_number() {
        let mut request: LogAiDataRequest = Default::default();
        assert_eq!(FeatureCase(0), feature_case(&request));
        add_compose_logging_data(&mut request);
        assert_eq!(FeatureCase(3), feature_case(&request));
    }

    #[test]
    fn upload_on_destruction() {
        let fixture = Fixture::new();
        {
            let mut log = Box::new(ModelQualityLogEntry::new(fixture.uploader()));
            add_compose_logging_data(log.log_ai_data_request());
        } // ModelQualityLogEntry destroyed, this should trigger an upload.
        assert_eq!(1, fixture.uploader.num_pending_uploads());
    }

    #[test]
    fn upload_with_non_empty_log_schedules_an_upload() {
        let fixture = Fixture::new();
        let mut log = Box::new(ModelQualityLogEntry::new(fixture.uploader()));
        add_compose_logging_data(log.log_ai_data_request());
        ModelQualityLogEntry::upload(Some(log));
        assert_eq!(1, fixture.uploader.num_pending_uploads());
    }

    #[test]
    fn upload_with_empty_log_does_not_schedule_an_upload() {
        let fixture = Fixture::new();
        ModelQualityLogEntry::upload(Some(Box::new(ModelQualityLogEntry::new(
            fixture.uploader(),
        ))));
        assert_eq!(0, fixture.uploader.num_pending_uploads());
        assert_eq!(
            vec!["Feature not configured to use MQLS".to_owned()],
            *fixture.uploader.statuses.borrow()
        );
    }

    #[test]
    fn upload_with_null_entry_does_not_crash() {
        ModelQualityLogEntry::upload(None);
    }

    #[test]
    fn drop_with_non_empty_log_does_not_schedule_an_upload() {
        let fixture = Fixture::new();
        let mut log = Box::new(ModelQualityLogEntry::new(fixture.uploader()));
        add_compose_logging_data(log.log_ai_data_request());
        ModelQualityLogEntry::drop_entry(Some(log));
        assert_eq!(0, fixture.uploader.num_pending_uploads());
        assert!(fixture.uploader.statuses.borrow().is_empty());
    }

    #[test]
    fn drop_with_null_entry_does_not_crash() {
        ModelQualityLogEntry::drop_entry(None);
    }

    #[test]
    fn upload_that_is_not_allowed_logs_the_status() {
        let fixture = Fixture::new();
        fixture.uploader.can_upload.set(false);
        let mut log = Box::new(ModelQualityLogEntry::new(fixture.uploader()));
        add_compose_logging_data(log.log_ai_data_request());
        ModelQualityLogEntry::upload(Some(log));
        assert_eq!(0, fixture.uploader.num_pending_uploads());
        assert_eq!(
            vec!["Not allowed to upload".to_owned()],
            *fixture.uploader.statuses.borrow()
        );
    }

    #[test]
    fn upload_with_a_gone_uploader_is_dropped() {
        let fixture = Fixture::new();
        let weak = fixture.uploader();
        drop(fixture);
        let mut log = Box::new(ModelQualityLogEntry::new(weak));
        log.log_ai_data_request().feature = Some(F::Compose(ComposeLoggingData::default()));
        // Nothing can be uploaded, and nothing panics.
        ModelQualityLogEntry::upload(Some(log));
    }

    #[test]
    fn model_execution_id_round_trips() {
        let fixture = Fixture::new();
        let mut log = ModelQualityLogEntry::new(fixture.uploader());
        assert_eq!("", log.model_execution_id());
        log.set_model_execution_id("execution-1");
        assert_eq!("execution-1", log.model_execution_id());
    }
}
