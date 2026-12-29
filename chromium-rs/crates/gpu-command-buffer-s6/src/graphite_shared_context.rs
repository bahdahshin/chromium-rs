// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A wrapper around a Graphite context that decides when to submit work.
//! Ports `gpu/command_buffer/service/graphite_shared_context.{h,cc}`.
//!
//! The Skia calls are not in this tree. [`GraphiteContext`] stands for the parts
//! of `skgpu::graphite::Context` that the wrapper uses, and the caller supplies
//! the implementation.
//!
//! Every method of [`GraphiteContext`] takes `&self`, as the C++ context is
//! thread safe on its own. The wrapper keeps its own state in `Cell`s and
//! `RefCell`s, and never holds a borrow while it calls the context or a
//! callback, so a callback may call the wrapper again.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use gpu_command_buffer_s1::constants::error::ContextLostReason;
use gpu_command_buffer_s3::shm_count::GpuProcessShmCount;
use third_party_api::skia::{ColorSpace, IRect};
use ui_gfx_codec_s1::skia::{SkISize, SkImageInfo};
use ui_gfx_s3::color_space::SkYUVColorSpace;

/// `skgpu::CallbackResult`: whether the GPU work that a callback waits for
/// finished.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallbackResult {
    Success,
    Failed,
}

/// `skgpu::graphite::SyncToCpu`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SyncToCpu {
    #[default]
    No,
    Yes,
}

/// `skgpu::graphite::InsertStatus`: the kinds of result of `insertRecording`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InsertStatusKind {
    Success,
    InvalidRecording,
    PromiseImageInstantiationFailed,
    AddCommandsFailed,
    AsyncShaderCompilesFailed,
    OutOfOrderRecording,
}

/// `skgpu::graphite::InsertStatus`, with the message that Skia attaches and the
/// number of commands that are pending after a successful insert.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InsertStatus {
    pub kind: InsertStatusKind,
    pub message: String,
    pub num_pending_commands: i32,
}

impl InsertStatus {
    /// `InsertStatus(kind)`: no message and no pending commands.
    pub fn new(kind: InsertStatusKind) -> Self {
        Self {
            kind,
            message: String::new(),
            num_pending_commands: 0,
        }
    }

    /// `InsertStatus(kind, message)`.
    pub fn with_message(kind: InsertStatusKind, message: &str) -> Self {
        Self {
            kind,
            message: message.to_string(),
            num_pending_commands: 0,
        }
    }

    /// `InsertStatus::numPendingCommands()`.
    pub fn num_pending_commands(&self) -> i32 {
        self.num_pending_commands
    }

    /// `InsertStatus::message()`.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// Whether the insert succeeded, as `operator bool` of the C++ value.
    pub fn is_success(&self) -> bool {
        self.kind == InsertStatusKind::Success
    }
}

/// `isValid()` of a Skia object that can be empty.
pub trait Validity {
    fn is_valid(&self) -> bool;
}

/// A semaphore that Graphite waits on or signals (`BackendSemaphore`).
pub trait BackendSemaphore: Clone + Validity {}

/// `skgpu::graphite::Recorder`, as used here: it makes recordings.
pub trait GraphiteRecorder {
    type Recording;

    /// `snap()`: returns the commands recorded so far as a recording, or `None`.
    fn snap(&mut self) -> Option<Self::Recording>;
}

/// Callback that is run once submitted GPU work has finished. In C++ it is a
/// function pointer with a context, which here is the captured state.
pub type FinishedProc = Box<dyn FnOnce(CallbackResult)>;

/// `skgpu::graphite::RecorderOptions`. `None` keeps Skia's default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RecorderOptions {
    pub gpu_budget_in_bytes: Option<usize>,
    pub require_ordered_recordings: Option<bool>,
}

/// `skgpu::graphite::SubmitInfo`.
#[derive(Default)]
pub struct SubmitInfo {
    pub sync: SyncToCpu,
    pub finished_proc: Option<FinishedProc>,
}

impl SubmitInfo {
    /// `SubmitInfo(SyncToCpu)`: no finished proc.
    pub fn sync(sync: SyncToCpu) -> Self {
        Self {
            sync,
            finished_proc: None,
        }
    }
}

/// `skgpu::graphite::InsertRecordingInfo` as the caller fills it in: the
/// recording to insert and the callback to run when it finishes.
pub struct InsertRecordingInfo<'a, C: GraphiteContext> {
    pub recording: &'a C::Recording,
    pub finished_proc: Option<FinishedProc>,
}

/// `skgpu::graphite::InsertRecordingInfo` as the wrapper passes it to Skia. The
/// wrapper adds the pending semaphores and the simulated status.
pub struct InsertRecordingRequest<'a, C: GraphiteContext> {
    pub recording: &'a C::Recording,
    pub wait_semaphores: &'a [C::BackendSemaphore],
    pub signal_semaphores: &'a [C::BackendSemaphore],
    pub finished_proc: Option<FinishedProc>,
    /// When set, Skia returns this status instead of inserting the recording.
    pub simulated_status: Option<InsertStatus>,
}

/// `SkImage::RescaleGamma`. The values that Chromium uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RescaleGamma {
    Linear,
    Src,
}

/// `SkImage::RescaleMode`. The values that Chromium uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RescaleMode {
    Nearest,
    Linear,
}

