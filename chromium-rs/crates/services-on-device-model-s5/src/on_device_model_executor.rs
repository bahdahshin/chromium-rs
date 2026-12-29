// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/on_device_model/ml/on_device_model_executor.{h,cc}`.
//!
//! The C++ reads the process-wide feature list, the UMA histograms, the
//! system memory and the sequences of the current thread. Here they are in an
//! [`ExecutorEnv`] that the caller builds. Sessions are in the submodule
//! [`session`].

pub mod session;

#[cfg(test)]
mod tests;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::os::fd::{IntoRawFd, OwnedFd};
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use chromium_base::feature::{FeatureList, FeatureParam};
use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;
use chromium_base::value::Value;
use chromium_mojom::mojo::public::mojom::base::file::File as MojomFile;
use chromium_mojom::mojo::public::mojom::base::file_path::FilePath as MojomFilePath;
use chromium_mojom::services::on_device_model::public::mojom::on_device_model as odmm;
use chromium_mojom::services::on_device_model::public::mojom::on_device_model_service::{
    LoadModelParams, ModelAssets as MojomModelAssets, ModelBackendType as MojomBackendType,
    ModelFile as MojomModelFile, ModelPerformanceHint as MojomPerformanceHint,
};
use components_optimization_guide_s6::optimization_guide_features::OPTIMIZATION_GUIDE_MODEL_EXECUTION;
use services_device_s1::chrome_ml_api::{
    ChromeMLCapabilities, ChromeMLGenerateOutput, ChromeMLModel, ChromeMLModelData,
    ChromeMLModelDescriptor, ChromeMLPerformanceInfo, PlatformFile, K_INVALID_PLATFORM_FILE,
};
use services_device_s1::chrome_ml_types::{ModelBackendType, ModelPerformanceHint};
use services_on_device_model_s1::backend::Backend;
use services_on_device_model_s1::backend_model::{BackendModel, ScopedAdaptation};
use services_on_device_model_s1::backend_session::BackendSession;
use services_on_device_model_s1::cpu::is_cpu_capable;
use services_on_device_model_s1::model_assets::{BaseFile, ModelAssets, ModelFile};
use services_on_device_model_s1::service_client::ServiceDisconnectReason;
use services_on_device_model_s2::performance_class::{
    get_device_and_performance_info, ChromeML as PerformanceChromeML,
    DeviceInfo as PerformanceDeviceInfo,
};
use services_on_device_model_s3::chrome_ml::ChromeML;
use services_on_device_model_s3::gpu_blocklist::{log_gpu_blocked, DeviceInfo};
use services_on_device_model_s4::constraint_factory::{ConstraintFactory, LlgApi};
use services_on_device_model_s4::sequenced_task_runner::SequencedTaskRunner;
use services_on_device_model_s4::session_accessor::{MojoBoundary, SessionAccessor, SessionConfig};
use services_webnn_s1::on_device_model_capabilities::{Capabilities, CapabilityFlags};
use services_webnn_s1::on_device_model_features::{
    get_on_device_model_max_top_k, ON_DEVICE_MODEL_AUDIO_CPU_NUM_THREADS,
    ON_DEVICE_MODEL_AUDIO_CPU_THREADS, ON_DEVICE_MODEL_GPU_PROGRAM_CACHE,
    ON_DEVICE_MODEL_GPU_WEIGHT_CACHE, ON_DEVICE_MODEL_SPECULATIVE_DECODING,
};

use self::session::{SessionContext, SessionImpl};

/// `kReserveTokensForSafety`.
const RESERVE_TOKENS_FOR_SAFETY: u32 = 2;

/// The maximum number of audio CPU threads of `GetAudioCpuNumThreads`.
const MAX_AUDIO_CPU_NUM_THREADS: i32 = 16;

/// The `FeatureParam`s of `kOptimizationGuideModelExecution`.
static PREFER_TEXTURE_WEIGHTS: FeatureParam<bool> = FeatureParam {
    feature: &OPTIMIZATION_GUIDE_MODEL_EXECUTION,
    name: "on_device_model_prefer_texture_weights",
    default: true,
};

static ENABLE_HOST_MAPPED_POINTER: FeatureParam<bool> = FeatureParam {
    feature: &OPTIMIZATION_GUIDE_MODEL_EXECUTION,
    name: "on_device_model_enable_host_mapped_pointer",
    default: true,
};

static USE_LOW_POWER: FeatureParam<bool> = FeatureParam {
    feature: &OPTIMIZATION_GUIDE_MODEL_EXECUTION,
    name: "on_device_model_use_low_power",
    default: false,
};

