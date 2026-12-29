// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/on_device_capability.{h,cc}`.
//!
//! The C++ `OnDeviceCapability`, `OnDeviceSession` and `OnDeviceModelControl`
//! are interfaces. Here they are traits, and the defaults of the C++ virtual
//! methods are default trait methods.

use std::fmt;
use std::rc::{Rc, Weak};

use chromium_base::observers::Subscription;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_mojom::bindings::{pipe, PendingReceiver, PendingRemote};
use chromium_mojom::components::optimization_guide::public::mojom::model_broker::{
    ModelBroker, ModelNotSupportedDetailedReason, ModelUnavailableReason, OnDeviceFeature,
};
use chromium_mojom::components::optimization_guide::public::mojom::model_broker_debug::ModelBrokerDebug;
use chromium_mojom::services::on_device_model::public::mojom::download_observer::DownloadObserver;
use chromium_mojom::services::on_device_model::public::mojom::on_device_model::{
    Priority, ResponseConstraint,
};
use chromium_proto::components::optimization_guide::proto::common_types::Any as ProtoAny;
use chromium_proto::components::optimization_guide::proto::model_quality_metadata::ModelExecutionInfo;
use components_optimization_guide_s1::on_device_model_names::{
    OnDeviceBaseModel, OnDeviceModelCategory,
};
use components_optimization_guide_s1::optimization_guide_logger::OptimizationGuideLogger;
use services_webnn_s1::on_device_model_capabilities::Capabilities;

use crate::{MessageLite, MultimodalMessage, MultimodalMessageReadView};

/// `OnDeviceError`: an error during on-device model execution. Recorded in
/// `ModelExecutionLogging` protos as integers, so the values must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OnDeviceError {
    /// The request was invalid.
    InvalidRequest = 1,
    /// Other generic failures.
    GenericFailure = 4,
    /// Unsupported language.
    UnsupportedLanguage = 7,
    /// Request was filtered.
    Filtered = 8,
    /// Response was disabled.
    Disabled = 9,
    /// The request was cancelled.
    Cancelled = 10,
    /// The response was low quality.
    ResponseLowQuality = 11,
    /// Failed to parse the response.
    ResponseParsingFailed = 12,
    /// Failed to run the safety checks.
    FailedToRunSafety = 13,
}

impl OnDeviceError {
    /// `kMaxValue`: insert new values before this line.
    pub const MAX_VALUE: Self = Self::FailedToRunSafety;
}

/// `ResponseCompleteness`: whether a response is complete or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ResponseCompleteness {
    /// This is a partial response, more output may follow.
    Partial,
    /// The response is complete and no more output will be produced.
    Complete,
}

/// `StreamingResponse`: a response type used for `OnDeviceSession`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StreamingResponse {
    /// The response proto. This may be incomplete until `is_complete` is true.
    /// It contains the full response up to this point in the stream. Callers
    /// replace any previous streamed response with the new value while
    /// `is_complete` is false.
    pub response: ProtoAny,
    /// True if streaming has finished.
    pub is_complete: bool,
    /// The number of tokens in this response's input. This only includes
    /// tokens input to the Execute() call, not the total context tokens.
    pub input_token_count: usize,
    /// The number of tokens in this response.
    pub output_token_count: usize,
}

/// `OptimizationGuideModelStreamingExecutionResult`.
#[derive(Debug)]
pub struct OptimizationGuideModelStreamingExecutionResult {
    /// The streamed response, or the error.
    pub response: Result<StreamingResponse, OnDeviceError>,
    /// Whether the response came from the on-device model.
    pub provided_by_on_device: bool,
    /// The execution info. It is `None` until `StreamingResponse::is_complete`
    /// is true.
    pub execution_info: Option<Box<ModelExecutionInfo>>,
    /// Wall-clock duration spent executing the model in `on_device_model` for
    /// this request, excluding the cross-session queue wait.
    pub execution_duration: TimeDelta,
}

