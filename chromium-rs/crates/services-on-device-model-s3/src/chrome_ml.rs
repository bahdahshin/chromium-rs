// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/on_device_model/ml/chrome_ml.h` and `chrome_ml.cc`.
//!
//! `ChromeML` is a wrapper over the function table of the ChromeML library
//! (`ChromeMLAPI`, in `services-device-s1`). Each method forwards to one entry
//! of the table, as the C++ does.
//!
//! `ChromeML::Create` loads the library through `ChromeMLHolder::Create`, calls
//! the Dawn proc table functions, and installs the callback tables. The Dawn
//! calls are the trait [`DawnProcs`], and the GPU information is the trait
//! [`GpuInfoCollector`]. `ChromeML::get` keeps one object per thread, as the
//! holder owns a library that is not `Send`. The crash keys and the `LOG` lines
//! go through the trait [`callbacks::CrashLog`], which the caller implements.

use std::cell::OnceCell;
use std::path::Path;
use std::sync::{Arc, RwLock};

use chromium_base::feature::FeatureList;
use services_device_s1::chrome_ml_api::{
    ChromeMLAPI, ChromeMLASRAPI, ChromeMLASRStreamOptions, ChromeMLAdaptationDescriptor,
    ChromeMLAppendOptions, ChromeMLCancel, ChromeMLCapabilities, ChromeMLConstraint,
    ChromeMLConstraintFns, ChromeMLConstraintMask, ChromeMLExecuteOptions, ChromeMLFatalErrorFn,
    ChromeMLGenerateOptions, ChromeMLGetProbabilitiesBlockingFn, ChromeMLGetTokenizerParamsV3Fn,
    ChromeMLMetricsFns, ChromeMLModel, ChromeMLModelDescriptor, ChromeMLPerformanceInfo,
    ChromeMLScheduleFn, ChromeMLScoreFn, ChromeMLSession, ChromeMLSizeInTokensFn, DawnProcTable,
    GpuDelegatePrecision, PlatformFile, TfLiteDelegate, WGPUAdapter,
};
use services_device_s1::chrome_ml_types::InputPiece;
use services_device_s2::chrome_ml_holder::{ChromeMLHolder, NativeLibraryLoader};
use services_on_device_model_s1::chrome_ml_audio_buffer::AudioBuffer;

use crate::chrome_ml_callbacks::{self as callbacks, GpuErrorSink, LlguidanceApi};
use crate::gpu_blocklist::GpuInfoCollector;

/// `ml::ChromeML`.
///
/// The C++ owns a `ChromeMLHolder`, which owns the loaded library, and keeps a
/// pointer to its table. The table holds only function pointers, so this port
/// keeps a copy of it next to the holder.
pub struct ChromeML {
    /// `holder_`: owns the library, when the object was made from one.
    holder: Option<ChromeMLHolder>,
    /// `api_`.
    api: ChromeMLAPI,
}

impl ChromeML {
    /// `ChromeML(std::unique_ptr<ChromeMLHolder> holder)`.
    pub fn from_holder(holder: ChromeMLHolder) -> Self {
        let api = *holder.api();
        ChromeML {
            holder: Some(holder),
            api,
        }
    }

    /// `ChromeML(const ChromeMLAPI* api)`, and `CreateForTesting(const
    /// ChromeMLAPI* api)`. The C++ keeps the pointer, which the caller owns.
    /// The copy here is the same table.
    pub fn from_api(api: &ChromeMLAPI) -> Self {
        ChromeML {
            holder: None,
            api: *api,
        }
    }

    /// Whether this object owns a loaded library. `holder_` in C++.
    pub fn has_holder(&self) -> bool {
        self.holder.is_some()
    }

    /// `TryInitDawnProcs(procs)`.
    pub fn try_init_dawn_procs(&self, procs: &DawnProcTable) -> bool {
        (self.api.try_init_dawn_procs)(procs)
    }

    /// `SetMetricsFns(fns)`. Does nothing if the library does not have it.
    pub fn set_metrics_fns(&self, fns: Option<&ChromeMLMetricsFns>) {
        if let Some(function) = self.api.set_metrics_fns {
            function(fns);
        }
    }

    /// `SetFatalErrorFn(error_fn)`.
    pub fn set_fatal_error_fn(&self, error_fn: ChromeMLFatalErrorFn) {
        if let Some(function) = self.api.set_fatal_error_fn {
            function(error_fn);
        }
    }

    /// `DestroyModel(model)`.
    pub fn destroy_model(&self, model: ChromeMLModel) {
        (self.api.destroy_model)(model);
    }