/// The source of an asynchronous read: an `SkImage` or an `SkSurface`.
pub enum ReadSource<'a, C: GraphiteContext> {
    Image(&'a C::Image),
    Surface(&'a C::Surface),
}

/// The output of an asynchronous read. There are three overloads of
/// `asyncRescaleAndReadPixels` in C++, with these arguments.
pub enum ReadRequest {
    /// `asyncRescaleAndReadPixels`: RGB pixels in `dst_info`.
    Rgb {
        dst_info: SkImageInfo,
        src_rect: IRect,
        rescale_gamma: RescaleGamma,
        rescale_mode: RescaleMode,
    },
    /// `asyncRescaleAndReadPixelsYUV420`.
    Yuv420 {
        yuv_color_space: SkYUVColorSpace,
        dst_color_space: Option<ColorSpace>,
        src_rect: IRect,
        dst_size: SkISize,
        rescale_gamma: RescaleGamma,
        rescale_mode: RescaleMode,
    },
    /// `asyncRescaleAndReadPixelsYUVA420`.
    Yuva420 {
        yuv_color_space: SkYUVColorSpace,
        dst_color_space: Option<ColorSpace>,
        src_rect: IRect,
        dst_size: SkISize,
        rescale_gamma: RescaleGamma,
        rescale_mode: RescaleMode,
    },
}

/// `SkImageReadPixelsCallback`, without the context pointer, which the closure
/// holds. `None` is the result when the read failed.
pub type ReadPixelsCallback<R> = Box<dyn FnOnce(Option<R>)>;

/// The parts of `skgpu::graphite::Context` that [`GraphiteSharedContext`] uses.
pub trait GraphiteContext: Sized {
    /// `skgpu::graphite::Recorder`, as the context makes it.
    type Recorder: GraphiteRecorder<Recording = Self::Recording>;
    /// `skgpu::graphite::Recording`.
    type Recording;
    /// `skgpu::graphite::PrecompileContext`.
    type PrecompileContext;
    /// `skgpu::graphite::BackendSemaphore`.
    type BackendSemaphore: BackendSemaphore;
    /// `skgpu::graphite::BackendTexture`.
    type BackendTexture: Validity;
    /// `skgpu::MutableTextureState`.
    type MutableTextureState: Validity;
    /// `skgpu::BackendApi`.
    type BackendApi;
    /// `skgpu::GpuStatsFlags`.
    type GpuStatsFlags;
    /// `SkImage`, as a source of a read.
    type Image;
    /// `SkSurface`, as a source of a read.
    type Surface;
    /// `SkSurface::AsyncReadResult`.
    type AsyncReadResult: 'static;
    /// `SkTraceMemoryDump`.
    type TraceMemoryDump;

    /// `backend()`.
    fn backend(&self) -> Self::BackendApi;
    /// `makeRecorder(options)`.
    fn make_recorder(&self, options: RecorderOptions) -> Option<Self::Recorder>;
    /// `makePrecompileContext()`.
    fn make_precompile_context(&self) -> Option<Self::PrecompileContext>;
    /// `insertRecording(info)`.
    fn insert_recording(&self, request: InsertRecordingRequest<'_, Self>) -> InsertStatus;
    /// `submit(info)`. Returns false if the submit failed.
    fn submit(&self, submit_info: SubmitInfo) -> bool;
    /// `hasPendingGPUWork()`.
    fn has_pending_gpu_work(&self) -> bool;
    /// `hasUnfinishedGpuWork()`.
    fn has_unfinished_gpu_work(&self) -> bool;
    /// `asyncRescaleAndReadPixels*`. The callback runs once the read has
    /// finished, which needs a submit.
    fn async_rescale_and_read_pixels(
        &self,
        src: ReadSource<'_, Self>,
        request: ReadRequest,
        callback: ReadPixelsCallback<Self::AsyncReadResult>,
    );
    /// `checkAsyncWorkCompletion()`.
    fn check_async_work_completion(&self);
    /// `deleteBackendTexture(texture)`.
    fn delete_backend_texture(&self, texture: &Self::BackendTexture);
    /// `setMutableState(texture, state)`.
    fn set_mutable_state(
        &self,
        texture: &Self::BackendTexture,
        state: &Self::MutableTextureState,
    ) -> bool;
    /// `freeGpuResources()`.
    fn free_gpu_resources(&self);
    /// `performDeferredCleanup(msNotUsed)`.
    fn perform_deferred_cleanup(&self, ms_not_used: std::time::Duration);
    /// `currentBudgetedBytes()`.
    fn current_budgeted_bytes(&self) -> usize;
    /// `currentPurgeableBytes()`.
    fn current_purgeable_bytes(&self) -> usize;
    /// `maxBudgetedBytes()`.
    fn max_budgeted_bytes(&self) -> usize;
    /// `setMaxBudgetedBytes(bytes)`.
    fn set_max_budgeted_bytes(&self, bytes: usize);
    /// `dumpMemoryStatistics(traceMemoryDump)`.
    fn dump_memory_statistics(&self, trace_memory_dump: &mut Self::TraceMemoryDump);
    /// `isDeviceLost()`.
    fn is_device_lost(&self) -> bool;
    /// `maxTextureSize()`.
    fn max_texture_size(&self) -> i32;
    /// `supportsProtectedContent()`.
    fn supports_protected_content(&self) -> bool;
    /// `supportedGpuStats()`.
    fn supported_gpu_stats(&self) -> Self::GpuStatsFlags;
}

/// `gpu::GpuProcessShmCount` as the wrapper uses it: a counter that is
/// incremented while shader compiles are being recovered from.
pub trait ShaderCacheCount {
    fn increment(&self);
    fn decrement(&self);
}

impl ShaderCacheCount for GpuProcessShmCount {
    fn increment(&self) {
        GpuProcessShmCount::increment(self);
    }

    fn decrement(&self) {
        GpuProcessShmCount::decrement(self);
    }
}

/// `GraphiteSharedContext::Delegate`: the GPU process, which the wrapper
/// informs.
pub trait Delegate {
    /// `FlushBackend()`.
    fn flush_backend(&self);
    /// `MarkContextLost(reason)`.
    fn mark_context_lost(&self, reason: ContextLostReason);
    /// `IsContextLost()`.
    fn is_context_lost(&self) -> bool;
    /// `ReportProgress()`: tells the GPU watchdog that the GPU thread is making
    /// progress.
    fn report_progress(&self);
    /// `CreateSubmitCleanupCallback()`. Returns a closure to run once all the
    /// GPU work submitted has finished, or `None` when there is nothing to clean
    /// up. If a submit fails the closure is never run.
    fn create_submit_cleanup_callback(&self) -> Option<Box<dyn FnOnce()>> {
        None
    }
}

/// `GraphiteSharedContext::Options`: the settings of the submit policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// Whether the context is used from more than one thread. The port has one
    /// thread, so this only sets what [`GraphiteSharedContext::is_thread_safe`]
    /// returns.
    pub is_thread_safe: bool,
    /// `insertRecording()` submits once this many recordings are pending.
    pub max_pending_recordings: usize,
    /// `insertRecording()` submits once this many commands are pending.
    pub max_pending_commands: i32,
    /// `insertRecording()` submits once this much time has passed since the
    /// last submit.
    pub max_time_between_submits: TimeDelta,
}

/// The things that the wrapper uses from the process, passed in.
pub struct Environment {
    /// `base::TimeTicks::Now()`.
    pub clock: Rc<dyn Clock>,
    /// The histograms the wrapper records.
    pub histograms: Histograms,
    /// `base::ShouldRecordSubsampledMetric(0.01)`.
    pub should_record_subsampled: Box<dyn Fn() -> bool>,
    /// The counter for the shader cache, if there is one.
    pub use_shader_cache_shm_count: Option<Rc<dyn ShaderCacheCount>>,
    /// The delegate, if there is one.
    pub delegate: Option<Rc<dyn Delegate>>,
}

/// `GraphiteSharedContext::InsertRecordingStatusUma`: the values of the
/// `GraphiteInsertRecordingStatus` histogram. Values should not be reordered,
/// only appended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InsertRecordingStatusUma {
    Success = 0,
    InvalidRecording = 1,
    PromiseImageInstantiationFailed = 2,
    AddCommandsFailed = 3,
    AsyncShaderCompilesFailed = 4,
    OutOfOrderRecording = 5,
}

const INSERT_RECORDING_STATUS_HISTOGRAM: &str = "GPU.Graphite.InsertRecordingStatus";
const NUM_PENDING_COMMANDS_HISTOGRAM: &str = "GPU.Graphite.NumPendingCommands";
const MAX_PENDING_COMMANDS_HISTOGRAM: &str = "GPU.Graphite.MaxPendingCommands";
const SUBMIT_DURATION_HISTOGRAM: &str = "GPU.Graphite.SubmitDurationUs";
const SUBMIT_DURATION_BY_COMMANDS_PREFIX: &str = "GPU.Graphite.SubmitDurationUs.PendingCommands.";

fn insert_recording_status_uma(status: &InsertStatus) -> InsertRecordingStatusUma {
    match status.kind {
        InsertStatusKind::Success => InsertRecordingStatusUma::Success,
        InsertStatusKind::InvalidRecording => InsertRecordingStatusUma::InvalidRecording,
        InsertStatusKind::PromiseImageInstantiationFailed => {
            InsertRecordingStatusUma::PromiseImageInstantiationFailed
        }
        InsertStatusKind::AddCommandsFailed => InsertRecordingStatusUma::AddCommandsFailed,
        InsertStatusKind::AsyncShaderCompilesFailed => {
            InsertRecordingStatusUma::AsyncShaderCompilesFailed
        }
        InsertStatusKind::OutOfOrderRecording => InsertRecordingStatusUma::OutOfOrderRecording,
    }
}

/// The suffix of the histogram that counts the submit time by the number of
/// pending commands. The values are in `histograms.xml`: `PendingCommandsRange`.
fn pending_commands_range_suffix(num_pending_commands: i32) -> &'static str {
    if num_pending_commands < 1000 {
        return "Under1K";
    }
    if num_pending_commands < 10000 {
        return "1KTo10K";
    }
    if num_pending_commands < 100000 {
        return "10KTo100K";
    }
    if num_pending_commands < 500000 {
        return "100KTo500K";
    }
    "Over500K"
}

/// `CreateFinishedProcWithCleanup`: runs `finished_proc`, then `cleanup_task`,
/// but runs the cleanup only if the submit succeeded. A submit that failed may
/// have left objects that the next submit still uses.
fn create_finished_proc_with_cleanup(
    finished_proc: Option<FinishedProc>,
    cleanup_task: Box<dyn FnOnce()>,
) -> FinishedProc {
    Box::new(move |result| {
        if let Some(finished_proc) = finished_proc {
            finished_proc(result);
        }
        // If the submit failed, don't run the cleanup: it may delete objects
        // that are used by the next submit.
        if result == CallbackResult::Success {
            cleanup_task();
        }
    })
}

/// `GraphiteSharedContext::AutoReset`-like guard that increments the shader
/// cache count while it lives, as `GpuProcessShmCount::ScopedIncrement`.
struct ScopedShaderCacheIncrement<'a> {
    count: Option<&'a dyn ShaderCacheCount>,
}