impl OptimizationGuideModelStreamingExecutionResult {
    /// The explicit constructor.
    pub fn new(
        response: Result<StreamingResponse, OnDeviceError>,
        provided_by_on_device: bool,
        execution_info: Option<Box<ModelExecutionInfo>>,
        execution_duration: TimeDelta,
    ) -> Self {
        Self {
            response,
            provided_by_on_device,
            execution_info,
            execution_duration,
        }
    }
}

impl Default for OptimizationGuideModelStreamingExecutionResult {
    /// The C++ default constructor: an expected that holds a default response.
    fn default() -> Self {
        Self::new(
            Ok(StreamingResponse::default()),
            false,
            None,
            TimeDelta::default(),
        )
    }
}

/// `OptimizationGuideModelScoreCallback`: receives a score, or `None` if the
/// model is not running.
pub type OptimizationGuideModelScoreCallback = Box<dyn FnOnce(Option<f32>)>;

/// `OptimizationGuideModelExecutionResultStreamingCallback`: receives the
/// streamed output of the model.
pub type OptimizationGuideModelExecutionResultStreamingCallback =
    Rc<dyn Fn(OptimizationGuideModelStreamingExecutionResult)>;

/// `OptimizationGuideModelSizeInTokenCallback`: receives a token size, or `None`.
pub type OptimizationGuideModelSizeInTokenCallback = Box<dyn FnOnce(Option<u32>)>;

/// `AddDownloadProgressObserverCallback`: adds a download progress observer to
/// `OnDeviceModelDownloadProgressManager`.
pub type AddDownloadProgressObserverCallback =
    Rc<dyn Fn(&str, PendingRemote<dyn DownloadObserver>)>;

/// `SamplingParams`: params used to control sampling of output tokens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SamplingParams {
    pub top_k: u32,
    pub temperature: f32,
}

impl Default for SamplingParams {
    fn default() -> Self {
        Self {
            top_k: 1,
            temperature: 0.0,
        }
    }
}

/// `SessionConfigParams`: params to control the model config per session.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SessionConfigParams {
    pub sampling_params: Option<SamplingParams>,
    /// Capabilities that are enabled for this session when using on-device
    /// execution.
    pub capabilities: Capabilities,
}

/// `OnDeviceModelEligibilityReason`: reasons why the on-device model was not
/// available for use. The values are persisted to logs, so they must not be
/// renumbered and their numbers must not be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OnDeviceModelEligibilityReason {
    Unknown = 0,
    /// Success.
    Success = 1,
    /// The feature flag gating on-device model execution was disabled.
    FeatureNotEnabled = 2,
    /// DEPRECATED: split into `ModelNotEligible`, `InsufficientDiskSpace` and
    /// `NoOnDeviceFeatureUsed`. There was no on-device model available.
    DeprecatedModelNotAvailable = 3,
    /// The on-device model was available but there was not an execution config
    /// available for the feature.
    ConfigNotAvailableForFeature = 4,
    /// The GPU is blocked.
    GpuBlocked = 5,
    /// The on-device model process crashed too many times for this version.
    TooManyRecentCrashes = 6,
    // DEPRECATED: kTooManyRecentTimeouts = 7.
    /// The on-device safety model was required but not available.
    SafetyModelNotAvailable = 8,
    /// The on-device safety model was available but there was not a safety
    /// config available for the feature.
    SafetyConfigNotAvailableForFeature = 9,
    /// The on-device language detection model was required but not available.
    LanguageDetectionModelNotAvailable = 10,
    /// On-device model execution for this feature was not enabled.
    FeatureExecutionNotEnabled = 11,
    /// On-device model adaptation was required but not available.
    ModelAdaptationNotAvailable = 12,
    /// Validation has not completed for the model yet.
    ValidationPending = 13,
    /// Validation failed for the model.
    ValidationFailed = 14,
    /// There was no on-device model available, but it may be downloaded and
    /// installed later.
    ModelToBeInstalled = 15,
    /// The device is not eligible for running the on-device model.
    ModelNotEligible = 16,
    /// The device does not have enough space to download and install the
    /// on-device model.
    InsufficientDiskSpace = 17,
    /// There was no on-device feature usage, so the model has not been
    /// downloaded yet.
    NoOnDeviceFeatureUsed = 18,
    /// The device does not have enough disk space to build caches for the
    /// on-device model.
    InsufficientDiskSpaceForCaches = 19,
    /// Required model assets are not downloaded, and downloads are blocked while
    /// the network connection is metered.
    MeteredNetwork = 20,
}