    /// `GetEstimatedPerformance(performance_info)`.
    pub fn get_estimated_performance(
        &self,
        performance_info: &mut ChromeMLPerformanceInfo,
    ) -> bool {
        (self.api.get_estimated_performance)(performance_info)
    }

    /// `QueryGPUAdapter(adapter_callback_fn, userdata)`.
    pub fn query_gpu_adapter(
        &self,
        adapter_callback_fn: fn(adapter: WGPUAdapter, userdata: usize),
        userdata: usize,
    ) -> bool {
        (self.api.query_gpu_adapter)(adapter_callback_fn, userdata)
    }

    /// `GetCapabilities(file, capabilities)`.
    pub fn get_capabilities(
        &self,
        file: PlatformFile,
        capabilities: &mut ChromeMLCapabilities,
    ) -> bool {
        self.api
            .get_capabilities
            .is_some_and(|function| function(file, capabilities))
    }

    /// `SetFatalErrorNonGpuFn(error_fn)`.
    pub fn set_fatal_error_non_gpu_fn(&self, error_fn: ChromeMLFatalErrorFn) {
        if let Some(function) = self.api.set_fatal_error_non_gpu_fn {
            function(error_fn);
        }
    }

    /// `SessionCreateModel(descriptor, context, schedule)`.
    pub fn session_create_model(
        &self,
        descriptor: Option<&ChromeMLModelDescriptor<'_>>,
        context: usize,
        schedule: ChromeMLScheduleFn,
    ) -> ChromeMLModel {
        (self.api.session_create_model)(descriptor, context, schedule)
    }

    /// `SessionAppend(session, options, cancel)`.
    pub fn session_append(
        &self,
        session: ChromeMLSession,
        options: &ChromeMLAppendOptions<'_>,
        cancel: ChromeMLCancel,
    ) -> bool {
        (self.api.session_append)(session, options, cancel)
    }

    /// `SessionGenerate(session, options, cancel)`.
    pub fn session_generate(
        &self,
        session: ChromeMLSession,
        options: &ChromeMLGenerateOptions,
        cancel: ChromeMLCancel,
    ) -> bool {
        (self.api.session_generate)(session, options, cancel)
    }

    /// `SessionExecuteModel(session, model, options, cancel)`.
    pub fn session_execute_model(
        &self,
        session: ChromeMLSession,
        model: ChromeMLModel,
        options: &mut ChromeMLExecuteOptions<'_>,
        cancel: ChromeMLCancel,
    ) -> bool {
        (self.api.session_execute_model)(session, model, options, cancel)
    }

    /// `SessionSizeInTokens(session, text, fn)`.
    pub fn session_size_in_tokens(
        &self,
        session: ChromeMLSession,
        text: &[u8],
        fn_: &ChromeMLSizeInTokensFn,
    ) {
        (self.api.session_size_in_tokens)(session, text, fn_);
    }

    /// `SessionSizeInTokensInputPiece(session, model, input, fn)`. The C++
    /// takes a pointer and a size; the slice carries both.
    pub fn session_size_in_tokens_input_piece(
        &self,
        session: ChromeMLSession,
        model: ChromeMLModel,
        input: &[InputPiece],
        fn_: &ChromeMLSizeInTokensFn,
    ) {
        (self.api.session_size_in_tokens_input_piece)(session, model, input, fn_);
    }

    /// `SessionScore(session, text, fn)`.
    pub fn session_score(&self, session: ChromeMLSession, text: &[u8], fn_: &ChromeMLScoreFn) {
        (self.api.session_score)(session, text, fn_);
    }

    /// `SessionGetProbabilitiesBlocking(session, input, fn)`.
    pub fn session_get_probabilities_blocking(
        &self,
        session: ChromeMLSession,
        input: &[u8],
        fn_: &ChromeMLGetProbabilitiesBlockingFn,
    ) {
        (self.api.session_get_probabilities_blocking)(session, input, fn_);
    }

    /// `CreateSession(model, descriptor)`.
    pub fn create_session(
        &self,
        model: ChromeMLModel,
        descriptor: Option<&ChromeMLAdaptationDescriptor<'_>>,
    ) -> ChromeMLSession {
        (self.api.create_session)(model, descriptor)
    }

    /// `CloneSession(session)`.
    pub fn clone_session(&self, session: ChromeMLSession) -> ChromeMLSession {
        (self.api.clone_session)(session)
    }

    /// `DestroySession(session)`.
    pub fn destroy_session(&self, session: ChromeMLSession) {
        (self.api.destroy_session)(session);
    }