impl<'a> ScopedShaderCacheIncrement<'a> {
    fn new(count: Option<&'a dyn ShaderCacheCount>) -> Self {
        if let Some(count) = count {
            count.increment();
        }
        Self { count }
    }
}

impl Drop for ScopedShaderCacheIncrement<'_> {
    fn drop(&mut self) {
        if let Some(count) = self.count {
            count.decrement();
        }
    }
}

/// A thin, thread-safe-by-contract wrapper around a Graphite context. All
/// clients call the wrapper, and the wrapper calls the context.
///
/// The submit policy: `insert_recording` submits once too many recordings or
/// commands are pending, or once too much time has passed since the last
/// submit. `submit` submits, and `submit_and_flush_backend` also flushes the
/// backend through the delegate.
pub struct GraphiteSharedContext<C: GraphiteContext> {
    is_thread_safe: bool,
    graphite_context: C,
    use_shader_cache_shm_count: Option<Rc<dyn ShaderCacheCount>>,
    max_pending_recordings: usize,
    num_pending_recordings: Cell<usize>,
    max_pending_commands: i32,
    /// The number of pending commands in the context, as reported by the last
    /// successful insert since the last submit.
    num_pending_commands: Cell<i32>,
    /// The most pending commands across all non-skipped submits.
    peak_pending_commands: Cell<i32>,
    max_time_between_submits: TimeDelta,
    last_submit_time: Cell<TimeTicks>,
    delegate: Option<Rc<dyn Delegate>>,
    simulated_insert_status: RefCell<InsertStatus>,
    /// Used to produce empty recordings that submit semaphores.
    semaphore_recorder: RefCell<Option<C::Recorder>>,
    pending_wait_semaphores: RefCell<Vec<C::BackendSemaphore>>,
    pending_signal_semaphores: RefCell<Vec<C::BackendSemaphore>>,
    /// Incremented after each context submit.
    submit_generation: Cell<u64>,
    /// If true, the next submit() also flushes the backend.
    force_flush_backend_on_next_submit: Cell<bool>,
    clock: Rc<dyn Clock>,
    histograms: Histograms,
    should_record_subsampled: Box<dyn Fn() -> bool>,
}

impl<C: GraphiteContext> GraphiteSharedContext<C> {
    /// Wraps `graphite_context`.
    pub fn new(graphite_context: C, options: Options, environment: Environment) -> Self {
        let last_submit_time = environment.clock.now_ticks();
        Self {
            is_thread_safe: options.is_thread_safe,
            graphite_context,
            use_shader_cache_shm_count: environment.use_shader_cache_shm_count,
            max_pending_recordings: options.max_pending_recordings,
            num_pending_recordings: Cell::new(0),
            max_pending_commands: options.max_pending_commands,
            num_pending_commands: Cell::new(0),
            peak_pending_commands: Cell::new(0),
            max_time_between_submits: options.max_time_between_submits,
            last_submit_time: Cell::new(last_submit_time),
            delegate: environment.delegate,
            simulated_insert_status: RefCell::new(InsertStatus::new(InsertStatusKind::Success)),
            semaphore_recorder: RefCell::new(None),
            pending_wait_semaphores: RefCell::new(Vec::new()),
            pending_signal_semaphores: RefCell::new(Vec::new()),
            submit_generation: Cell::new(0),
            force_flush_backend_on_next_submit: Cell::new(false),
            clock: environment.clock,
            histograms: environment.histograms,
            should_record_subsampled: environment.should_record_subsampled,
        }
    }

    /// Whether the context is marked as thread safe.
    pub fn is_thread_safe(&self) -> bool {
        self.is_thread_safe
    }

    /// Whether the context is lost, as the delegate says.
    pub fn is_context_lost(&self) -> bool {
        self.delegate
            .as_ref()
            .is_some_and(|delegate| delegate.is_context_lost())
    }

    /// `backend()`.
    pub fn backend(&self) -> C::BackendApi {
        self.graphite_context.backend()
    }

    /// `makeRecorder(options)`.
    pub fn make_recorder(&self, options: RecorderOptions) -> Option<C::Recorder> {
        self.graphite_context.make_recorder(options)
    }

    /// `makePrecompileContext()`.
    pub fn make_precompile_context(&self) -> Option<C::PrecompileContext> {
        self.graphite_context.make_precompile_context()
    }

    /// `set_simulated_insert_status(status)`: overrides the status of every
    /// insert, so that the failure paths can be tested. Real Skia statuses are
    /// not logged or counted while a status is simulated.
    pub fn set_simulated_insert_status(&self, status: InsertStatus) {
        *self.simulated_insert_status.borrow_mut() = status;
    }

    /// `AddPendingWaitSemaphore(semaphore)`. Returns the submit generation at
    /// enqueue time.
    ///
    /// # Panics
    ///
    /// Panics if the semaphore is not valid (`CHECK` in C++).
    pub fn add_pending_wait_semaphore(&self, semaphore: C::BackendSemaphore) -> u64 {
        assert!(semaphore.is_valid(), "semaphore must be valid");
        self.pending_wait_semaphores.borrow_mut().push(semaphore);
        self.submit_generation()
    }

    /// `AddPendingSignalSemaphore(semaphore)`. Returns the submit generation at
    /// enqueue time.
    ///
    /// # Panics
    ///
    /// Panics if the semaphore is not valid (`CHECK` in C++).
    pub fn add_pending_signal_semaphore(&self, semaphore: C::BackendSemaphore) -> u64 {
        assert!(semaphore.is_valid(), "semaphore must be valid");
        self.pending_signal_semaphores.borrow_mut().push(semaphore);
        self.submit_generation()
    }

    /// `submit_generation()`: the number of submits so far that succeeded.
    pub fn submit_generation(&self) -> u64 {
        self.submit_generation.get()
    }

    /// `insertRecording(info)`. Returns false if the insert failed or the
    /// context is lost.
    pub fn insert_recording(&self, info: InsertRecordingInfo<'_, C>) -> bool {
        if !self.insert_recording_impl(info) {
            return false;
        }
        self.num_pending_recordings
            .set(self.num_pending_recordings.get() + 1);

        // Force a submit if there are too many pending recordings or commands,
        // or if nothing has submitted for a while. The last bounds how long
        // recordings wait when nothing presents, e.g. a hidden window.
        let time_since_last_submit = self.clock.now_ticks() - self.last_submit_time.get();
        let too_many_pending_recordings =
            self.num_pending_recordings.get() >= self.max_pending_recordings;
        let too_many_pending_commands =
            self.num_pending_commands.get() >= self.max_pending_commands;
        let too_long_since_last_submit = time_since_last_submit >= self.max_time_between_submits;
        if too_many_pending_recordings || too_many_pending_commands || too_long_since_last_submit {
            self.submit_and_flush_backend_impl(SubmitInfo::sync(SyncToCpu::No));
        }
        true
    }

    /// Inserts an empty recording, so that the pending semaphores are submitted
    /// by the next submit.
    fn insert_semaphore_only_recording(&self) {
        if self.semaphore_recorder.borrow().is_none() {
            let options = RecorderOptions {
                gpu_budget_in_bytes: Some(0),
                require_ordered_recordings: Some(false),
            };
            let recorder = self.graphite_context.make_recorder(options);
            assert!(recorder.is_some(), "the semaphore recorder must be made");
            *self.semaphore_recorder.borrow_mut() = recorder;
        }
        let recording = self
            .semaphore_recorder
            .borrow_mut()
            .as_mut()
            .and_then(GraphiteRecorder::snap);
        let Some(recording) = recording else {
            panic!("the semaphore recording must be made");
        };
        // The result is not used, as in C++.
        let _ = self.insert_recording_impl(InsertRecordingInfo {
            recording: &recording,
            finished_proc: None,
        });
    }