impl OnDeviceModelEligibilityReason {
    /// `kMaxValue`: insert new values before this line.
    pub const MAX_VALUE: Self = Self::MeteredNetwork;
}

/// `operator<<` for `OnDeviceModelEligibilityReason`. The names are not the
/// enumerator names: `DeprecatedModelNotAvailable` is `ModelNotAvailable`.
impl fmt::Display for OnDeviceModelEligibilityReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Unknown => "Unknown",
            Self::Success => "Success",
            Self::FeatureNotEnabled => "FeatureNotEnabled",
            Self::DeprecatedModelNotAvailable => "ModelNotAvailable",
            Self::ConfigNotAvailableForFeature => "ConfigNotAvailableForFeature",
            Self::GpuBlocked => "GpuBlocked",
            Self::TooManyRecentCrashes => "TooManyRecentCrashes",
            Self::SafetyModelNotAvailable => "SafetyModelNotAvailable",
            Self::SafetyConfigNotAvailableForFeature => "SafetyConfigNotAvailableForFeature",
            Self::LanguageDetectionModelNotAvailable => "LanguageDetectionModelNotAvailable",
            Self::FeatureExecutionNotEnabled => "FeatureExecutionNotEnabled",
            Self::ModelAdaptationNotAvailable => "ModelAdaptationNotAvailable",
            Self::ValidationPending => "ValidationPending",
            Self::ValidationFailed => "ValidationFailed",
            Self::ModelToBeInstalled => "ModelToBeInstalled",
            Self::ModelNotEligible => "ModelNotEligible",
            Self::InsufficientDiskSpace => "InsufficientDiskSpace",
            Self::NoOnDeviceFeatureUsed => "NoOnDeviceFeatureUsed",
            Self::InsufficientDiskSpaceForCaches => "InsufficientDiskSpaceForCaches",
            Self::MeteredNetwork => "MeteredNetwork",
        };
        f.write_str(name)
    }
}

/// `AvailabilityFromEligibilityReason`: simplifies an eligibility reason to an
/// availability state. `None` means the model is available.
pub fn availability_from_eligibility_reason(
    reason: OnDeviceModelEligibilityReason,
) -> Option<ModelUnavailableReason> {
    use OnDeviceModelEligibilityReason as R;
    match reason {
        R::Unknown => Some(ModelUnavailableReason::kUnknown),
        R::Success => None,
        // Permanent errors.
        R::DeprecatedModelNotAvailable
        | R::FeatureNotEnabled
        | R::GpuBlocked
        | R::TooManyRecentCrashes
        | R::SafetyConfigNotAvailableForFeature
        | R::FeatureExecutionNotEnabled
        | R::ValidationFailed
        | R::ModelNotEligible
        // This is returned if the device will never support a capability.
        | R::ModelAdaptationNotAvailable => Some(ModelUnavailableReason::kNotSupported),
        // Transient errors.
        R::InsufficientDiskSpace
        | R::InsufficientDiskSpaceForCaches
        | R::MeteredNetwork => Some(ModelUnavailableReason::kTransientError),
        // Errors solved by request.
        R::NoOnDeviceFeatureUsed => Some(ModelUnavailableReason::kPendingUsage),
        // Errors solved by waiting.
        R::ConfigNotAvailableForFeature
        | R::SafetyModelNotAvailable
        | R::LanguageDetectionModelNotAvailable
        | R::ValidationPending
        | R::ModelToBeInstalled => Some(ModelUnavailableReason::kPendingAssets),
    }
}