static ALLOW_FP16: FeatureParam<bool> = FeatureParam {
    feature: &OPTIMIZATION_GUIDE_MODEL_EXECUTION,
    name: "on_device_model_allow_fp16",
    default: true,
};

static USE_GPU_IR_MODEL: FeatureParam<bool> = FeatureParam {
    feature: &OPTIMIZATION_GUIDE_MODEL_EXECUTION,
    name: "on_device_model_use_gpu_ir_model",
    default: false,
};

/// Turns a mojom file handle into a file. The mojo layer of the caller does
/// this: `None` when the handle cannot be turned into a file.
pub trait FileFromHandle {
    fn file_from_handle(&self, file: MojomFile) -> Option<BaseFile>;
}

/// Reads one nullable mojom file. An absent file is the invalid file.
fn read_file(data: Option<MojomFile>, files: &dyn FileFromHandle) -> Option<BaseFile> {
    match data {
        None => Some(BaseFile::invalid()),
        Some(file) => files.file_from_handle(file),
    }
}

/// `ModelAssets` of `model_assets_mojom_traits`: converts the mojom value. A
/// file that cannot be read makes the whole conversion fail.
fn read_model_assets(data: MojomModelAssets, files: &dyn FileFromHandle) -> Option<ModelAssets> {
    let weights = match data.weights {
        MojomModelFile::File(file) => files.file_from_handle(file).map(ModelFile::from_file)?,
        MojomModelFile::Path(path) => ModelFile::from_path(PathBuf::from(path.path)),
    };
    let cache = read_file(data.cache, files)?;
    let encoder_cache = read_file(data.encoder_cache, files)?;
    let adapter_cache = read_file(data.adapter_cache, files)?;
    let program_cache = read_file(data.program_cache, files)?;
    let encoder_program_cache = read_file(data.encoder_program_cache, files)?;
    let adapter_program_cache = read_file(data.adapter_program_cache, files)?;
    let mtp_drafter_cache = read_file(data.mtp_drafter_cache, files)?;
    let mtp_drafter_program_cache = read_file(data.mtp_drafter_program_cache, files)?;
    let sp_model_path = data
        .sp_model_path
        .map(|path: MojomFilePath| PathBuf::from(path.path))
        .unwrap_or_default();
    Some(ModelAssets {
        weights,
        sp_model_path,
        cache,
        encoder_cache,
        adapter_cache,
        program_cache,
        encoder_program_cache,
        adapter_program_cache,
        mtp_drafter_cache,
        mtp_drafter_program_cache,
    })
}

/// `ModelBackendTypeTraits::from_mojom`.
fn backend_type_from_mojom(input: MojomBackendType) -> ModelBackendType {
    match input {
        MojomBackendType::kGpu => ModelBackendType::GpuBackend,
        MojomBackendType::kApu => ModelBackendType::ApuBackend,
        MojomBackendType::kCpu => ModelBackendType::CpuBackend,
    }
}

/// `ModelPerformanceHintTraits::from_mojom`.
fn performance_hint_from_mojom(input: MojomPerformanceHint) -> ModelPerformanceHint {
    match input {
        MojomPerformanceHint::kHighestQuality => ModelPerformanceHint::HighestQuality,
        MojomPerformanceHint::kFastestInference => ModelPerformanceHint::FastestInference,
    }
}

/// The values of `LoadModelParams` that `Init` reads, converted from mojom.
struct InitParams {
    backend_type: ModelBackendType,
    assets: ModelAssets,
    max_tokens: u32,
    adaptation_ranks: Vec<u32>,
    performance_hint: ModelPerformanceHint,
    vram_mb: u64,
}

/// `ml::QueryDeviceInfo` as the backend calls it. The C++ `RepeatingCallback`.
pub type QueryDeviceInfoFn = Rc<dyn Fn(&ChromeML, bool) -> DeviceInfo>;