    /// `InsertRecordingImpl`. Returns false if the insert failed or the context
    /// is lost. Does not submit.
    fn insert_recording_impl(&self, info: InsertRecordingInfo<'_, C>) -> bool {
        let simulated = self.simulated_insert_status.borrow().clone();
        let simulating_insert_failure = !simulated.is_success();
        // The pending semaphores are copied, so that the context gets them while
        // no borrow is held.
        let wait_semaphores = self.pending_wait_semaphores.borrow().clone();
        let signal_semaphores = self.pending_signal_semaphores.borrow().clone();

        let insert_status = self
            .graphite_context
            .insert_recording(InsertRecordingRequest {
                recording: info.recording,
                wait_semaphores: &wait_semaphores,
                signal_semaphores: &signal_semaphores,
                finished_proc: info.finished_proc,
                simulated_status: simulating_insert_failure.then(|| simulated.clone()),
            });
        if insert_status.is_success() {
            self.pending_wait_semaphores.borrow_mut().clear();
            self.pending_signal_semaphores.borrow_mut().clear();
        }

        // Record the status only if it is real, not simulated for a test.
        if !simulating_insert_failure && self.should_record_subsampled.as_ref()() {
            self.histograms.record(
                INSERT_RECORDING_STATUS_HISTOGRAM,
                insert_recording_status_uma(&insert_status) as i64,
            );
        }
        // An error that is not in `insert_status` is logged in C++. Logging is
        // left out.

        // kAsyncShaderCompilesFailed and kOutOfOrderRecording are unrecoverable
        // failures, because future recordings would be rendered incorrectly.
        // The kAddCommandsFailed failures are not checked further.
        match insert_status.kind {
            InsertStatusKind::AsyncShaderCompilesFailed => {
                if !self.is_context_lost() {
                    // The Windows-only check for E_OUTOFMEMORY is not ported.
                    // The shader cache is cleared in case the error came from a
                    // corrupted blob, while the context is used.
                    let _increment =
                        ScopedShaderCacheIncrement::new(self.use_shader_cache_shm_count.as_deref());
                    // The crash key with the error message is left out.
                    assert!(
                        simulating_insert_failure,
                        "Graphite insertRecording failed: {}",
                        insert_status.message()
                    );
                }
            }
            InsertStatusKind::OutOfOrderRecording => {
                if let Some(delegate) = &self.delegate {
                    // The reason of the out-of-order recording is assumed to be OOM.
                    delegate.mark_context_lost(ContextLostReason::OutOfMemory);
                }
            }
            InsertStatusKind::Success => {
                self.num_pending_commands
                    .set(insert_status.num_pending_commands());
            }
            _ => {}
        }

        // All other failures are recoverable: future recordings are rendered
        // correctly, so only a boolean is returned, for the caller to log.
        insert_status.is_success() && !self.is_context_lost()
    }

    /// `ForceFlushBackendOnNextSubmit()`: the next submit also flushes the
    /// backend, without forcing a submit now.
    pub fn force_flush_backend_on_next_submit(&self) {
        self.force_flush_backend_on_next_submit.set(true);
    }

    /// `submit(submit_info)`.
    ///
    /// # Panics
    ///
    /// Panics if the submit fails (`CHECK` in C++).
    pub fn submit(&self, submit_info: SubmitInfo) {
        if self.force_flush_backend_on_next_submit.get() {
            self.submit_and_flush_backend_impl(submit_info);
        } else {
            assert!(self.submit_impl(submit_info), "submit failed");
        }
    }

    /// `submitAndFlushBackend(submit_info)`: submits and, through the delegate,
    /// flushes the backend.
    ///
    /// # Panics
    ///
    /// Panics if the submit fails (`CHECK` in C++).
    pub fn submit_and_flush_backend(&self, submit_info: SubmitInfo) {
        self.submit_and_flush_backend_impl(submit_info);
    }

    fn submit_and_flush_backend_impl(&self, submit_info: SubmitInfo) {
        // Captured before the submit, which clears the pending GPU work.
        let had_pending_gpu_work = self.graphite_context.has_pending_gpu_work();
        let force_flush = self.force_flush_backend_on_next_submit.replace(false);
        assert!(self.submit_impl(submit_info), "submit failed");
        if let Some(delegate) = &self.delegate {
            if had_pending_gpu_work || force_flush {
                delegate.flush_backend();
            }
        }
    }

    /// `SubmitImpl(submit_info)`. Returns false if the submit failed.
    fn submit_impl(&self, mut submit_info: SubmitInfo) -> bool {
        let num_pending_commands = self.num_pending_commands.get();
        self.num_pending_commands.set(0);
        self.num_pending_recordings.set(0);
        self.last_submit_time.set(self.clock.now_ticks());

        if !self.pending_wait_semaphores.borrow().is_empty()
            || !self.pending_signal_semaphores.borrow().is_empty()
        {
            // Drain the pending semaphores before checking for pending GPU work,
            // so that enqueued semaphores are always submitted.
            self.insert_semaphore_only_recording();
        }

        // Asks the backend for deferred cleanup work that must wait for all the
        // submitted GPU work to finish. Only when the context is not thread
        // safe, as in C++.
        let cleanup_callback = match &self.delegate {
            Some(delegate) if !self.is_thread_safe => delegate.create_submit_cleanup_callback(),
            _ => None,
        };

        // Skip the submit if there is no pending GPU work and no finished proc.
        // With a finished proc, the submit must happen so that the proc can run
        // once the earlier work completes.
        if submit_info.sync == SyncToCpu::No
            && submit_info.finished_proc.is_none()
            && cleanup_callback.is_none()
            && !self.graphite_context.has_pending_gpu_work()
        {
            return true;
        }

        self.peak_pending_commands
            .set(self.peak_pending_commands.get().max(num_pending_commands));

        let should_record_metric = (self.should_record_subsampled.as_ref())();
        // The start time is read only when it is recorded, as in C++, so that a
        // clock that counts its reads is not affected.
        let start_time = should_record_metric.then(|| self.clock.now_ticks());
        if should_record_metric {
            // Recorded before the submit, so that the data is kept even if a long
            // submit gets the process killed.
            self.histograms.record(
                NUM_PENDING_COMMANDS_HISTOGRAM,
                i64::from(num_pending_commands),
            );
            self.histograms.record(
                MAX_PENDING_COMMANDS_HISTOGRAM,
                i64::from(self.peak_pending_commands.get()),
            );
        }

        let sync_to_cpu = submit_info.sync == SyncToCpu::Yes;
        // Always submit without waiting first. A wait is a separate submit below.
        submit_info.sync = SyncToCpu::No;
        if let Some(cleanup_callback) = cleanup_callback {
            submit_info.finished_proc = Some(create_finished_proc_with_cleanup(
                submit_info.finished_proc.take(),
                cleanup_callback,
            ));
        }

        let mut success = self.graphite_context.submit(submit_info);
        if success {
            // A real submit that succeeded moves the generation on, so that the
            // semaphores enqueued before it count as submitted.
            self.submit_generation.set(self.submit_generation.get() + 1);
            if sync_to_cpu {
                self.force_flush_backend_on_next_submit.set(false);
                // Reports progress between the submit and the wait, so that a
                // long submit followed by a long wait is not mistaken for a hang.
                if let Some(delegate) = &self.delegate {
                    delegate.report_progress();
                }
                // Submitting without new recordings is fine: Graphite waits for
                // the last command buffer it submitted.
                success = self
                    .graphite_context
                    .submit(SubmitInfo::sync(SyncToCpu::Yes));
            }
        }

        if let Some(start_time) = start_time {
            let submit_duration = self.clock.now_ticks() - start_time;
            let micros = submit_duration.in_micros();
            self.histograms.record(SUBMIT_DURATION_HISTOGRAM, micros);
            self.histograms.record(
                &format!(
                    "{SUBMIT_DURATION_BY_COMMANDS_PREFIX}{}",
                    pending_commands_range_suffix(num_pending_commands)
                ),
                micros,
            );
        }
        success
    }

    /// `hasUnfinishedGpuWork()`.
    pub fn has_unfinished_gpu_work(&self) -> bool {
        self.graphite_context.has_unfinished_gpu_work()
    }

    /// Runs `do_work_fn`, then submits with `SyncToCpu::Yes`. Returns the result
    /// of the submit. `do_work_fn` may start readbacks, and their callbacks run
    /// by the time this returns, unless the context is lost.
    pub fn run_locked_and_submit_sync(&self, do_work_fn: impl FnOnce()) -> bool {
        do_work_fn();
        self.submit_impl(SubmitInfo::sync(SyncToCpu::Yes))
    }