/// `NotSupportedDetailedReasonFromEligibilityReason`. `None` means there is no
/// such reason.
///
/// `DeprecatedModelNotAvailable` is a `NOTREACHED()` in C++. Here it is a
/// `debug_assert!`, and the result is `None` in builds without debug assertions.
pub fn not_supported_detailed_reason_from_eligibility_reason(
    reason: OnDeviceModelEligibilityReason,
) -> Option<ModelNotSupportedDetailedReason> {
    use OnDeviceModelEligibilityReason as R;
    match reason {
        R::DeprecatedModelNotAvailable => {
            debug_assert!(false, "kDeprecatedModelNotAvailable is not sent");
            None
        }
        R::FeatureNotEnabled => Some(ModelNotSupportedDetailedReason::kFeatureNotEnabled),
        R::GpuBlocked => Some(ModelNotSupportedDetailedReason::kGpuBlocked),
        R::TooManyRecentCrashes => Some(ModelNotSupportedDetailedReason::kTooManyRecentCrashes),
        R::SafetyConfigNotAvailableForFeature => {
            Some(ModelNotSupportedDetailedReason::kSafetyConfigNotAvailableForFeature)
        }
        R::FeatureExecutionNotEnabled => {
            Some(ModelNotSupportedDetailedReason::kFeatureExecutionNotEnabled)
        }
        R::ValidationFailed => Some(ModelNotSupportedDetailedReason::kValidationFailed),
        R::ModelNotEligible => Some(ModelNotSupportedDetailedReason::kModelNotEligible),
        R::InsufficientDiskSpace => Some(ModelNotSupportedDetailedReason::kInsufficientDiskSpace),
        R::InsufficientDiskSpaceForCaches => {
            Some(ModelNotSupportedDetailedReason::kInsufficientDiskSpaceForCaches)
        }
        R::MeteredNetwork => Some(ModelNotSupportedDetailedReason::kMeteredNetwork),
        R::ModelAdaptationNotAvailable => {
            Some(ModelNotSupportedDetailedReason::kModelAdaptationNotAvailable)
        }
        R::Unknown | R::Success => None,
        // The C++ CHECKs that these have a pending or transient availability,
        // which holds for each of them in `availability_from_eligibility_reason`.
        R::NoOnDeviceFeatureUsed
        | R::ConfigNotAvailableForFeature
        | R::SafetyModelNotAvailable
        | R::LanguageDetectionModelNotAvailable
        | R::ValidationPending
        | R::ModelToBeInstalled => None,
    }
}

/// `TokenLimits`: the model's configured limits on tokens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TokenLimits {
    /// The full combined limit for input and output tokens.
    pub max_tokens: u32,
    /// The number of context tokens guaranteed to be processed before context
    /// processing can be cancelled to begin execution.
    pub min_context_tokens: u32,
    /// The maximum number of tokens that can be used by `add_context`.
    pub max_context_tokens: u32,
    /// The maximum number of tokens that can be used by `execute_model`.
    pub max_execute_tokens: u32,
    /// The maximum number of tokens that can be generated as output.
    pub max_output_tokens: u32,
}

/// `SamplingParamsConfig`: the configuration that specifies the default sampling
/// params.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SamplingParamsConfig {
    pub default_top_k: u32,
    pub default_temperature: f32,
}

/// `OnDeviceSession`: a model session that saves context for future
/// `execute_model()` calls.
///
/// Each method takes `&self`, since a session is shared with the callbacks of
/// its requests. Implementations keep their state in cells.
pub trait OnDeviceSession {
    fn get_token_limits(&self) -> &TokenLimits;

    /// Sets the input context for this session, replacing any previous context.
    /// `callback` is called with the number of tokens processed from `request`,
    /// or an error. Calling this cancels any ongoing executions, and invokes
    /// their callbacks with `OnDeviceError::Cancelled`.
    fn set_input(
        &self,
        request: Box<dyn MultimodalMessage>,
        callback: Box<dyn FnOnce(Result<usize, OnDeviceError>)>,
    );

    /// Adds context to this session, for future `execute_model()` calls. Calling
    /// this while an `execute_model()` is still streaming cancels that call.
    fn add_context(&self, request_metadata: &dyn MessageLite);

    /// Gets the probability score of the first token in `text` on top of the
    /// current context. The callback gets `None` if there is no on-device session.
    fn score(&self, text: &str, callback: OptimizationGuideModelScoreCallback);