    /// `CreateCancel()`.
    pub fn create_cancel(&self) -> ChromeMLCancel {
        (self.api.create_cancel)()
    }

    /// `DestroyCancel(cancel)`.
    pub fn destroy_cancel(&self, cancel: ChromeMLCancel) {
        (self.api.destroy_cancel)(cancel);
    }

    /// `CancelExecuteModel(cancel)`.
    pub fn cancel_execute_model(&self, cancel: ChromeMLCancel) {
        (self.api.cancel_execute_model)(cancel);
    }

    /// `SetConstraintFns(fns)`.
    pub fn set_constraint_fns(&self, fns: Option<&ChromeMLConstraintFns>) {
        if let Some(function) = self.api.set_constraint_fns {
            function(fns);
        }
    }

    /// `GetTokenizerParams(model, session, fn)`: the C++ calls the v3 entry.
    pub fn get_tokenizer_params(
        &self,
        model: ChromeMLModel,
        session: ChromeMLSession,
        fn_: &ChromeMLGetTokenizerParamsV3Fn,
    ) -> bool {
        (self.api.get_tokenizer_params_v3)(model, session, fn_)
    }

    /// `HasCreateGpuDelegate()`: whether the library has the function.
    pub fn has_create_gpu_delegate(&self) -> bool {
        self.api.create_gpu_delegate.is_some()
    }

    /// `HasDestroyGpuDelegate()`: whether the library has the function.
    pub fn has_destroy_gpu_delegate(&self) -> bool {
        self.api.destroy_gpu_delegate.is_some()
    }

    /// `CreateGpuDelegate()`.
    pub fn create_gpu_delegate(&self) -> Option<TfLiteDelegate> {
        self.api.create_gpu_delegate.and_then(|function| function())
    }

    /// `CreateGpuDelegateWithPrecision(precision)`.
    pub fn create_gpu_delegate_with_precision(
        &self,
        precision: GpuDelegatePrecision,
    ) -> Option<TfLiteDelegate> {
        self.api
            .create_gpu_delegate_with_precision
            .and_then(|function| function(precision))
    }

    /// `DestroyGpuDelegate(delegate)`.
    pub fn destroy_gpu_delegate(&self, delegate: TfLiteDelegate) {
        if let Some(function) = self.api.destroy_gpu_delegate {
            function(delegate);
        }
    }

    /// `ASRCreateStream(session, options)`.
    pub fn asr_create_stream(
        &self,
        session: ChromeMLSession,
        options: Option<&ChromeMLASRStreamOptions>,
    ) -> usize {
        (self.asr_api().create_stream)(session, options)
    }

    /// `ASRAddAudioChunk(stream, audio_buffer)`.
    pub fn asr_add_audio_chunk(&self, stream: usize, audio_buffer: &mut AudioBuffer) {
        (self.asr_api().add_audio_chunk)(stream, audio_buffer);
    }

    /// `ASRDestroyStream(stream)`.
    pub fn asr_destroy_stream(&self, stream: usize) {
        (self.asr_api().destroy_stream)(stream);
    }

    /// `ASREndStream(stream)`.
    pub fn asr_end_stream(&self, stream: usize) {
        if let Some(function) = self.asr_api().end_stream {
            function(stream);
        }
    }

    fn asr_api(&self) -> &ChromeMLASRAPI {
        &self.api.asr_api
    }
}

/// The Dawn calls of `ChromeML::Create`: `dawn::native::GetProcs()` and
/// `dawnProcSetProcs`. Dawn is not in the tree, so the caller supplies them.
pub trait DawnProcs {
    /// `dawn::native::GetProcs()`.
    fn get_procs(&self) -> DawnProcTable;
    /// `dawnProcSetProcs(procs)`.
    fn set_procs(&self, procs: &DawnProcTable);
}

/// The process-wide sinks that the C callbacks reach. The callbacks of the
/// library have no context argument, so [`ChromeML::create`] installs the sinks
/// here. The C++ callbacks reach the process-wide UMA recorder and the llguidance
/// library the same way.
struct InstalledSinks {
    gpu_error: Arc<dyn GpuErrorSink + Send + Sync>,
    llguidance: Arc<dyn LlguidanceApi + Send + Sync>,
}

static INSTALLED_SINKS: RwLock<Option<InstalledSinks>> = RwLock::new(None);