    /// `asyncRescaleAndReadPixels*`. The callback runs on this thread once the
    /// read has finished, which needs a submit. `callback` may be `None`, which
    /// does nothing. The callback is not run if the context is lost.
    pub fn async_rescale_and_read_pixels(
        &self,
        src: ReadSource<'_, C>,
        request: ReadRequest,
        callback: Option<ReadPixelsCallback<C::AsyncReadResult>>,
    ) {
        let wrapped = self.wrap_read_pixels_callback(callback);
        self.graphite_context
            .async_rescale_and_read_pixels(src, request, wrapped);
    }

    /// `CreateAsyncReadContextThreadSafe` and `ReadPixelsCallbackThreadSafe`
    /// without the thread hop: the callback is dropped if the context is lost.
    fn wrap_read_pixels_callback(
        &self,
        callback: Option<ReadPixelsCallback<C::AsyncReadResult>>,
    ) -> ReadPixelsCallback<C::AsyncReadResult> {
        let delegate = self.delegate.clone();
        Box::new(move |result| {
            let Some(callback) = callback else {
                return;
            };
            if delegate
                .as_ref()
                .is_some_and(|delegate| delegate.is_context_lost())
            {
                return;
            }
            callback(result);
        })
    }

    /// `checkAsyncWorkCompletion()`.
    pub fn check_async_work_completion(&self) {
        self.graphite_context.check_async_work_completion();
    }

    /// `deleteBackendTexture(texture)`.
    pub fn delete_backend_texture(&self, texture: &C::BackendTexture) {
        self.graphite_context.delete_backend_texture(texture);
    }

    /// `setMutableState(texture, state)`.
    pub fn set_mutable_state(
        &self,
        texture: &C::BackendTexture,
        state: &C::MutableTextureState,
    ) -> bool {
        self.graphite_context.set_mutable_state(texture, state)
    }

    /// `freeGpuResources()`.
    pub fn free_gpu_resources(&self) {
        self.graphite_context.free_gpu_resources();
    }

    /// `performDeferredCleanup(msNotUsed)`.
    pub fn perform_deferred_cleanup(&self, ms_not_used: std::time::Duration) {
        self.graphite_context.perform_deferred_cleanup(ms_not_used);
    }

    /// `currentBudgetedBytes()`.
    pub fn current_budgeted_bytes(&self) -> usize {
        self.graphite_context.current_budgeted_bytes()
    }

    /// `currentPurgeableBytes()`.
    pub fn current_purgeable_bytes(&self) -> usize {
        self.graphite_context.current_purgeable_bytes()
    }

    /// `maxBudgetedBytes()`.
    pub fn max_budgeted_bytes(&self) -> usize {
        self.graphite_context.max_budgeted_bytes()
    }

    /// `setMaxBudgetedBytes(bytes)`.
    pub fn set_max_budgeted_bytes(&self, bytes: usize) {
        self.graphite_context.set_max_budgeted_bytes(bytes);
    }

    /// `dumpMemoryStatistics(traceMemoryDump)`.
    pub fn dump_memory_statistics(&self, trace_memory_dump: &mut C::TraceMemoryDump) {
        self.graphite_context
            .dump_memory_statistics(trace_memory_dump);
    }

    /// `isDeviceLost()`.
    pub fn is_device_lost(&self) -> bool {
        self.graphite_context.is_device_lost()
    }

    /// `maxTextureSize()`.
    pub fn max_texture_size(&self) -> i32 {
        self.graphite_context.max_texture_size()
    }

    /// `supportsProtectedContent()`.
    pub fn supports_protected_content(&self) -> bool {
        self.graphite_context.supports_protected_content()
    }