    /// Executes the model with `request_metadata`, and streams the result to
    /// `callback`. Calling this while another `execute_model()` is still
    /// streaming cancels the previous call.
    fn execute_model(
        &self,
        request_metadata: &dyn MessageLite,
        callback: OptimizationGuideModelExecutionResultStreamingCallback,
    );

    /// Like `execute_model()`, with a constraint on the structure of the response.
    fn execute_model_with_response_constraint(
        &self,
        request_metadata: &dyn MessageLite,
        constraint: Option<ResponseConstraint>,
        callback: OptimizationGuideModelExecutionResultStreamingCallback,
    );

    /// Gets the size of `text` in tokens.
    fn get_size_in_tokens(&self, text: &str, callback: OptimizationGuideModelSizeInTokenCallback);

    /// Gets the size in tokens of `request_metadata` as it would be formatted by
    /// a call to `execute_model()`.
    fn get_execution_input_size_in_tokens(
        &self,
        request_metadata: &dyn MultimodalMessageReadView,
        callback: OptimizationGuideModelSizeInTokenCallback,
    );

    /// Gets the combined token size of `request_metadata` formatted as input
    /// context followed by execution input, or `None` on failure.
    fn get_input_size_in_tokens(
        &self,
        request_metadata: &dyn MultimodalMessageReadView,
        callback: OptimizationGuideModelSizeInTokenCallback,
    );

    /// The sampling params for the current session.
    fn get_sampling_params(&self) -> SamplingParams;

    /// The capabilities for the current session.
    fn get_capabilities(&self) -> Capabilities;

    /// The base model backing this session, or `Unknown`.
    fn get_base_model(&self) -> OnDeviceBaseModel {
        OnDeviceBaseModel::Unknown
    }

    /// The feature metadata from the `OnDeviceModelExecutionFeatureConfig`.
    fn get_on_device_feature_metadata(&self) -> &ProtoAny;

    /// Clones the session and its context. The C++ `Clone()`.
    fn clone_session(&self) -> Box<dyn OnDeviceSession>;

    /// Sets the priority for this session and any future clones.
    fn set_priority(&self, priority: Priority);
}

/// `OnDeviceModelControl::Observer`: observes base model lifecycle events
/// without replaying history. The methods do nothing by default, as in C++.
pub trait OnDeviceModelControlObserver {
    /// Called when a newly downloaded `base_model` transitions to `Installed`.
    fn on_model_installed(&self, _base_model: OnDeviceBaseModel) {}
    /// Called when an installed `base_model` finishes uninstalling.
    fn on_model_uninstalled(&self, _base_model: OnDeviceBaseModel) {}
}

/// `OnDeviceModelControl::ModelInstallState`: the persisted base model install
/// history. The values are stored in prefs, so they must not be renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ModelInstallState {
    /// Never completed installation (including initial registration/download).
    NeverInstalled = 0,
    /// Model weights are ready on disk (`OnAssetReady()`).
    Installed = 1,
    /// Previously installed and later uninstalled.
    Uninstalled = 2,
    /// Previously installed and retired as obsolete by a manifest update.
    UninstalledObsolete = 3,
}

impl ModelInstallState {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::UninstalledObsolete;
}

/// `OnDeviceModelControl::ModelStatus`: installation status of a base model
/// supported by the current manifest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ModelStatus {
    /// Model is downloaded on disk and ready to serve requests.
    Ready = 0,
    /// Model is supported on this device and available to be downloaded.
    Downloadable = 1,
    /// Model is being downloaded for the first time.
    Downloading = 2,
    /// A new version of an already-installed model is being downloaded.
    Updating = 3,
}

/// `OnDeviceModelControl::ModelSet`: the set of user-visible base models that
/// `get_models()`, `get_model_status()` and `add_models_changed_callback()`
/// operate on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ModelSet {
    /// Only models that are installed or in progress (`Ready`, `Downloading`,
    /// `Updating`). Skips feature-flag checks on `Downloadable` models.
    InstalledOrInProgress,
    /// Installed or in-progress models, plus `Downloadable` models enabled by
    /// client-side feature flags.
    All,
}