/// Replaces the installed sinks. A later `create` replaces them again.
fn install_sinks(
    gpu_error: Arc<dyn GpuErrorSink + Send + Sync>,
    llguidance: Arc<dyn LlguidanceApi + Send + Sync>,
) {
    let mut installed = match INSTALLED_SINKS.write() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    *installed = Some(InstalledSinks {
        gpu_error,
        llguidance,
    });
}

/// The GPU error sink, if [`ChromeML::create`] has installed the sinks.
fn installed_gpu_error_sink() -> Option<Arc<dyn GpuErrorSink + Send + Sync>> {
    let installed = match INSTALLED_SINKS.read() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    installed.as_ref().map(|sinks| sinks.gpu_error.clone())
}

/// The installed sinks: `(gpu_error, llguidance)`.
///
/// # Panics
///
/// Panics if no sinks are installed. A callback of the library can only run
/// after [`ChromeML::create`] has installed them, so this is a bug of the
/// caller, as a call into an unloaded library would be in C++.
fn installed_sinks() -> (
    Arc<dyn GpuErrorSink + Send + Sync>,
    Arc<dyn LlguidanceApi + Send + Sync>,
) {
    let installed = match INSTALLED_SINKS.read() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    match installed.as_ref() {
        Some(sinks) => (sinks.gpu_error.clone(), sinks.llguidance.clone()),
        None => panic!("ChromeML callback called before its sinks were installed"),
    }
}

/// `FatalGpuErrorFn` as the C callback.
fn gpu_error_callback(msg: &str) {
    let (gpu_error, _) = installed_sinks();
    callbacks::fatal_gpu_error_fn(msg, &*gpu_error);
}

/// `RecordExactLinearHistogram` as the C callback.
fn record_exact_linear_callback(name: &str, sample: i32, exclusive_max: i32) {
    let (gpu_error, _) = installed_sinks();
    callbacks::record_exact_linear_histogram(&*gpu_error, name, sample, exclusive_max);
}

/// `RecordCustomCountsHistogram` as the C callback.
fn record_custom_counts_callback(
    name: &str,
    sample: i32,
    min: i32,
    exclusive_max: i32,
    buckets: usize,
) {
    let (gpu_error, _) = installed_sinks();
    callbacks::record_custom_counts_histogram(
        &*gpu_error,
        name,
        sample,
        min,
        exclusive_max,
        buckets,
    );
}

/// `RecordMediumTimesHistogram` as the C callback.
fn record_medium_times_callback(name: &str, milliseconds: i64) {
    let (gpu_error, _) = installed_sinks();
    callbacks::record_medium_times_histogram(&*gpu_error, name, milliseconds);
}

/// `ChromeMLMetricsFns` that `ChromeML::create` installs.
static METRICS_FNS: ChromeMLMetricsFns = ChromeMLMetricsFns {
    record_exact_linear_histogram: record_exact_linear_callback,
    record_custom_counts_histogram: record_custom_counts_callback,
    record_medium_times_histogram: record_medium_times_callback,
};

/// `ConstraintDelete` as the C callback.
fn constraint_delete_callback(constraint: ChromeMLConstraint) {
    let (_, llguidance) = installed_sinks();
    callbacks::constraint_delete(&*llguidance, constraint);
}

/// `ConstraintComputeMask` as the C callback.
fn constraint_compute_mask_callback(
    constraint: ChromeMLConstraint,
    mask: &mut ChromeMLConstraintMask,
) -> bool {
    let (_, llguidance) = installed_sinks();
    callbacks::constraint_compute_mask(&*llguidance, constraint, mask)
}

/// `ConstraintCommitToken` as the C callback.
fn constraint_commit_token_callback(constraint: ChromeMLConstraint, token: u32) -> bool {
    let (_, llguidance) = installed_sinks();
    callbacks::constraint_commit_token(&*llguidance, constraint, token)
}

/// `ConstraintIsStopped` as the C callback.
fn constraint_is_stopped_callback(constraint: ChromeMLConstraint) -> bool {
    let (_, llguidance) = installed_sinks();
    callbacks::constraint_is_stopped(&*llguidance, constraint)
}

/// `ConstraintGetError` as the C callback.
fn constraint_get_error_callback(constraint: ChromeMLConstraint) -> Option<String> {
    let (_, llguidance) = installed_sinks();
    callbacks::constraint_get_error(&*llguidance, constraint)
}

/// `ConstraintClone` as the C callback.
fn constraint_clone_callback(constraint: ChromeMLConstraint) -> ChromeMLConstraint {
    let (_, llguidance) = installed_sinks();
    callbacks::constraint_clone(&*llguidance, constraint)
}