    /// `supportedGpuStats()`.
    pub fn supported_gpu_stats(&self) -> C::GpuStatsFlags {
        self.graphite_context.supported_gpu_stats()
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;
    use chromium_base::task::TaskQueue;
    use chromium_base::time::TimeDelta;
    use std::cell::Cell;
    use std::collections::VecDeque;

    const MAX_PENDING_RECORDINGS: usize = 100;
    const DEFAULT_MAX_PENDING_COMMANDS: i32 = 10000;
    const MAX_TIME_BETWEEN_SUBMITS_MS: i64 = 500;

    /// A semaphore of the fake backend. It is valid when `true`.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub(crate) struct FakeSemaphore(pub bool);

    impl Validity for FakeSemaphore {
        fn is_valid(&self) -> bool {
            self.0
        }
    }

    impl BackendSemaphore for FakeSemaphore {}

    #[derive(Clone)]
    pub(crate) struct FakeTexture;

    impl Validity for FakeTexture {
        fn is_valid(&self) -> bool {
            true
        }
    }

    pub(crate) struct FakeMutableState;

    impl Validity for FakeMutableState {
        fn is_valid(&self) -> bool {
            true
        }
    }

    /// The fake backend's recording: its commands, its place in the order of
    /// recordings, and whether that order is required.
    pub(crate) struct FakeRecording {
        sequence: u64,
        commands: i32,
        ordered: bool,
    }

    /// The fake recorder. Each draw adds a command, as a Skia draw does.
    pub(crate) struct FakeRecorder {
        next_sequence: Rc<Cell<u64>>,
        ordered: bool,
        commands: i32,
    }

    impl FakeRecorder {
        /// A draw call, such as the clear and the rect of the C++ tests.
        pub(crate) fn draw(&mut self) {
            self.commands += 1;
        }
    }

    impl GraphiteRecorder for FakeRecorder {
        type Recording = FakeRecording;

        fn snap(&mut self) -> Option<FakeRecording> {
            let sequence = self.next_sequence.get();
            self.next_sequence.set(sequence + 1);
            Some(FakeRecording {
                sequence,
                commands: std::mem::take(&mut self.commands),
                ordered: self.ordered,
            })
        }
    }

    /// A callback that the fake backend has not run yet. Work is finished by a
    /// submit that waits for it, in the order that it was made.
    enum Completion {
        Finished(FinishedProc),
        Read(ReadPixelsCallback<FakeReadResult>),
    }

    pub(crate) struct FakeReadResult;

    /// The state of the fake backend. No borrow is held while a completion runs.
    #[derive(Default)]
    struct FakeState {
        last_inserted_sequence: Option<u64>,
        pending_commands: i32,
        has_pending_work: bool,
        completions: Vec<Completion>,
    }

    /// A fake Graphite context. It has no GPU: a submit that waits runs every
    /// completion at once, and an insert counts the commands of the recording.
    pub(crate) struct FakeContext {
        next_sequence: Rc<Cell<u64>>,
        state: RefCell<FakeState>,
    }

    impl FakeContext {
        pub(crate) fn new() -> Self {
            Self {
                next_sequence: Rc::new(Cell::new(0)),
                state: RefCell::new(FakeState::default()),
            }
        }
    }

    /// Runs the completions, outside any borrow.
    fn run_completions(completions: Vec<Completion>) {
        for completion in completions {
            match completion {
                Completion::Finished(finished_proc) => finished_proc(CallbackResult::Success),
                Completion::Read(callback) => callback(Some(FakeReadResult)),
            }
        }
    }

    impl GraphiteContext for FakeContext {
        type Recorder = FakeRecorder;
        type Recording = FakeRecording;
        type PrecompileContext = ();
        type BackendSemaphore = FakeSemaphore;
        type BackendTexture = FakeTexture;
        type MutableTextureState = FakeMutableState;
        type BackendApi = ();
        type GpuStatsFlags = ();
        type Image = ();
        type Surface = ();
        type AsyncReadResult = FakeReadResult;
        type TraceMemoryDump = ();

        fn backend(&self) {}

        fn make_recorder(&self, options: RecorderOptions) -> Option<FakeRecorder> {
            Some(FakeRecorder {
                next_sequence: self.next_sequence.clone(),
                ordered: options.require_ordered_recordings.unwrap_or(true),
                commands: 0,
            })
        }

        fn make_precompile_context(&self) -> Option<()> {
            None
        }

        fn insert_recording(&self, request: InsertRecordingRequest<'_, Self>) -> InsertStatus {
            // A simulated status replaces the insert. The finished proc of a failed
            // insert is never run.
            if let Some(status) = request.simulated_status {
                return status;
            }
            let mut state = self.state.borrow_mut();
            if request.recording.ordered {
                if let Some(last) = state.last_inserted_sequence {
                    if request.recording.sequence < last {
                        return InsertStatus::new(InsertStatusKind::OutOfOrderRecording);
                    }
                }
            }
            state.last_inserted_sequence = Some(request.recording.sequence);
            state.pending_commands += request.recording.commands;
            state.has_pending_work = true;
            if let Some(finished_proc) = request.finished_proc {
                state.completions.push(Completion::Finished(finished_proc));
            }
            let mut status = InsertStatus::new(InsertStatusKind::Success);
            status.num_pending_commands = state.pending_commands;
            status
        }

        fn submit(&self, submit_info: SubmitInfo) -> bool {
            let completions = {
                let mut state = self.state.borrow_mut();
                state.pending_commands = 0;
                state.has_pending_work = false;
                if let Some(finished_proc) = submit_info.finished_proc {
                    state.completions.push(Completion::Finished(finished_proc));
                }
                if submit_info.sync == SyncToCpu::Yes {
                    std::mem::take(&mut state.completions)
                } else {
                    Vec::new()
                }
            };
            run_completions(completions);
            true
        }

        fn has_pending_gpu_work(&self) -> bool {
            self.state.borrow().has_pending_work
        }

        fn has_unfinished_gpu_work(&self) -> bool {
            !self.state.borrow().completions.is_empty()
        }

        fn async_rescale_and_read_pixels(
            &self,
            _src: ReadSource<'_, Self>,
            _request: ReadRequest,
            callback: ReadPixelsCallback<FakeReadResult>,
        ) {
            self.state
                .borrow_mut()
                .completions
                .push(Completion::Read(callback));
        }

        fn check_async_work_completion(&self) {
            let completions = std::mem::take(&mut self.state.borrow_mut().completions);
            run_completions(completions);
        }

        fn delete_backend_texture(&self, _texture: &FakeTexture) {}

        fn set_mutable_state(&self, _texture: &FakeTexture, _state: &FakeMutableState) -> bool {
            true
        }

        fn free_gpu_resources(&self) {}

        fn perform_deferred_cleanup(&self, _ms_not_used: std::time::Duration) {}

        fn current_budgeted_bytes(&self) -> usize {
            0
        }

        fn current_purgeable_bytes(&self) -> usize {
            0
        }

        fn max_budgeted_bytes(&self) -> usize {
            0
        }

        fn set_max_budgeted_bytes(&self, _bytes: usize) {}

        fn dump_memory_statistics(&self, _trace_memory_dump: &mut ()) {}

        fn is_device_lost(&self) -> bool {
            false
        }

        fn max_texture_size(&self) -> i32 {
            16384
        }

        fn supports_protected_content(&self) -> bool {
            false
        }

        fn supported_gpu_stats(&self) {}
    }

    /// The delegate with the expectations of the C++ mock. Each `IsContextLost`
    /// call takes the next scripted answer, and `false` once they run out.
    #[derive(Default)]
    pub(crate) struct FakeDelegate {
        flush_backend_calls: Cell<usize>,
        marked_lost: RefCell<Vec<ContextLostReason>>,
        context_lost_script: RefCell<VecDeque<bool>>,
        context_lost_calls: Cell<usize>,
        report_progress_calls: Cell<usize>,
        cleanup_script: RefCell<VecDeque<Box<dyn FnOnce()>>>,
        cleanup_calls: Cell<usize>,
    }

    impl Delegate for FakeDelegate {
        fn flush_backend(&self) {
            self.flush_backend_calls
                .set(self.flush_backend_calls.get() + 1);
        }

        fn mark_context_lost(&self, reason: ContextLostReason) {
            self.marked_lost.borrow_mut().push(reason);
        }

        fn is_context_lost(&self) -> bool {
            self.context_lost_calls
                .set(self.context_lost_calls.get() + 1);
            self.context_lost_script
                .borrow_mut()
                .pop_front()
                .unwrap_or(false)
        }

        fn report_progress(&self) {
            self.report_progress_calls
                .set(self.report_progress_calls.get() + 1);
        }

        fn create_submit_cleanup_callback(&self) -> Option<Box<dyn FnOnce()>> {
            self.cleanup_calls.set(self.cleanup_calls.get() + 1);
            self.cleanup_script.borrow_mut().pop_front()
        }
    }

    /// The shader cache count of the C++ mock.
    #[derive(Default)]
    pub(crate) struct FakeShmCount {
        increments: Cell<usize>,
        decrements: Cell<usize>,
    }

    impl ShaderCacheCount for FakeShmCount {
        fn increment(&self) {
            self.increments.set(self.increments.get() + 1);
        }

        fn decrement(&self) {
            self.decrements.set(self.decrements.get() + 1);
        }
    }

    /// The fixture of the C++ tests, with a fake context on a mock-time queue.
    pub(crate) struct Fixture {
        pub(crate) queue: TaskQueue,
        is_thread_safe: bool,
        pub(crate) shm_count: Rc<FakeShmCount>,
        pub(crate) delegate: Rc<FakeDelegate>,
        pub(crate) histograms: Histograms,
        pub(crate) context: GraphiteSharedContext<FakeContext>,
    }

    impl Fixture {
        pub(crate) fn new(is_thread_safe: bool) -> Self {
            Self::with_max_pending_commands(is_thread_safe, DEFAULT_MAX_PENDING_COMMANDS)
        }

        fn with_max_pending_commands(is_thread_safe: bool, max_pending_commands: i32) -> Self {
            let queue = TaskQueue::default();
            let shm_count = Rc::new(FakeShmCount::default());
            let delegate = Rc::new(FakeDelegate::default());
            let histograms = Histograms::default();
            let environment = Environment {
                clock: Rc::new(queue.clone()),
                histograms: histograms.clone(),
                should_record_subsampled: Box::new(|| true),
                use_shader_cache_shm_count: Some(shm_count.clone()),
                delegate: Some(delegate.clone()),
            };
            let options = Options {
                is_thread_safe,
                max_pending_recordings: MAX_PENDING_RECORDINGS,
                max_pending_commands,
                max_time_between_submits: TimeDelta::from_millis(MAX_TIME_BETWEEN_SUBMITS_MS),
            };
            let context = GraphiteSharedContext::new(FakeContext::new(), options, environment);
            Self {
                queue,
                is_thread_safe,
                shm_count,
                delegate,
                histograms,
                context,
            }
        }

        pub(crate) fn make_recorder(&self) -> FakeRecorder {
            self.context
                .make_recorder(RecorderOptions::default())
                .expect("a recorder")
        }

        pub(crate) fn insert_empty_recording(&self, recorder: &mut FakeRecorder) {
            let recording = recorder.snap().expect("a recording");
            assert!(self.context.insert_recording(InsertRecordingInfo {
                recording: &recording,
                finished_proc: None,
            }));
        }

        pub(crate) fn flush_count(&self) -> usize {
            self.delegate.flush_backend_calls.get()
        }
    }

    pub(crate) fn simulate(
        context: &GraphiteSharedContext<FakeContext>,
        kind: InsertStatusKind,
        message: &str,
    ) {
        context.set_simulated_insert_status(InsertStatus::with_message(kind, message));
    }

    #[test]
    fn is_thread_safe() {
        for is_thread_safe in [false, true] {
            let fixture = Fixture::new(is_thread_safe);
            assert_eq!(fixture.context.is_thread_safe(), fixture.is_thread_safe);
        }
    }

    /// `ConcurrentAccess`: the C++ runs the same calls on a second thread and on
    /// the main thread at once, and only with a thread-safe context. The context
    /// is not `Send`, so the calls of both threads run here one after the other.
    #[test]
    fn concurrent_access_runs_on_one_thread() {
        let fixture = Fixture::new(true);
        let run = || {
            let mut recorder = fixture.make_recorder();
            for _ in 0..2 {
                for _ in 0..10 {
                    fixture.insert_empty_recording(&mut recorder);
                }
                fixture.context.submit(SubmitInfo::default());
            }
            assert!(!fixture.context.is_device_lost());
        };
        run();
        run();
    }

    #[test]
    fn async_shader_compiles_failed() {
        for is_thread_safe in [false, true] {
            let fixture = Fixture::new(is_thread_safe);
            let mut recorder = fixture.make_recorder();
            recorder.draw();
            recorder.draw();
            let recording = recorder.snap().expect("a recording");
            *fixture.delegate.context_lost_script.borrow_mut() = VecDeque::from([false]);
            simulate(
                &fixture.context,
                InsertStatusKind::AsyncShaderCompilesFailed,
                "",
            );
            assert!(!fixture.context.insert_recording(InsertRecordingInfo {
                recording: &recording,
                finished_proc: None,
            }));
            assert_eq!(fixture.delegate.context_lost_calls.get(), 1);
            assert_eq!(fixture.shm_count.increments.get(), 1);
            assert_eq!(fixture.shm_count.decrements.get(), 1);
            assert!(fixture.delegate.marked_lost.borrow().is_empty());
        }
    }

    #[test]
    fn async_shader_compiles_failed_context_lost() {
        for is_thread_safe in [false, true] {
            let fixture = Fixture::new(is_thread_safe);
            let mut recorder = fixture.make_recorder();
            recorder.draw();
            let recording = recorder.snap().expect("a recording");
            *fixture.delegate.context_lost_script.borrow_mut() = VecDeque::from([true]);
            simulate(
                &fixture.context,
                InsertStatusKind::AsyncShaderCompilesFailed,
                "",
            );
            assert!(!fixture.context.insert_recording(InsertRecordingInfo {
                recording: &recording,
                finished_proc: None,
            }));
            assert_eq!(fixture.delegate.context_lost_calls.get(), 1);
            // With the context lost, the shader cache is not touched.
            assert_eq!(fixture.shm_count.increments.get(), 0);
            assert_eq!(fixture.shm_count.decrements.get(), 0);
        }
    }

    #[test]
    fn insert_recording_context_lost() {
        for is_thread_safe in [false, true] {
            let fixture = Fixture::new(is_thread_safe);
            let mut recorder = fixture.make_recorder();
            recorder.draw();
            let recording = recorder.snap().expect("a recording");
            *fixture.delegate.context_lost_script.borrow_mut() = VecDeque::from([true]);
            assert!(!fixture.context.insert_recording(InsertRecordingInfo {
                recording: &recording,
                finished_proc: None,
            }));
            assert_eq!(fixture.delegate.context_lost_calls.get(), 1);
        }
    }

    #[test]
    fn out_of_order_recording() {
        for is_thread_safe in [false, true] {
            let fixture = Fixture::new(is_thread_safe);
            let mut recorder = fixture.make_recorder();
            recorder.draw();
            let recording1 = recorder.snap().expect("a recording");
            recorder.draw();
            let recording2 = recorder.snap().expect("a recording");
            assert!(fixture.context.insert_recording(InsertRecordingInfo {
                recording: &recording2,
                finished_proc: None,
            }));
            assert!(!fixture.context.insert_recording(InsertRecordingInfo {
                recording: &recording1,
                finished_proc: None,
            }));
            assert_eq!(
                fixture.delegate.marked_lost.borrow().as_slice(),
                [ContextLostReason::OutOfMemory]
            );
        }
    }

    #[test]
    fn add_commands_failed() {
        for is_thread_safe in [false, true] {
            let fixture = Fixture::new(is_thread_safe);
            let mut recorder = fixture.make_recorder();
            recorder.draw();
            recorder.draw();
            let recording = recorder.snap().expect("a recording");
            simulate(&fixture.context, InsertStatusKind::AddCommandsFailed, "");
            assert!(!fixture.context.insert_recording(InsertRecordingInfo {
                recording: &recording,
                finished_proc: None,
            }));
            assert_eq!(fixture.shm_count.increments.get(), 0);
            assert_eq!(fixture.shm_count.decrements.get(), 0);
        }
    }

    #[test]
    fn simulated_status_is_not_recorded() {
        let fixture = Fixture::new(false);
        let mut recorder = fixture.make_recorder();
        let recording = recorder.snap().expect("a recording");
        simulate(&fixture.context, InsertStatusKind::AddCommandsFailed, "");
        assert!(!fixture.context.insert_recording(InsertRecordingInfo {
            recording: &recording,
            finished_proc: None,
        }));
        assert_eq!(
            fixture.histograms.total(INSERT_RECORDING_STATUS_HISTOGRAM),
            0
        );
    }

    #[test]
    fn insert_status_is_recorded_when_real() {
        let fixture = Fixture::new(false);
        let mut recorder = fixture.make_recorder();
        fixture.insert_empty_recording(&mut recorder);
        assert_eq!(
            fixture
                .histograms
                .samples(INSERT_RECORDING_STATUS_HISTOGRAM),
            [InsertRecordingStatusUma::Success as i64]
        );
    }

    #[test]
    fn low_pending_recordings() {
        for is_thread_safe in [false, true] {
            let fixture = Fixture::new(is_thread_safe);
            let mut recorder = fixture.make_recorder();
            // No flush is expected while the number of pending recordings is low.
            for _ in 0..MAX_PENDING_RECORDINGS - 1 {
                fixture.insert_empty_recording(&mut recorder);
            }
            assert_eq!(fixture.flush_count(), 0);
        }
    }

    #[test]
    fn max_pending_recordings() {
        for is_thread_safe in [false, true] {
            let fixture = Fixture::new(is_thread_safe);
            let mut recorder = fixture.make_recorder();
            // A flush is expected when the number of pending recordings reaches the max.
            for _ in 0..MAX_PENDING_RECORDINGS {
                fixture.insert_empty_recording(&mut recorder);
            }
            assert_eq!(fixture.flush_count(), 1);
        }
    }

    #[test]
    fn low_pending_commands() {
        for is_thread_safe in [false, true] {
            let fixture = Fixture::new(is_thread_safe);
            let mut recorder = fixture.make_recorder();
            recorder.draw();
            let recording = recorder.snap().expect("a recording");
            assert!(fixture.context.insert_recording(InsertRecordingInfo {
                recording: &recording,
                finished_proc: None,
            }));
            assert_eq!(fixture.flush_count(), 0);
        }
    }

    #[test]
    fn max_pending_commands() {
        for is_thread_safe in [false, true] {
            let fixture = Fixture::with_max_pending_commands(is_thread_safe, 1);
            let mut recorder = fixture.make_recorder();
            recorder.draw();
            let recording = recorder.snap().expect("a recording");
            // A flush is expected when the pending commands reach the max, even
            // with only one recording.
            assert!(fixture.context.insert_recording(InsertRecordingInfo {
                recording: &recording,
                finished_proc: None,
            }));
            assert_eq!(fixture.flush_count(), 1);
        }
    }

    #[test]
    fn time_based_submit() {
        for is_thread_safe in [false, true] {
            let fixture = Fixture::new(is_thread_safe);
            let mut recorder = fixture.make_recorder();
            // Starts the time since the last submit.
            fixture.context.submit(SubmitInfo::default());
            fixture
                .queue
                .fast_forward_by(TimeDelta::from_millis(MAX_TIME_BETWEEN_SUBMITS_MS));
            // The recording arrives once the max time has passed, so it forces a submit.
            fixture.insert_empty_recording(&mut recorder);
            assert_eq!(fixture.flush_count(), 1);
        }
    }

    #[test]
    fn no_time_based_submit_before_max_time() {
        for is_thread_safe in [false, true] {
            let fixture = Fixture::new(is_thread_safe);
            let mut recorder = fixture.make_recorder();
            fixture.context.submit(SubmitInfo::default());
            fixture
                .queue
                .fast_forward_by(TimeDelta::from_millis(MAX_TIME_BETWEEN_SUBMITS_MS - 1));
            // The recording arrives just before the max time, so it does not force a submit.
            fixture.insert_empty_recording(&mut recorder);
            assert_eq!(fixture.flush_count(), 0);
        }
    }

    #[test]
    fn read_pixels_context_lost() {
        for is_thread_safe in [false, true] {
            let fixture = Fixture::new(is_thread_safe);
            let mut recorder = fixture.make_recorder();
            recorder.draw();
            let recording = recorder.snap().expect("a recording");
            assert!(fixture.context.insert_recording(InsertRecordingInfo {
                recording: &recording,
                finished_proc: None,
            }));

            let surface = ();
            let ran = Rc::new(Cell::new(0usize));
            // When the context is not lost, the callback is invoked.
            *fixture.delegate.context_lost_script.borrow_mut() = VecDeque::from([false]);
            let sink = ran.clone();
            let callback: ReadPixelsCallback<FakeReadResult> = Box::new(move |result| {
                assert!(result.is_some());
                sink.set(sink.get() + 1);
            });
            let request = ReadRequest::Rgb {
                dst_info: ui_gfx_codec_s1::skia::SkImageInfo::make(
                    64,
                    64,
                    ui_gfx_codec_s1::skia::SkColorType::Rgba8888,
                    ui_gfx_codec_s1::skia::SkAlphaType::Premul,
                ),
                src_rect: third_party_api::skia::IRect {
                    left: 0,
                    top: 0,
                    right: 64,
                    bottom: 64,
                },
                rescale_gamma: RescaleGamma::Src,
                rescale_mode: RescaleMode::Nearest,
            };
            assert!(fixture.context.run_locked_and_submit_sync(|| {
                fixture.context.async_rescale_and_read_pixels(
                    ReadSource::Surface(&surface),
                    request,
                    Some(callback),
                );
            }));
            assert_eq!(ran.get(), 1);

            // When the context is lost, the callback is not invoked.
            let sink = ran.clone();
            let callback: ReadPixelsCallback<FakeReadResult> = Box::new(move |_| {
                sink.set(sink.get() + 1);
            });
            *fixture.delegate.context_lost_script.borrow_mut() = VecDeque::from([true]);
            let request = ReadRequest::Rgb {
                dst_info: ui_gfx_codec_s1::skia::SkImageInfo::make(
                    64,
                    64,
                    ui_gfx_codec_s1::skia::SkColorType::Rgba8888,
                    ui_gfx_codec_s1::skia::SkAlphaType::Premul,
                ),
                src_rect: third_party_api::skia::IRect {
                    left: 0,
                    top: 0,
                    right: 64,
                    bottom: 64,
                },
                rescale_gamma: RescaleGamma::Src,
                rescale_mode: RescaleMode::Nearest,
            };
            assert!(fixture.context.run_locked_and_submit_sync(|| {
                fixture.context.async_rescale_and_read_pixels(
                    ReadSource::Surface(&surface),
                    request,
                    Some(callback),
                );
            }));
            assert_eq!(ran.get(), 1);
        }
    }

    #[test]
    fn submit_runs_cleanup_callback() {
        // The cleanup callbacks are only used when the context is not thread safe.
        let fixture = Fixture::new(false);
        let mut recorder = fixture.make_recorder();
        recorder.draw();
        let recording = recorder.snap().expect("a recording");
        assert!(fixture.context.insert_recording(InsertRecordingInfo {
            recording: &recording,
            finished_proc: None,
        }));

        let cleanup_ran = Rc::new(Cell::new(false));
        let flag = cleanup_ran.clone();
        fixture
            .delegate
            .cleanup_script
            .borrow_mut()
            .push_back(Box::new(move || flag.set(true)));
        fixture.context.submit(SubmitInfo::sync(SyncToCpu::Yes));
        assert!(cleanup_ran.get());
        assert_eq!(fixture.delegate.cleanup_calls.get(), 1);
    }

    #[test]
    fn cleanup_callback_without_pending_work() {
        let fixture = Fixture::new(false);
        let cleanup_ran = Rc::new(Cell::new(false));
        let flag = cleanup_ran.clone();
        fixture
            .delegate
            .cleanup_script
            .borrow_mut()
            .push_back(Box::new(move || flag.set(true)));
        // Forces a submit even when there is no pending GPU work.
        fixture.context.submit(SubmitInfo::sync(SyncToCpu::No));
        // Waits for all the outstanding GPU work, which runs the finished procs.
        fixture.context.submit(SubmitInfo::sync(SyncToCpu::Yes));
        assert!(cleanup_ran.get());
    }

    #[test]
    fn cleanup_callback_chains_finished_proc() {
        let fixture = Fixture::new(false);
        // The finished proc runs first, then the cleanup.
        let order: Rc<RefCell<Vec<&'static str>>> = Rc::new(RefCell::new(Vec::new()));
        let cleanup_order = order.clone();
        fixture
            .delegate
            .cleanup_script
            .borrow_mut()
            .push_back(Box::new(move || cleanup_order.borrow_mut().push("cleanup")));
        let finished_order = order.clone();
        fixture.context.submit(SubmitInfo {
            sync: SyncToCpu::Yes,
            finished_proc: Some(Box::new(move |result| {
                assert_eq!(result, CallbackResult::Success);
                finished_order.borrow_mut().push("finished");
            })),
        });
        assert_eq!(order.borrow().as_slice(), ["finished", "cleanup"]);
        assert_eq!(fixture.delegate.cleanup_calls.get(), 1);
    }

    #[test]
    fn force_flush_backend_on_next_submit() {
        for is_thread_safe in [false, true] {
            let fixture = Fixture::new(is_thread_safe);
            let mut recorder = fixture.make_recorder();
            // Forcing the flush does not flush now, only on the next submit.
            fixture.insert_empty_recording(&mut recorder);
            fixture.context.force_flush_backend_on_next_submit();
            assert_eq!(fixture.flush_count(), 0);

            fixture.context.submit(SubmitInfo::default());
            assert_eq!(fixture.flush_count(), 1);

            // A later submit does not flush again.
            fixture.insert_empty_recording(&mut recorder);
            fixture.context.submit(SubmitInfo::default());
            assert_eq!(fixture.flush_count(), 1);
        }
    }

    #[test]
    fn force_flush_backend_on_next_submit_without_pending_work() {
        for is_thread_safe in [false, true] {
            let fixture = Fixture::new(is_thread_safe);
            let mut recorder = fixture.make_recorder();
            fixture.insert_empty_recording(&mut recorder);
            fixture.context.submit(SubmitInfo::default());
            assert_eq!(fixture.flush_count(), 0);

            // Even without new pending GPU work, the next submit flushes and then clears the flag.
            fixture.context.force_flush_backend_on_next_submit();
            fixture.context.submit(SubmitInfo::default());
            assert_eq!(fixture.flush_count(), 1);
            fixture.context.submit(SubmitInfo::default());
            assert_eq!(fixture.flush_count(), 1);
        }
    }

    #[test]
    fn force_flush_backend_cleared_by_submit_and_flush_backend() {
        for is_thread_safe in [false, true] {
            let fixture = Fixture::new(is_thread_safe);
            let mut recorder = fixture.make_recorder();
            fixture.context.force_flush_backend_on_next_submit();
            fixture.insert_empty_recording(&mut recorder);
            fixture
                .context
                .submit_and_flush_backend(SubmitInfo::default());
            assert_eq!(fixture.flush_count(), 1);

            // The flag was cleared by the submit that flushed.
            fixture.insert_empty_recording(&mut recorder);
            fixture.context.submit(SubmitInfo::default());
            assert_eq!(fixture.flush_count(), 1);
        }
    }

    #[test]
    fn pending_semaphores_are_submitted() {
        for is_thread_safe in [false, true] {
            let fixture = Fixture::new(is_thread_safe);
            // The generation is the one at enqueue time.
            assert_eq!(
                fixture
                    .context
                    .add_pending_signal_semaphore(FakeSemaphore(true)),
                0
            );
            assert_eq!(fixture.context.submit_generation(), 0);
            // The submit inserts a recording for the semaphores, and moves the
            // generation on once.
            fixture.context.submit(SubmitInfo::sync(SyncToCpu::Yes));
            assert_eq!(fixture.context.submit_generation(), 1);
        }
    }

    #[test]
    #[should_panic]
    fn invalid_semaphore_is_rejected() {
        let fixture = Fixture::new(false);
        fixture
            .context
            .add_pending_wait_semaphore(FakeSemaphore(false));
    }

    #[test]
    fn dropped_callback_from_wrapper_runs_with_null_callback() {
        let fixture = Fixture::new(false);
        let surface = ();
        let request = ReadRequest::Yuv420 {
            yuv_color_space: ui_gfx_s3::color_space::SkYUVColorSpace::Rec709Limited,
            dst_color_space: None,
            src_rect: third_party_api::skia::IRect {
                left: 0,
                top: 0,
                right: 8,
                bottom: 8,
            },
            dst_size: ui_gfx_codec_s1::skia::SkISize {
                width: 8,
                height: 8,
            },
            rescale_gamma: RescaleGamma::Linear,
            rescale_mode: RescaleMode::Linear,
        };
        // A missing callback is allowed, as in C++, and does nothing.
        fixture.context.run_locked_and_submit_sync(|| {
            fixture.context.async_rescale_and_read_pixels(
                ReadSource::Surface(&surface),
                request,
                None,
            );
        });
    }
}