/// `OnDeviceModelControl::ModelInfo`: information about a user-visible base
/// model in the manifest.
#[derive(Clone, Debug, PartialEq)]
pub struct ModelInfo {
    /// Identifier of the base model.
    pub base_model: OnDeviceBaseModel,
    /// Current installation status of the model.
    pub status: ModelStatus,
    /// Disk size of the installed base model directory in bytes, or 0 if
    /// `status` is not `Ready`.
    pub size_bytes: u64,
    /// User-visible capability category from the manifest.
    pub category: OnDeviceModelCategory,
    /// Non-empty, non-localized model display name from the manifest (for
    /// example "Gemma 4").
    pub display_name: String,
}

impl ModelInfo {
    /// The constructor. The copy and move operations are the Rust defaults.
    pub fn new(
        base_model: OnDeviceBaseModel,
        status: ModelStatus,
        size_bytes: u64,
        category: OnDeviceModelCategory,
        display_name: String,
    ) -> Self {
        Self {
            base_model,
            status,
            size_bytes,
            category,
            display_name,
        }
    }
}

/// `OnDeviceModelControl::ModelsCallback`.
pub type ModelsCallback = Box<dyn FnOnce(Vec<ModelInfo>)>;

/// `OnDeviceModelControl`: manages, observes and controls on-device models.
pub trait OnDeviceModelControl {
    /// Uninstalls all downloaded on-device models and clears their usage history.
    fn uninstall_models(&self);

    /// Installs a specific base model capability along with any dependent
    /// adaptations and safety models. No-op unless the model has complete
    /// manifest UI metadata, is `Downloadable`, and is enabled by client-side
    /// feature flags.
    fn install_capability(&self, base_model: OnDeviceBaseModel);

    /// Uninstalls a specific base model capability along with any dependent
    /// adaptations and unshared safety models. No-op unless the model has
    /// complete manifest UI metadata and is `Ready`.
    fn uninstall_capability(&self, base_model: OnDeviceBaseModel);

    /// Waits for broker initialization, then replies with the user-visible base
    /// models in `model_set`, their status, and their sizes (for `Ready` models).
    /// Installed or in-progress models are always included. `Downloadable` models
    /// are included only under `ModelSet::All`, when enabled by client-side
    /// feature flags.
    fn get_models(&self, model_set: ModelSet, callback: ModelsCallback);

    /// Synchronously returns the live operational status of `base_model`, if the
    /// broker has finished initialization and the model is in `model_set`.
    /// Otherwise `None`. It does not promote broker initialization or compute
    /// disk sizes.
    fn get_model_status(
        &self,
        model_set: ModelSet,
        base_model: OnDeviceBaseModel,
    ) -> Option<ModelStatus>;

    /// Returns the persisted install history for `base_model`, without waiting
    /// for broker initialization.
    fn get_model_install_state(&self, base_model: OnDeviceBaseModel) -> ModelInstallState;

    fn add_observer(&self, observer: &Rc<dyn OnDeviceModelControlObserver>);
    fn remove_observer(&self, observer: &Rc<dyn OnDeviceModelControlObserver>);

    /// Registers `callback` to run when `get_models(model_set, ...)` changes.
    /// It does not replay history. The subscription removes the callback when it
    /// is dropped.
    fn add_models_changed_callback(
        &self,
        model_set: ModelSet,
        callback: Box<dyn Fn()>,
    ) -> Subscription;
}

/// `OnDeviceCapability`: provides capability information about the on-device
/// models served by the Optimization Guide.
///
/// The defaults are the C++ defaults: no broker, no model control, no session,
/// and the feature is not enabled.
pub trait OnDeviceCapability {
    /// Binds a model broker receiver to this capability.
    fn bind_model_broker(&self, _receiver: PendingReceiver<dyn ModelBroker>) {}

    /// Binds a model broker receiver and returns the remote, which is connected
    /// to it through a pipe on `queue`.
    fn bind_and_pass_remote_broker(&self, queue: &TaskQueue) -> PendingRemote<dyn ModelBroker> {
        let (remote, receiver) = pipe::<dyn ModelBroker>(queue);
        self.bind_model_broker(receiver);
        remote
    }