/// Everything that the C++ code takes from the process: the feature list, the
/// histograms, the system memory, the sequences and the library's callbacks.
pub struct ExecutorEnv {
    /// The feature list that `base::FeatureList::IsEnabled` reads in C++.
    pub features: FeatureList,
    /// The histograms that the C++ records to.
    pub histograms: Histograms,
    /// The constraint library (llguidance) that the constraints use.
    pub llg: Arc<dyn LlgApi>,
    /// The mojo file and bitmap conversions of the session accessor.
    pub boundary: Rc<dyn MojoBoundary>,
    /// `model_task_runner_`: the sequence that runs the model calls.
    pub model_task_runner: Rc<dyn SequencedTaskRunner>,
    /// The sequence that the executor belongs to: the C++ current default
    /// sequence of the caller.
    pub owner: Rc<dyn SequencedTaskRunner>,
    /// The sequence that runs the work that the library schedules: the C++
    /// `base::ThreadPool`.
    pub thread_pool: Rc<dyn SequencedTaskRunner>,
    /// `ml::QueryDeviceInfo`, which the executor calls in `Init`.
    pub query_device_info: QueryDeviceInfoFn,
    /// `base::SysInfo::AmountOfTotalPhysicalMemory()`.
    pub total_physical_memory: u64,
    /// `base::SysInfo::NumberOfProcessors()`.
    pub number_of_processors: i32,
    /// Turns the mojom file handles of the load parameters into files.
    pub files: Rc<dyn FileFromHandle>,
}

thread_local! {
    /// The `Schedule` targets, by the context that the library passes back:
    /// the thread pool of each executor on this thread.
    static SCHEDULE_TARGETS: RefCell<HashMap<usize, Rc<dyn SequencedTaskRunner>>> =
        RefCell::new(HashMap::new());
}

/// `OnDeviceModelExecutor::Schedule`: runs `task` on the thread pool of the
/// executor that `context` names. With no registered executor the task runs
/// on the calling thread.
fn schedule(context: usize, task: Rc<dyn Fn()>) {
    let runner = SCHEDULE_TARGETS.with(|targets| targets.borrow().get(&context).cloned());
    match runner {
        Some(runner) => runner.post_task(Box::new(move || task())),
        None => task(),
    }
}

/// Registers the thread pool that [`schedule`] posts to for `context`.
fn register_schedule(context: usize, thread_pool: Rc<dyn SequencedTaskRunner>) {
    SCHEDULE_TARGETS.with(|targets| {
        targets.borrow_mut().insert(context, thread_pool);
    });
}

/// Removes the registration of [`register_schedule`].
fn unregister_schedule(context: usize) {
    let removed = SCHEDULE_TARGETS.with(|targets| targets.borrow_mut().remove(&context));
    drop(removed);
}

/// `GetAudioCpuNumThreads`: the audio encoder CPU thread count for ChromeML, or
/// 0 to keep the backend default.
fn get_audio_cpu_num_threads(features: &FeatureList) -> u32 {
    if !features.is_enabled(&ON_DEVICE_MODEL_AUDIO_CPU_THREADS) {
        return 0;
    }
    ON_DEVICE_MODEL_AUDIO_CPU_NUM_THREADS
        .get(features)
        .clamp(0, MAX_AUDIO_CPU_NUM_THREADS) as u32
}

/// `CalculateTokensPerSecond`: the float arithmetic of the C++ code, truncated
/// to an `int`.
pub(crate) fn calculate_tokens_per_second(num_tokens: i32, duration: TimeDelta) -> i32 {
    let micros = duration.in_micros();
    if micros <= 0 {
        return 0;
    }
    ((num_tokens as f32 / micros as f32) * 1_000_000.0) as i32
}

/// `GetModelResponsePrefix`: if `pieces` ends with `Token::kModel` and then a
/// text piece, returns the text piece.
pub(crate) fn get_model_response_prefix(pieces: &[odmm::InputPiece]) -> Option<String> {
    if pieces.len() < 2 {
        return None;
    }
    let token_piece = &pieces[pieces.len() - 2];
    match token_piece {
        odmm::InputPiece::Token(token) if *token == odmm::Token::kModel => {}
        _ => return None,
    }
    match pieces.last() {
        Some(odmm::InputPiece::Text(text)) => Some(text.clone()),
        _ => None,
    }
}

/// `Responder::ParseToolCalls`. Returns `None` if a tool call has arguments that
/// are not a JSON object.
pub(crate) fn parse_tool_calls(output: &ChromeMLGenerateOutput) -> Option<Vec<odmm::ToolCall>> {
    let mut calls = Vec::with_capacity(output.tool_calls.len());
    for call in &output.tool_calls {
        // The C++ CHECKs that the name is not empty.
        assert!(!call.name.is_empty(), "a tool call has a name");
        let parsed = Value::from_json(&call.arguments_json);
        match parsed {
            Some(Value::Dict(arguments)) => calls.push(odmm::ToolCall {
                call_id: call.call_id.clone(),
                name: call.name.clone(),
                arguments,
            }),
            _ => {
                eprintln!("Invalid tool call arguments JSON.");
                return None;
            }
        }
    }
    Some(calls)
}

