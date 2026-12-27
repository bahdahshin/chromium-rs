// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/on_device_model/ml/chrome_ml.h` and `chrome_ml.cc`.
//!
//! `ChromeML` is a wrapper over the function table of the ChromeML library
//! (`ChromeMLAPI`, in `services-device-s1`). Each method forwards to one entry
//! of the table, as the C++ does.
//!
//! The C++ loads the library (`ChromeML::Get`, `ChromeML::Create` and
//! `CreateForTesting(library_name)`), initializes Dawn and collects the GPU
//! information. Those need the native library and the Dawn and GPU code, which
//! no crate has, so they are not ported here. The Linux `llguidance` functions
//! that back the `Constraint*` functions are also not ported.

use services_device_s1::chrome_ml_api::{
    ChromeMLAPI, ChromeMLASRAPI, ChromeMLASRStreamOptions, ChromeMLAdaptationDescriptor,
    ChromeMLAppendOptions, ChromeMLCancel, ChromeMLCapabilities, ChromeMLConstraintFns,
    ChromeMLExecuteOptions, ChromeMLFatalErrorFn, ChromeMLGenerateOptions,
    ChromeMLGetProbabilitiesBlockingFn, ChromeMLGetTokenizerParamsV3Fn, ChromeMLMetricsFns,
    ChromeMLModel, ChromeMLModelDescriptor, ChromeMLPerformanceInfo, ChromeMLScheduleFn,
    ChromeMLScoreFn, ChromeMLSession, ChromeMLSizeInTokensFn, DawnProcTable, GpuDelegatePrecision,
    PlatformFile, TfLiteDelegate, WGPUAdapter,
};
use services_device_s1::chrome_ml_types::InputPiece;
use services_device_s2::chrome_ml_holder::ChromeMLHolder;
use services_on_device_model_s1::chrome_ml_audio_buffer::AudioBuffer;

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

    /// `SetMetricsFns(fns)`. The table has no null entries, so it is always
    /// called. The C++ checks that the library exports the function.
    pub fn set_metrics_fns(&self, fns: Option<&ChromeMLMetricsFns>) {
        (self.api.set_metrics_fns)(fns);
    }

    /// `SetFatalErrorFn(error_fn)`.
    pub fn set_fatal_error_fn(&self, error_fn: ChromeMLFatalErrorFn) {
        (self.api.set_fatal_error_fn)(error_fn);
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
        (self.api.get_capabilities)(file, capabilities)
    }

    /// `SetFatalErrorNonGpuFn(error_fn)`.
    pub fn set_fatal_error_non_gpu_fn(&self, error_fn: ChromeMLFatalErrorFn) {
        (self.api.set_fatal_error_non_gpu_fn)(error_fn);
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
        (self.api.set_constraint_fns)(fns);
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

    /// `HasCreateGpuDelegate()`. The C++ returns `false` when the library does
    /// not export the entry. The table of this port has no null entries, so
    /// the answer is `true` for any table.
    pub fn has_create_gpu_delegate(&self) -> bool {
        true
    }

    /// `HasDestroyGpuDelegate()`. See [`Self::has_create_gpu_delegate`].
    pub fn has_destroy_gpu_delegate(&self) -> bool {
        true
    }

    /// `CreateGpuDelegate()`.
    pub fn create_gpu_delegate(&self) -> Option<TfLiteDelegate> {
        (self.api.create_gpu_delegate)()
    }

    /// `CreateGpuDelegateWithPrecision(precision)`.
    pub fn create_gpu_delegate_with_precision(
        &self,
        precision: GpuDelegatePrecision,
    ) -> Option<TfLiteDelegate> {
        (self.api.create_gpu_delegate_with_precision)(precision)
    }

    /// `DestroyGpuDelegate(delegate)`.
    pub fn destroy_gpu_delegate(&self, delegate: TfLiteDelegate) {
        (self.api.destroy_gpu_delegate)(delegate);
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
        (self.asr_api().end_stream)(stream);
    }

    fn asr_api(&self) -> &ChromeMLASRAPI {
        &self.api.asr_api
    }
}

/// `ChromeML::Get`, `ChromeML::Create` and `ChromeML::CreateForTesting(const
/// std::optional<std::string>&)` are not ported. They load the native library
/// (`ChromeMLHolder::Create`), call `dawnProcSetProcs` and the GPU information
/// collection, and set the crash keys. None of that is in any crate.
///
/// `FatalGpuErrorFn` and the metrics callbacks `RecordExactLinearHistogram`,
/// `RecordCustomCountsHistogram` and `RecordMediumTimesHistogram` record to the
/// process-wide UMA metrics. No crate has such a sink, and the callbacks are
/// plain function pointers with no context, so they are not ported.
///
/// The `Constraint*` functions and `GetConstraintFns` call the `llg_*` library
/// of llguidance, which is not in any crate.
pub fn fatal_error_fn(msg: &str) {
    // The C++ `NOTREACHED() << "ChromeML Error: " << msg`. The crash key
    // `ChromeML.error_msg` that it sets is not set here.
    panic!("ChromeML Error: {msg}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[should_panic(expected = "ChromeML Error: boom")]
    fn fatal_error_fn_panics_with_message() {
        fatal_error_fn("boom");
    }
}