/// `GetConstraintFns()`: the table of the `Constraint*` functions. The table is
/// never null. The C++ build flag `ENABLE_ON_DEVICE_CONSTRAINTS` is set by
/// `enable_constraints` in `services/on_device_model/ml/BUILD.gn`, which
/// `services/on_device_model/on_device_model.gni` sets to
/// `use_on_device_model_service`. This port takes the flag as set, which holds
/// in builds that have the service.
pub fn get_constraint_fns() -> &'static ChromeMLConstraintFns {
    static CONSTRAINT_FNS: ChromeMLConstraintFns = ChromeMLConstraintFns {
        delete: constraint_delete_callback,
        compute_mask: constraint_compute_mask_callback,
        commit_token: constraint_commit_token_callback,
        is_stopped: constraint_is_stopped_callback,
        get_error: constraint_get_error_callback,
        clone: constraint_clone_callback,
    };
    &CONSTRAINT_FNS
}

/// What `ChromeML::create` and `ChromeML::get` take from the process: the
/// library loader, Dawn, the GPU information, the two sinks, and the inputs of
/// `ChromeMLHolder::Create`.
pub struct ChromeMlEnvironment<'a> {
    /// `base::LoadNativeLibrary`.
    pub loader: &'a dyn NativeLibraryLoader,
    /// The Dawn proc table calls.
    pub dawn: &'a dyn DawnProcs,
    /// `gpu::CollectBasicGraphicsInfo`.
    pub gpu_info: &'a dyn GpuInfoCollector,
    /// The sink of `FatalGpuErrorFn` and of the histogram callbacks.
    pub gpu_error_sink: Arc<dyn GpuErrorSink + Send + Sync>,
    /// The llguidance library, for the `Constraint*` callbacks.
    pub llguidance: Arc<dyn LlguidanceApi + Send + Sync>,
    /// `DIR_MODULE`.
    pub module_dir: &'a Path,
    /// The process feature list.
    pub features: &'a FeatureList,
    /// Whether this is a test build, for the library name override.
    pub is_test_build: bool,
}

thread_local! {
    /// The static of `ChromeML::Get`. It is per thread, since the holder owns a
    /// library that is not `Send`. It lives until the thread ends, as the C++
    /// `base::NoDestructor` does.
    static CHROME_ML: OnceCell<Option<&'static ChromeML>> = const { OnceCell::new() };
}