/// The platform file of a `base::File`, duplicated as `TakePlatformFile` of a
/// copy gives it. `Ok(None)` for an invalid file. `Err(())` when a valid file
/// cannot be duplicated, for example when the process is out of descriptors:
/// the caller must not go on as if the file were missing.
fn duplicate_platform_file(file: &BaseFile) -> Result<Option<OwnedFd>, ()> {
    if !file.is_valid() {
        return Ok(None);
    }
    let duplicate = file.as_std().ok_or(())?.try_clone().map_err(|_| ())?;
    Ok(Some(OwnedFd::from(duplicate)))
}

/// The raw value of a platform file, where a missing file is
/// `K_INVALID_PLATFORM_FILE`. The descriptor leaves its owner here.
fn into_platform_file(file: Option<OwnedFd>) -> PlatformFile {
    file.map_or(K_INVALID_PLATFORM_FILE, IntoRawFd::into_raw_fd)
}

/// Copies an adaptation's parameters for a new session. Each session gets its
/// own duplicate of the weights file, as the C++ `base::File::Duplicate` gives.
/// A weights file that cannot be duplicated is treated as absent, which is what
/// an invalid `base::File` is.
fn copy_adaptation_params(
    params: &odmm::LoadAdaptationParams,
    boundary: &dyn MojoBoundary,
) -> odmm::LoadAdaptationParams {
    odmm::LoadAdaptationParams {
        assets: odmm::AdaptationAssets {
            weights: params
                .assets
                .weights
                .as_ref()
                .and_then(|weights| boundary.duplicate_file(weights)),
            weights_path: params.assets.weights_path.clone(),
        },
    }
}

/// Duplicates a model file for the library. A valid file that cannot be
/// duplicated fails the load.
fn duplicate_or_fail(file: &BaseFile) -> Result<Option<OwnedFd>, odmm::LoadModelResult> {
    duplicate_platform_file(file).map_err(|()| {
        eprintln!("A model file cannot be duplicated.");
        odmm::LoadModelResult::kFailedToLoadLibrary
    })
}

/// The `ChromeMLModelData` of `Init`: the files and paths of the model. Every
/// file is duplicated before any descriptor is set, so a failure closes the
/// duplicates that were made.
fn model_data_of(
    assets: &ModelAssets,
    backend_type: ModelBackendType,
    features: &FeatureList,
) -> Result<ChromeMLModelData, odmm::LoadModelResult> {
    let Some(sp_model_path) = assets.sp_model_path.to_str().map(str::to_owned) else {
        eprintln!("The sentencepiece model path is not UTF-8.");
        return Err(odmm::LoadModelResult::kFailedToLoadLibrary);
    };
    // The weights are loaded from a file descriptor if possible.
    let weights_fd = match &assets.weights {
        ModelFile::File(file) => duplicate_or_fail(file)?,
        ModelFile::Path(_) => None,
    };
    let weights_path = match &assets.weights {
        ModelFile::File(_) => None,
        ModelFile::Path(path) => {
            let Some(weights_path) = path.to_str().map(str::to_owned) else {
                eprintln!("The weights path is not UTF-8.");
                return Err(odmm::LoadModelResult::kFailedToLoadLibrary);
            };
            Some(weights_path)
        }
    };
    let speculative_decoding = features.is_enabled(&ON_DEVICE_MODEL_SPECULATIVE_DECODING);
    let enable_cache_file = backend_type == ModelBackendType::CpuBackend
        || features.is_enabled(&ON_DEVICE_MODEL_GPU_WEIGHT_CACHE);
    let enable_program_cache = features.is_enabled(&ON_DEVICE_MODEL_GPU_PROGRAM_CACHE)
        && backend_type == ModelBackendType::GpuBackend;
    let cache_fd = if enable_cache_file {
        duplicate_or_fail(&assets.cache)?
    } else {
        None
    };
    let mtp_drafter_cache_fd = if speculative_decoding && enable_cache_file {
        duplicate_or_fail(&assets.mtp_drafter_cache)?
    } else {
        None
    };
    let encoder_cache_fd = duplicate_or_fail(&assets.encoder_cache)?;
    let adapter_cache_fd = duplicate_or_fail(&assets.adapter_cache)?;
    let program_cache_fd = if enable_program_cache {
        duplicate_or_fail(&assets.program_cache)?
    } else {
        None
    };
    let mtp_drafter_program_cache_fd = if speculative_decoding && enable_program_cache {
        duplicate_or_fail(&assets.mtp_drafter_program_cache)?
    } else {
        None
    };

    // Every file is duplicated: the descriptors now belong to the library.
    let mut data = ChromeMLModelData::default();
    match &assets.weights {
        ModelFile::File(_) => data.weights_file = into_platform_file(weights_fd),
        ModelFile::Path(_) => {
            data.model_path = weights_path;
            data.sentencepiece_model_path = Some(sp_model_path);
        }
    }
    if let Some(fd) = cache_fd {
        data.cache_file = fd.into_raw_fd();
    }
    if let Some(fd) = mtp_drafter_cache_fd {
        data.mtp_drafter_cache_file = fd.into_raw_fd();
    }
    if let Some(fd) = encoder_cache_fd {
        data.encoder_cache_file = fd.into_raw_fd();
    }
    if let Some(fd) = adapter_cache_fd {
        data.adapter_cache_file = fd.into_raw_fd();
    }
    if let Some(fd) = program_cache_fd {
        data.program_cache_file = fd.into_raw_fd();
    }
    if let Some(fd) = mtp_drafter_program_cache_fd {
        data.mtp_drafter_program_cache_file = fd.into_raw_fd();
    }
    Ok(data)
}