    /// Binds a debug interface for `chrome://on-device-internals`. The C++
    /// `PassKey` that limits callers to `PageHandler` is not ported.
    fn bind_model_broker_debug(&self, _receiver: PendingReceiver<dyn ModelBrokerDebug>) {}

    /// Returns the interface for managing installed on-device models, or `None`
    /// if not supported.
    fn get_model_control(&self) -> Option<&dyn OnDeviceModelControl> {
        None
    }

    /// Starts a session that allows streaming input and output from the model.
    /// Returns `None` if model execution is not supported. The session must not
    /// outlive the capability.
    fn start_session(
        &self,
        _feature: OnDeviceFeature,
        _config_params: &SessionConfigParams,
        _logger: Weak<OptimizationGuideLogger>,
    ) -> Option<Box<dyn OnDeviceSession>> {
        None
    }

    fn get_on_device_model_eligibility(
        &self,
        _feature: OnDeviceFeature,
    ) -> OnDeviceModelEligibilityReason {
        OnDeviceModelEligibilityReason::FeatureNotEnabled
    }

    /// Like `get_on_device_model_eligibility()`, but bumps the priority of
    /// related tasks, such as computing the performance class, before the
    /// eligibility is returned.
    fn get_on_device_model_eligibility_async(
        &self,
        _feature: OnDeviceFeature,
        _capabilities: &Capabilities,
        callback: Box<dyn FnOnce(OnDeviceModelEligibilityReason)>,
    ) {
        callback(OnDeviceModelEligibilityReason::FeatureNotEnabled);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use OnDeviceModelEligibilityReason as R;

    #[test]
    fn eligibility_names() {
        assert_eq!(R::Success.to_string(), "Success");
        assert_eq!(
            R::DeprecatedModelNotAvailable.to_string(),
            "ModelNotAvailable"
        );
        assert_eq!(R::MeteredNetwork.to_string(), "MeteredNetwork");
    }

    #[test]
    fn availability_of_each_reason() {
        assert_eq!(
            availability_from_eligibility_reason(R::Unknown),
            Some(ModelUnavailableReason::kUnknown)
        );
        assert_eq!(availability_from_eligibility_reason(R::Success), None);
        assert_eq!(
            availability_from_eligibility_reason(R::FeatureNotEnabled),
            Some(ModelUnavailableReason::kNotSupported)
        );
        assert_eq!(
            availability_from_eligibility_reason(R::MeteredNetwork),
            Some(ModelUnavailableReason::kTransientError)
        );
        assert_eq!(
            availability_from_eligibility_reason(R::NoOnDeviceFeatureUsed),
            Some(ModelUnavailableReason::kPendingUsage)
        );
        assert_eq!(
            availability_from_eligibility_reason(R::ValidationPending),
            Some(ModelUnavailableReason::kPendingAssets)
        );
    }

    #[test]
    fn detailed_reason_of_each_reason() {
        assert_eq!(
            not_supported_detailed_reason_from_eligibility_reason(R::GpuBlocked),
            Some(ModelNotSupportedDetailedReason::kGpuBlocked)
        );
        assert_eq!(
            not_supported_detailed_reason_from_eligibility_reason(R::ValidationPending),
            None
        );
        assert_eq!(
            not_supported_detailed_reason_from_eligibility_reason(R::Success),
            None
        );
    }

    #[test]
    fn default_streaming_result_is_ok() {
        let result = OptimizationGuideModelStreamingExecutionResult::default();
        assert!(result.response.is_ok());
        assert!(!result.provided_by_on_device);
        assert!(result.execution_info.is_none());
        assert_eq!(result.execution_duration, TimeDelta::default());
    }

    #[test]
    fn default_sampling_params() {
        let params = SamplingParams::default();
        assert_eq!(params.top_k, 1);
        assert_eq!(params.temperature, 0.0);
    }

    #[test]
    fn error_values_are_kept() {
        assert_eq!(OnDeviceError::InvalidRequest as i32, 1);
        assert_eq!(OnDeviceError::FailedToRunSafety as i32, 13);
        assert_eq!(OnDeviceError::MAX_VALUE, OnDeviceError::FailedToRunSafety);
    }
}