impl ChromeML {
    /// `ChromeML::Get()`: the library with the default name, created on first
    /// use. `None` if it cannot be created, and that result is kept.
    pub fn get(env: &ChromeMlEnvironment<'_>) -> Option<&'static ChromeML> {
        CHROME_ML.with(|cell| {
            *cell
                .get_or_init(|| ChromeML::create(env, None).map(|chrome_ml| &*Box::leak(chrome_ml)))
        })
    }

    /// `ChromeML::CreateForTesting(const std::optional<std::string>&)`.
    pub fn create_for_testing(
        env: &ChromeMlEnvironment<'_>,
        library_name: Option<&str>,
    ) -> Option<Box<ChromeML>> {
        ChromeML::create(env, library_name)
    }

    /// `ChromeML::Create(library_name)`: loads the library, initializes Dawn,
    /// and installs the callbacks. Returns `None` if the library cannot be
    /// loaded, or if the Dawn proc tables cannot be initialized.
    ///
    /// The GPU crash keys of `gpu::SetKeysForCrashLogging` are set through
    /// [`callbacks::CrashLog::set_keys_for_gpu_info`].
    pub fn create(
        env: &ChromeMlEnvironment<'_>,
        library_name: Option<&str>,
    ) -> Option<Box<ChromeML>> {
        // Log GPU info for crash reports.
        let gpu_info = env.gpu_info.collect_basic_graphics_info();
        env.gpu_error_sink.set_keys_for_gpu_info(&*gpu_info);

        let holder = ChromeMLHolder::create(
            env.loader,
            env.module_dir,
            library_name,
            env.is_test_build,
            env.features,
        )?;
        let chrome_ml = Box::new(ChromeML::from_holder(holder));

        let procs = env.dawn.get_procs();
        env.dawn.set_procs(&procs);
        if !chrome_ml.try_init_dawn_procs(&procs) {
            callbacks::fatal_gpu_error_fn(
                "Failed to initialize Dawn's proc tables.",
                &*env.gpu_error_sink,
            );
            return None;
        }

        install_sinks(env.gpu_error_sink.clone(), env.llguidance.clone());
        chrome_ml.set_fatal_error_fn(gpu_error_callback);
        chrome_ml.set_metrics_fns(Some(&METRICS_FNS));
        chrome_ml.set_constraint_fns(Some(get_constraint_fns()));
        chrome_ml.set_fatal_error_non_gpu_fn(fatal_error_fn);
        Some(chrome_ml)
    }
}

/// `FatalErrorFn`: the non-GPU fatal error callback of the library.
///
/// The crash key `ChromeML.error_msg` is set when the sinks are installed. A
/// call before that only panics.
pub fn fatal_error_fn(msg: &str) {
    // The C++ `NOTREACHED() << "ChromeML Error: " << msg`.
    if let Some(sink) = installed_gpu_error_sink() {
        let mut keys = callbacks::ScopedCrashKeys::new(&*sink);
        keys.set("ChromeML", "error_msg", msg.as_bytes());
        panic!("ChromeML Error: {msg}");
    }
    panic!("ChromeML Error: {msg}");
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use chromium_base::time::TimeDelta;

    use super::*;

    /// Held by each test that uses the installed sinks, which are shared by the
    /// whole process.
    static SINKS_IN_USE: Mutex<()> = Mutex::new(());

    fn lock_sinks() -> std::sync::MutexGuard<'static, ()> {
        SINKS_IN_USE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    #[test]
    #[should_panic(expected = "ChromeML Error: boom")]
    fn fatal_error_fn_panics_with_message() {
        let _lock = lock_sinks();
        fatal_error_fn("boom");
    }

    /// Records the calls to the sinks, in order.
    #[derive(Default)]
    struct RecordingSink {
        calls: Mutex<Vec<String>>,
    }

    impl RecordingSink {
        fn calls(&self) -> Vec<String> {
            self.calls
                .lock()
                .map(|calls| calls.clone())
                .unwrap_or_default()
        }

        fn push(&self, call: String) {
            if let Ok(mut calls) = self.calls.lock() {
                calls.push(call);
            }
        }
    }

    impl callbacks::UmaSink for RecordingSink {
        fn exact_linear(&self, name: &str, sample: i32, exclusive_max: i32) {
            self.push(format!("exact {name} {sample} {exclusive_max}"));
        }
        fn custom_counts(
            &self,
            name: &str,
            sample: i32,
            min: i32,
            exclusive_max: i32,
            buckets: usize,
        ) {
            self.push(format!(
                "custom {name} {sample} {min} {exclusive_max} {buckets}"
            ));
        }
        fn medium_times(&self, name: &str, elapsed: TimeDelta) {
            self.push(format!("medium {name} {}", elapsed.in_millis()));
        }
        fn enumeration(&self, name: &str, value: i32) {
            self.push(format!("enum {name} {value}"));
        }
    }

    impl callbacks::CrashLog for RecordingSink {
        fn set_crash_key(&self, product: &str, key: &str, value: &[u8]) {
            self.push(format!("set {product} {key} {}", value.len()));
        }
        fn clear_crash_key(&self, product: &str, key: &str) {
            self.push(format!("clear {product} {key}"));
        }
        fn log_error(&self, message: &str) {
            self.push(format!("log {message}"));
        }
        fn set_keys_for_gpu_info(&self, _gpu_info: &dyn crate::gpu_blocklist::GpuInfo) {
            self.push("gpu keys".to_string());
        }
    }

    impl callbacks::GpuErrorSink for RecordingSink {
        fn dump_without_crashing(&self) {
            self.push("dump".to_string());
        }
        fn terminate_current_process_immediately(&self, exit_code: i32) {
            self.push(format!("terminate {exit_code}"));
        }
    }

    /// Records the calls to llguidance, and answers them.
    #[derive(Default)]
    struct FakeLlguidance {
        calls: Mutex<Vec<String>>,
    }

    impl FakeLlguidance {
        fn push(&self, call: String) {
            if let Ok(mut calls) = self.calls.lock() {
                calls.push(call);
            }
        }

        fn calls(&self) -> Vec<String> {
            self.calls
                .lock()
                .map(|calls| calls.clone())
                .unwrap_or_default()
        }
    }

    impl LlguidanceApi for FakeLlguidance {
        fn free_constraint(&self, constraint: ChromeMLConstraint) {
            self.push(format!("free {constraint}"));
        }
        fn compute_mask(&self, constraint: ChromeMLConstraint) -> Option<ChromeMLConstraintMask> {
            self.push(format!("mask {constraint}"));
            Some(ChromeMLConstraintMask {
                sample_mask: vec![1, 2],
                is_stop: true,
            })
        }
        fn commit_token(&self, constraint: ChromeMLConstraint, token: u32) -> i32 {
            self.push(format!("commit {constraint} {token}"));
            0
        }
        fn is_stopped(&self, constraint: ChromeMLConstraint) -> bool {
            self.push(format!("stopped {constraint}"));
            true
        }
        fn get_error(&self, constraint: ChromeMLConstraint) -> Option<String> {
            self.push(format!("error {constraint}"));
            None
        }
        fn clone_constraint(&self, constraint: ChromeMLConstraint) -> ChromeMLConstraint {
            self.push(format!("clone {constraint}"));
            constraint + 1
        }
    }

    /// A loader that never finds a library.
    struct MissingLoader;

    impl NativeLibraryLoader for MissingLoader {
        fn load(
            &self,
            _path: &Path,
        ) -> Option<Box<dyn services_device_s2::chrome_ml_holder::NativeLibrary>> {
            None
        }
    }

    /// The Dawn calls of a test, which do nothing.
    struct NoDawn;

    impl DawnProcs for NoDawn {
        fn get_procs(&self) -> DawnProcTable {
            0
        }
        fn set_procs(&self, _procs: &DawnProcTable) {}
    }

    /// The GPU information of a test: one GPU with no name, and no
    /// high-performance GPU.
    #[derive(Default)]
    struct NoGpuInfo {
        device: crate::gpu_blocklist::GpuDevice,
    }

    impl crate::gpu_blocklist::GpuInfo for NoGpuInfo {
        fn gpu_by_high_performance(&self) -> Option<&crate::gpu_blocklist::GpuDevice> {
            None
        }

        fn active_gpu(&self) -> &crate::gpu_blocklist::GpuDevice {
            &self.device
        }
    }

    struct NoGpu;

    impl GpuInfoCollector for NoGpu {
        fn collect_basic_graphics_info(&self) -> Box<dyn crate::gpu_blocklist::GpuInfo> {
            Box::new(NoGpuInfo::default())
        }
    }

    #[test]
    fn create_returns_none_when_the_library_is_missing() {
        let _lock = lock_sinks();
        let features = FeatureList::default();
        let sink = Arc::new(RecordingSink::default());
        let env = ChromeMlEnvironment {
            loader: &MissingLoader,
            dawn: &NoDawn,
            gpu_info: &NoGpu,
            gpu_error_sink: sink.clone(),
            llguidance: Arc::new(FakeLlguidance::default()),
            module_dir: Path::new("/nonexistent"),
            features: &features,
            is_test_build: true,
        };
        assert!(ChromeML::create(&env, None).is_none());
        assert!(ChromeML::create_for_testing(&env, Some("missing")).is_none());
        assert!(ChromeML::get(&env).is_none());
        // Each `create` first sets the GPU crash keys, as the C++ does before
        // it loads the library, and then fails without any other call.
        assert_eq!(sink.calls(), vec!["gpu keys".to_string(); 3]);
    }

    #[test]
    fn constraint_table_and_metrics_reach_the_installed_sinks() {
        let _lock = lock_sinks();
        let sink = Arc::new(RecordingSink::default());
        let llguidance = Arc::new(FakeLlguidance::default());
        install_sinks(sink.clone(), llguidance.clone());

        let table = get_constraint_fns();
        (table.delete)(7);
        let mut mask = ChromeMLConstraintMask::default();
        assert!((table.compute_mask)(7, &mut mask));
        assert_eq!(mask.sample_mask, vec![1, 2]);
        assert!(mask.is_stop);
        assert!((table.commit_token)(7, 3));
        assert!((table.is_stopped)(7));
        assert_eq!((table.get_error)(7), None);
        assert_eq!((table.clone)(7), 8);
        assert_eq!(
            llguidance.calls(),
            vec![
                "free 7",
                "mask 7",
                "commit 7 3",
                "stopped 7",
                "error 7",
                "clone 7",
            ]
        );

        (METRICS_FNS.record_exact_linear_histogram)("A", 2, 5);
        (METRICS_FNS.record_custom_counts_histogram)("B", 1, 0, 10, 4);
        (METRICS_FNS.record_medium_times_histogram)("C", 250);
        assert_eq!(
            sink.calls(),
            vec!["exact A 2 5", "custom B 1 0 10 4", "medium C 250"]
        );
    }

    /// A table with the required functions and none of the optional ones, as
    /// a library without them has. The required functions panic when called,
    /// since the tests with this table call only the optional wrappers.
    fn api_without_optional_functions() -> ChromeMLAPI {
        ChromeMLAPI {
            init_dawn_procs: |_| panic!("not called"),
            try_init_dawn_procs: |_| panic!("not called"),
            set_metrics_fns: None,
            set_fatal_error_fn: None,
            destroy_model: |_| panic!("not called"),
            get_estimated_performance: |_| panic!("not called"),
            query_gpu_adapter: |_, _| panic!("not called"),
            get_capabilities: None,
            set_fatal_error_non_gpu_fn: None,
            session_create_model: |_, _, _| panic!("not called"),
            session_append: |_, _, _| panic!("not called"),
            session_generate: |_, _, _| panic!("not called"),
            session_execute_model: |_, _, _, _| panic!("not called"),
            session_size_in_tokens: |_, _, _| panic!("not called"),
            session_size_in_tokens_input_piece: |_, _, _, _| panic!("not called"),
            session_score: |_, _, _| panic!("not called"),
            session_get_probabilities_blocking: |_, _, _| panic!("not called"),
            create_session: |_, _| panic!("not called"),
            clone_session: |_| panic!("not called"),
            destroy_session: |_| panic!("not called"),
            create_cancel: || panic!("not called"),
            destroy_cancel: |_| panic!("not called"),
            cancel_execute_model: |_| panic!("not called"),
            set_constraint_fns: None,
            get_tokenizer_params: |_, _, _, _| panic!("not called"),
            get_tokenizer_params_v2: |_, _, _| panic!("not called"),
            get_tokenizer_params_v3: |_, _, _| panic!("not called"),
            create_gpu_delegate: None,
            create_gpu_delegate_with_precision: None,
            destroy_gpu_delegate: None,
            asr_api: ChromeMLASRAPI {
                create_stream: |_, _| panic!("not called"),
                add_audio_chunk: |_, _| panic!("not called"),
                destroy_stream: |_| panic!("not called"),
                end_stream: None,
            },
        }
    }

    /// `HasCreateGpuDelegate`, `CreateGpuDelegate` and the other checks of
    /// `chrome_ml.h` for a library without the optional functions: the checks
    /// say no, the calls return nothing, and nothing panics.
    #[test]
    fn missing_optional_functions_are_reported_as_missing() {
        let api = api_without_optional_functions();
        let chrome_ml = ChromeML::from_api(&api);
        assert!(!chrome_ml.has_holder());
        assert!(!chrome_ml.has_create_gpu_delegate());
        assert!(!chrome_ml.has_destroy_gpu_delegate());
        assert_eq!(chrome_ml.create_gpu_delegate(), None);
        assert_eq!(
            chrome_ml.create_gpu_delegate_with_precision(GpuDelegatePrecision::Fp16),
            None
        );
        chrome_ml.destroy_gpu_delegate(7);
        let mut capabilities = ChromeMLCapabilities::default();
        assert!(!chrome_ml.get_capabilities(3, &mut capabilities));
        chrome_ml.set_metrics_fns(None);
        chrome_ml.set_fatal_error_fn(fatal_error_fn);
        chrome_ml.set_fatal_error_non_gpu_fn(fatal_error_fn);
        chrome_ml.set_constraint_fns(None);
        chrome_ml.asr_end_stream(5);
    }

    /// The same checks for a library that has the optional functions.
    #[test]
    fn present_optional_functions_are_called() {
        let mut api = api_without_optional_functions();
        api.create_gpu_delegate = Some(|| Some(7));
        api.create_gpu_delegate_with_precision = Some(|precision| match precision {
            GpuDelegatePrecision::Fp16 => Some(16),
            GpuDelegatePrecision::Fp32 => Some(32),
        });
        api.destroy_gpu_delegate = Some(|delegate| assert_eq!(delegate, 7));
        api.get_capabilities = Some(|file, _| file == 3);
        api.asr_api.end_stream = Some(|stream| assert_eq!(stream, 5));
        let chrome_ml = ChromeML::from_api(&api);
        assert!(chrome_ml.has_create_gpu_delegate());
        assert!(chrome_ml.has_destroy_gpu_delegate());
        assert_eq!(chrome_ml.create_gpu_delegate(), Some(7));
        assert_eq!(
            chrome_ml.create_gpu_delegate_with_precision(GpuDelegatePrecision::Fp32),
            Some(32)
        );
        chrome_ml.destroy_gpu_delegate(7);
        let mut capabilities = ChromeMLCapabilities::default();
        assert!(chrome_ml.get_capabilities(3, &mut capabilities));
        assert!(!chrome_ml.get_capabilities(4, &mut capabilities));
        chrome_ml.asr_end_stream(5);
    }
}