/// `ml::BackendImpl`: creates models on the device.
pub struct BackendImpl {
    /// `chrome_ml_`. `None` when the library did not load.
    chrome_ml: Option<&'static ChromeML>,
    /// `query_device_info_fn_`.
    query_device_info_fn: QueryDeviceInfoFn,
    env: Rc<ExecutorEnv>,
}

impl BackendImpl {
    /// `BackendImpl(chrome_ml)`: the query function of the environment, which
    /// is `ml::QueryDeviceInfo` in production.
    pub fn new_with_default_query(
        chrome_ml: Option<&'static ChromeML>,
        env: Rc<ExecutorEnv>,
    ) -> Self {
        let query_device_info_fn = Rc::clone(&env.query_device_info);
        BackendImpl::new(chrome_ml, query_device_info_fn, env)
    }

    /// `BackendImpl(chrome_ml, query_device_info_fn)`.
    pub fn new(
        chrome_ml: Option<&'static ChromeML>,
        query_device_info_fn: QueryDeviceInfoFn,
        env: Rc<ExecutorEnv>,
    ) -> Self {
        BackendImpl {
            chrome_ml,
            query_device_info_fn,
            env,
        }
    }
}

impl Backend for BackendImpl {
    fn can_create(&self) -> Result<(), ServiceDisconnectReason> {
        let Some(chrome_ml) = self.chrome_ml else {
            return Err(ServiceDisconnectReason::FailedToLoadLibrary);
        };
        let device_info = (self.query_device_info_fn)(chrome_ml, false);
        let cpu_capable = is_cpu_capable(
            &self.env.features,
            self.env.total_physical_memory,
            self.env.number_of_processors,
        );
        if !cpu_capable && device_info.gpu_blocked_reason != odmm::GpuBlockedReason::kNotBlocked {
            log_gpu_blocked(&self.env.histograms, device_info.gpu_blocked_reason);
            return match device_info.gpu_blocked_reason {
                odmm::GpuBlockedReason::kBlocklisted => Err(ServiceDisconnectReason::GpuBlocked),
                odmm::GpuBlockedReason::kBlocklistedForCpuAdapter => {
                    Err(ServiceDisconnectReason::GpuBlockedCpuAdapter)
                }
                odmm::GpuBlockedReason::kGpuConfigError => {
                    Err(ServiceDisconnectReason::GpuConfigError)
                }
                // Unreachable: the guard above excludes this value.
                odmm::GpuBlockedReason::kNotBlocked => Ok(()),
            };
        }
        Ok(())
    }

    fn get_capabilities(&self, model_file: ModelFile) -> Capabilities {
        let mut result = Capabilities::new();
        let Some(chrome_ml) = self.chrome_ml else {
            return result;
        };
        let platform_file = match model_file {
            ModelFile::File(file) => match duplicate_platform_file(&file) {
                Ok(file) => into_platform_file(file),
                // The library would read the file as missing, so no answer is given.
                Err(()) => return result,
            },
            ModelFile::Path(path) => {
                into_platform_file(std::fs::File::open(&path).ok().map(OwnedFd::from))
            }
        };
        let mut capabilities = ChromeMLCapabilities {
            image_input: false,
            audio_input: false,
        };
        if !chrome_ml.get_capabilities(platform_file, &mut capabilities) {
            return result;
        }
        if capabilities.image_input {
            result.insert(CapabilityFlags::ImageInput);
        }
        if capabilities.audio_input {
            result.insert(CapabilityFlags::AudioInput);
        }
        result
    }

    fn create_with_result(
        &self,
        params: LoadModelParams,
        on_complete: Box<dyn FnOnce()>,
    ) -> Result<Box<dyn BackendModel>, odmm::LoadModelResult> {
        // A missing library is reported as a load failure, since there is no
        // library to create the model with.
        let Some(chrome_ml) = self.chrome_ml else {
            return Err(odmm::LoadModelResult::kFailedToLoadLibrary);
        };
        OnDeviceModelExecutor::create_with_result(
            chrome_ml,
            Rc::clone(&self.env),
            params,
            on_complete,
        )
        .map(|model| Box::new(ModelHandle(model)) as Box<dyn BackendModel>)
    }

    fn get_device_and_performance_info(&self) -> (odmm::DevicePerformanceInfo, odmm::DeviceInfo) {
        // A missing library gives the default values, since there is no library
        // to query.
        let Some(chrome_ml) = self.chrome_ml else {
            return (
                odmm::DevicePerformanceInfo::default(),
                odmm::DeviceInfo::default(),
            );
        };
        let info = (self.query_device_info_fn)(chrome_ml, true);
        let query_info = PerformanceDeviceInfo {
            vendor_id: info.vendor_id,
            device_id: info.device_id,
            driver_version: info.driver_version.clone(),
            supports_fp16: info.supports_fp16,
            gpu_blocked_reason: info.gpu_blocked_reason,
        };
        get_device_and_performance_info(
            &PerformanceChromeMLAdapter(chrome_ml),
            &query_info,
            &self.env.features,
            &self.env.histograms,
            self.env.total_physical_memory,
        )
    }
}

/// The part of `ChromeML` that the performance class code calls.
struct PerformanceChromeMLAdapter(&'static ChromeML);

impl PerformanceChromeML for PerformanceChromeMLAdapter {
    fn get_estimated_performance(&self, info: &mut ChromeMLPerformanceInfo) -> bool {
        self.0.get_estimated_performance(info)
    }
}

/// The model that `BackendImpl` returns: a handle to the executor.
struct ModelHandle(Rc<OnDeviceModelExecutor>);

impl BackendModel for ModelHandle {
    fn create_session(
        &self,
        adaptation: Option<&ScopedAdaptation>,
        has_post_processor: bool,
        params: odmm::SessionParams,
    ) -> Box<dyn BackendSession> {
        self.0
            .create_session(adaptation, has_post_processor, params)
    }

    fn load_adaptation(&self, params: odmm::LoadAdaptationParams) -> Option<ScopedAdaptation> {
        self.0.load_adaptation(params)
    }

    fn unload_adaptation(&self, adaptation_id: u32) {
        self.0.unload_adaptation(adaptation_id);
    }

    fn load_post_processor(&self, params: odmm::LoadPostProcessorParams) -> odmm::LoadModelResult {
        self.0.load_post_processor(params)
    }
}

/// `ml::OnDeviceModelExecutor`: loads a model with ChromeML, and creates its
/// sessions. It is shared through `Rc`, since the scoped adaptations refer to it.
pub struct OnDeviceModelExecutor {
    /// The weak pointer that adaptations and the model handle use.
    self_weak: Weak<OnDeviceModelExecutor>,
    /// `chrome_ml_`.
    chrome_ml: &'static ChromeML,
    env: Rc<ExecutorEnv>,
    /// `adaptation_params_`: the parameters of the adaptations that are loaded.
    adaptation_params: RefCell<HashMap<u32, odmm::LoadAdaptationParams>>,
    /// `model_`. Zero when there is no model.
    model: Cell<ChromeMLModel>,
    /// `postprocessor_model_`. Zero when there is no post-processor.
    postprocessor_model: Cell<ChromeMLModel>,
    /// `max_tokens_`.
    max_tokens: Cell<u32>,
    /// `next_adaptation_id_`.
    next_adaptation_id: Cell<u32>,
    /// `constraint_factory_`.
    constraint_factory: Rc<RefCell<ConstraintFactory>>,
    /// The context that the sessions of this executor share.
    session_ctx: Rc<SessionContext>,
}

impl OnDeviceModelExecutor {
    fn new(
        self_weak: Weak<OnDeviceModelExecutor>,
        chrome_ml: &'static ChromeML,
        env: Rc<ExecutorEnv>,
    ) -> Self {
        let constraint_factory = Rc::new(RefCell::new(ConstraintFactory::create(
            chrome_ml,
            Arc::clone(&env.llg),
        )));
        let session_ctx = Rc::new(SessionContext {
            owner: Rc::clone(&env.owner),
            histograms: env.histograms.clone(),
        });
        OnDeviceModelExecutor {
            self_weak,
            chrome_ml,
            env,
            adaptation_params: RefCell::new(HashMap::new()),
            model: Cell::new(0),
            postprocessor_model: Cell::new(0),
            max_tokens: Cell::new(0),
            next_adaptation_id: Cell::new(0),
            constraint_factory,
            session_ctx,
        }
    }

    /// The context of `SessionCreateModel`: the address of this executor.
    /// `GetConstraintFactory`.
    pub fn get_constraint_factory(&self) -> Rc<RefCell<ConstraintFactory>> {
        Rc::clone(&self.constraint_factory)
    }

    fn key(&self) -> usize {
        self as *const OnDeviceModelExecutor as usize
    }

    /// `OnDeviceModelExecutor::CreateWithResult`.
    pub fn create_with_result(
        chrome_ml: &'static ChromeML,
        env: Rc<ExecutorEnv>,
        params: LoadModelParams,
        on_complete: Box<dyn FnOnce()>,
    ) -> Result<Rc<OnDeviceModelExecutor>, odmm::LoadModelResult> {
        // The mojom value is converted before anything is created: a value that
        // cannot be read fails the load, as the C++ traits reject the message.
        let assets = read_model_assets(params.assets, env.files.as_ref())
            .ok_or(odmm::LoadModelResult::kFailedToLoadLibrary)?;
        let init_params = InitParams {
            backend_type: backend_type_from_mojom(params.backend_type),
            assets,
            max_tokens: params.max_tokens,
            adaptation_ranks: params.adaptation_ranks,
            performance_hint: performance_hint_from_mojom(params.performance_hint),
            vram_mb: params.vram_mb,
        };
        let executor =
            Rc::new_cyclic(|weak| OnDeviceModelExecutor::new(weak.clone(), chrome_ml, env));
        register_schedule(executor.key(), Rc::clone(&executor.env.thread_pool));
        match executor.init(init_params, on_complete) {
            odmm::LoadModelResult::kSuccess => Ok(executor),
            result => Err(result),
        }
    }

    /// `OnDeviceModelExecutor::Init`.
    fn init(&self, params: InitParams, on_complete: Box<dyn FnOnce()>) -> odmm::LoadModelResult {
        let device_info = (self.env.query_device_info)(self.chrome_ml, false);
        if params.backend_type == ModelBackendType::GpuBackend
            && device_info.gpu_blocked_reason != odmm::GpuBlockedReason::kNotBlocked
        {
            eprintln!(
                "GPU blocked for on-device model. Reason: {}",
                device_info.gpu_blocked_reason as i32
            );
            return odmm::LoadModelResult::kGpuBlocked;
        }
        let backend_type = params.backend_type;
        let assets: ModelAssets = params.assets;
        let max_tokens = params.max_tokens.max(RESERVE_TOKENS_FOR_SAFETY);
        self.max_tokens.set(max_tokens);
        let features = &self.env.features;
        let data = match model_data_of(&assets, backend_type, features) {
            Ok(data) => data,
            Err(result) => return result,
        };

        let adaptation_ranks = params.adaptation_ranks;
        let descriptor = ChromeMLModelDescriptor {
            backend_type,
            model_data: &data,
            max_tokens,
            temperature: 0.0,
            top_k: get_on_device_model_max_top_k(),
            adaptation_ranks: &adaptation_ranks,
            prefer_texture_weights: PREFER_TEXTURE_WEIGHTS.get(features),
            enable_host_mapped_pointer: ENABLE_HOST_MAPPED_POINTER.get(features),
            use_low_power: USE_LOW_POWER.get(features),
            allow_fp16: ALLOW_FP16.get(features),
            enable_speculative_decoding: false,
            use_gpu_ir_model: USE_GPU_IR_MODEL.get(features),
            performance_hint: params.performance_hint,
            vram_mb: params.vram_mb,
            audio_cpu_num_threads: get_audio_cpu_num_threads(features),
        };

        let model = self
            .chrome_ml
            .session_create_model(Some(&descriptor), self.key(), schedule);
        self.model.set(model);
        self.env.model_task_runner.post_task(on_complete);
        if model == 0 {
            eprintln!("SessionCreateModel failed.");
            return odmm::LoadModelResult::kFailedToLoadLibrary;
        }
        odmm::LoadModelResult::kSuccess
    }
}

impl Drop for OnDeviceModelExecutor {
    /// `~OnDeviceModelExecutor`: destroys the post-processor, then the model,
    /// on the model task runner.
    fn drop(&mut self) {
        unregister_schedule(self.key());
        let chrome_ml = self.chrome_ml;
        let postprocessor_model = self.postprocessor_model.get();
        if postprocessor_model != 0 {
            self.env.model_task_runner.post_task(Box::new(move || {
                destroy_model(chrome_ml, postprocessor_model);
            }));
        }
        let model = self.model.get();
        if model != 0 {
            self.env.model_task_runner.post_task(Box::new(move || {
                destroy_model(chrome_ml, model);
            }));
        }
    }
}

/// `DestroyModel`.
fn destroy_model(chrome_ml: &ChromeML, model: ChromeMLModel) {
    chrome_ml.destroy_model(model);
}

impl BackendModel for OnDeviceModelExecutor {
    fn create_session(
        &self,
        adaptation: Option<&ScopedAdaptation>,
        has_post_processor: bool,
        params: odmm::SessionParams,
    ) -> Box<dyn BackendSession> {
        let mut adaptation_id = None;
        let mut adaptation_params = None;
        if let Some(adaptation) = adaptation {
            let id = adaptation.adaptation_id();
            adaptation_id = Some(id);
            let loaded = self.adaptation_params.borrow();
            let found = loaded.get(&id);
            assert!(found.is_some(), "the adaptation is loaded");
            adaptation_params =
                found.map(|params| copy_adaptation_params(params, self.env.boundary.as_ref()));
        }
        let postprocessor_model = if has_post_processor {
            self.postprocessor_model.get()
        } else {
            0
        };
        let config = SessionConfig {
            model: self.model.get(),
            postprocessor_model,
            params: Some(params),
            adaptation_params,
            adaptation_id,
        };
        let session = SessionAccessor::create(
            self.chrome_ml,
            Rc::clone(&self.env.model_task_runner),
            self.env.features.clone(),
            Rc::clone(&self.env.boundary),
            config,
        );
        Box::new(SessionImpl::new(
            session,
            self.max_tokens
                .get()
                .saturating_sub(RESERVE_TOKENS_FOR_SAFETY),
            adaptation_id,
            Rc::clone(&self.constraint_factory),
            Rc::clone(&self.session_ctx),
        ))
    }

    fn load_adaptation(&self, params: odmm::LoadAdaptationParams) -> Option<ScopedAdaptation> {
        let id = self.next_adaptation_id.get();
        self.next_adaptation_id.set(id.wrapping_add(1));
        self.adaptation_params.borrow_mut().insert(id, params);
        let model: Weak<dyn BackendModel> = self.self_weak.clone();
        Some(ScopedAdaptation::new(model, id))
    }

    fn unload_adaptation(&self, adaptation_id: u32) {
        let removed = self.adaptation_params.borrow_mut().remove(&adaptation_id);
        drop(removed);
    }

    fn load_post_processor(&self, params: odmm::LoadPostProcessorParams) -> odmm::LoadModelResult {
        let boundary = &self.env.boundary;
        let odmm::LoadPostProcessorParams {
            weights,
            cache,
            max_tokens,
        } = params;
        let weights = match weights {
            Some(weights) if boundary.file_is_valid(&weights) => weights,
            _ => {
                eprintln!("Invalid LoadPostProcessorParams.");
                return odmm::LoadModelResult::kFailedToLoadLibrary;
            }
        };
        if self.postprocessor_model.get() != 0 {
            return odmm::LoadModelResult::kSuccess;
        }
        let weights_file = boundary.take_platform_file(weights);
        let cache_file = match cache {
            Some(cache) if boundary.file_is_valid(&cache) => boundary.take_platform_file(cache),
            _ => K_INVALID_PLATFORM_FILE,
        };
        let data = ChromeMLModelData {
            weights_file,
            cache_file,
            ..Default::default()
        };
        // Every field that the C++ designated initializer does not name is zero.
        let descriptor = ChromeMLModelDescriptor {
            backend_type: ModelBackendType::CpuBackend,
            model_data: &data,
            max_tokens,
            temperature: 0.0,
            top_k: 0,
            adaptation_ranks: &[],
            prefer_texture_weights: false,
            enable_host_mapped_pointer: false,
            use_low_power: false,
            allow_fp16: false,
            enable_speculative_decoding: false,
            use_gpu_ir_model: false,
            performance_hint: ModelPerformanceHint::HighestQuality,
            vram_mb: 0,
            audio_cpu_num_threads: 0,
        };
        let model = self
            .chrome_ml
            .session_create_model(Some(&descriptor), self.key(), schedule);
        self.postprocessor_model.set(model);
        if model == 0 {
            eprintln!("SessionCreateModel for postprocessor failed.");
            return odmm::LoadModelResult::kFailedToLoadLibrary;
        }
        odmm::LoadModelResult::kSuccess
    }
}
