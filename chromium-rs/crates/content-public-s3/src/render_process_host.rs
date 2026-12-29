// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/public/browser/render_process_host.h`: a renderer process, as seen
//! from the browser process.
//!
//! The class is an interface. Its implementation, `RenderProcessHostImpl`, is in
//! another slice, so this is a trait. Its methods take `&self`, and the
//! implementation uses cells where it must change state.
//!
//! Non-owning pointers of the C++ API (observers, listeners, priority clients,
//! frames, contexts) are `Weak` pointers here. The objects are owned by their
//! creators, as in C++, and the process does not keep them alive.
//!
//! Types from other slices and from mojo interfaces that this crate does not
//! have are associated types, named after the C++ type. The `Android`-only
//! methods are left out of the trait; see `lib.rs`.

use crate::base_stand_ins::{CallbackListSubscription, ScopedClosureRunner};
use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_base::token::Token;
use chromium_mojom::bindings::{PendingReceiver, PendingRemote};
use content_public_s1::child_process_id::ChildProcessId;
use content_public_s1::global_routing_id::GlobalRenderFrameHostId;
use content_public_s2::browser_context::BrowserContext;
use content_public_s2::web_exposed_isolation_level::WebExposedIsolationLevel;
use std::path::Path;
use std::rc::{Rc, Weak};
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `RenderProcessHost::CrashReportMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrashReportMode {
    /// `NO_CRASH_DUMP`.
    NoCrashDump,
    /// `GENERATE_CRASH_DUMP`.
    GenerateCrashDump,
}

/// `RenderProcessHost::StartupTimings`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StartupTimings {
    /// `init_start`.
    pub init_start: TimeTicks,
    /// `launch_begin`.
    pub launch_begin: TimeTicks,
    /// `launch_complete`.
    pub launch_complete: TimeTicks,
}

/// `RenderProcessHost::NotificationServiceCreatorType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotificationServiceCreatorType {
    /// `kDocument`.
    Document,
    /// `kDedicatedWorker`.
    DedicatedWorker,
    /// `kSharedWorker`.
    SharedWorker,
    /// `kServiceWorker`.
    ServiceWorker,
}

/// `RenderProcessHost::RenderProcessCountMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderProcessCountMode {
    /// `kIncludePrerenderOnlyOrEmptyProcess`.
    IncludePrerenderOnlyOrEmptyProcess,
    /// `kExcludePrerenderOnlyOrEmptyProcess`.
    ExcludePrerenderOnlyOrEmptyProcess,
}

/// `RenderProcessHost::FilterURLResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterUrlResult {
    /// `kAllowed`.
    Allowed,
    /// `kBlocked`.
    Blocked,
}

/// `RenderProcessHost::BindHostReceiverInterceptor`: a `RepeatingCallback` that
/// gets the process ID and the receiver, which it may change.
pub type BindHostReceiverInterceptor<R> = Rc<dyn Fn(ChildProcessId, &mut R)>;

/// `content::RenderProcessHost`.
///
/// The defaults of the C++ parameters (`FastShutdownIfPossible` and
/// `GetCurrentRenderProcessCountForTesting`) are not in Rust: callers pass the
/// values that C++ uses by default.
pub trait RenderProcessHost {
    /// `content::BrowserContext` of the process.
    type BrowserContext: BrowserContext + ?Sized;
    /// `content::StoragePartition`.
    type StoragePartition: ?Sized;
    /// `content::RenderFrameHost`.
    type RenderFrameHost: ?Sized;
    /// `RenderProcessHostObserver`.
    type Observer: ?Sized;
    /// `RenderProcessHostPriorityClient`.
    type PriorityClient: ?Sized;
    /// `IPC::Listener`, which the routes of the process call.
    type IpcListener: ?Sized;
    /// `IPC::ChannelProxy`.
    type ChannelProxy: ?Sized;
    /// `base::Process`.
    type Process: ?Sized;
    /// `base::Process::Priority`.
    type ProcessPriority: Copy;
    /// `content::SiteInfo`.
    type SiteInfo: ?Sized;
    /// `content::ProcessLock`.
    type ProcessLock;
    /// `base::PersistentMemoryAllocator`.
    type PersistentMemoryAllocator: ?Sized;
    /// `base::android`-free `mojo::GenericPendingReceiver`.
    type GenericPendingReceiver;
    /// `blink::StorageKey`.
    type StorageKey;
    /// `storage::BucketLocator`.
    type BucketLocator;
    /// `network::CrossOriginEmbedderPolicy`.
    type CrossOriginEmbedderPolicy;
    /// `network::DocumentIsolationPolicy`.
    type DocumentIsolationPolicy;
    /// `BucketContext`.
    type BucketContext: ?Sized;
    /// `blink::LocalFrameToken`.
    type LocalFrameToken;
    /// `blink::OomInterventionMetrics`.
    type OomInterventionMetrics;
    /// `perfetto::TracedProto<RenderProcessHost>`.
    type TracedProto;
    /// `base::ScopedFD`, the log file that ChromeOS passes to logging.
    type ScopedFd;
    /// `blink::RendererProcessCapability`.
    type RendererProcessCapability;
    /// `mojom::Renderer`.
    type RendererInterface: ?Sized;
    /// `mojom::RendererVariationsConfiguration`.
    type RendererVariationsConfiguration: ?Sized;
    /// `blink::mojom::FileSystemAccessManager::GetSandboxedFileSystemCallback`.
    type GetSandboxedFileSystemCallback;

    /// Interfaces that the process binds for its frames and workers.
    type CacheStorage: ?Sized + 'static;
    /// `blink::mojom::FileSystemManager`.
    type FileSystemManager: ?Sized + 'static;
    /// `blink::mojom::FileSystemAccessManager`.
    type FileSystemAccessManager: ?Sized + 'static;
    /// `blink::mojom::IDBFactory`.
    type IdbFactory: ?Sized + 'static;
    /// `blink::mojom::BucketManagerHost`.
    type BucketManagerHost: ?Sized + 'static;
    /// `network::mojom::RestrictedCookieManager`.
    type RestrictedCookieManager: ?Sized + 'static;
    /// `media::mojom::VideoDecodePerfHistory`.
    type VideoDecodePerfHistory: ?Sized + 'static;
    /// `blink::mojom::QuotaManagerHost`.
    type QuotaManagerHost: ?Sized + 'static;
    /// `blink::mojom::LockManager`.
    type LockManager: ?Sized + 'static;
    /// `blink::mojom::PermissionService`.
    type PermissionService: ?Sized + 'static;
    /// `payments::mojom::PaymentManager`.
    type PaymentManager: ?Sized + 'static;
    /// `blink::mojom::NotificationService`.
    type NotificationService: ?Sized + 'static;
    /// `media::mojom::VideoDecoder`.
    type VideoDecoder: ?Sized + 'static;
    /// `network::mojom::CrossOriginEmbedderPolicyReporter`.
    type CrossOriginEmbedderPolicyReporter: ?Sized + 'static;
    /// `network::mojom::DocumentIsolationPolicyReporter`.
    type DocumentIsolationPolicyReporter: ?Sized + 'static;

    /// `IsMock() const`.
    fn is_mock(&self) -> bool;

    /// `Init()`.
    fn init(&self) -> bool;

    /// `EnableSendQueue()`.
    fn enable_send_queue(&self);

    /// `GetNextRoutingID()`.
    fn get_next_routing_id(&self) -> i32;

    /// `AddRoute(int32_t, IPC::Listener*)`.
    fn add_route(&self, routing_id: i32, listener: Weak<Self::IpcListener>);

    /// `RemoveRoute(int32_t)`.
    fn remove_route(&self, routing_id: i32);

    /// `AddObserver(RenderProcessHostObserver*)`.
    fn add_observer(&self, observer: Weak<Self::Observer>);

    /// `RemoveObserver(RenderProcessHostObserver*)`.
    fn remove_observer(&self, observer: Weak<Self::Observer>);

    /// `ShutdownForBadMessage(CrashReportMode)`.
    fn shutdown_for_bad_message(&self, crash_report_mode: CrashReportMode);

    /// `UpdateClientPriority(RenderProcessHostPriorityClient*)`.
    fn update_client_priority(&self, client: Weak<Self::PriorityClient>);

    /// `VisibleClientCount()`.
    fn visible_client_count(&self) -> i32;

    /// `GetFrameDepth()`.
    fn get_frame_depth(&self) -> u32;

    /// `GetIntersectsViewport()`.
    fn get_intersects_viewport(&self) -> bool;

    /// `OnMediaStreamAdded()`.
    fn on_media_stream_added(&self);

    /// `OnMediaStreamRemoved()`.
    fn on_media_stream_removed(&self);

    /// `OnForegroundServiceWorkerAdded()`.
    fn on_foreground_service_worker_added(&self);

    /// `OnForegroundServiceWorkerRemoved()`.
    fn on_foreground_service_worker_removed(&self);

    /// `OnBoostForLoadingAdded()`.
    fn on_boost_for_loading_added(&self);

    /// `OnBoostForLoadingRemoved()`.
    fn on_boost_for_loading_removed(&self);

    /// `OnImmersiveXrSessionStarted()`.
    fn on_immersive_xr_session_started(&self);

    /// `OnImmersiveXrSessionStopped()`.
    fn on_immersive_xr_session_stopped(&self);

    /// `HasImmersiveXrSessionForTesting() const`.
    fn has_immersive_xr_session_for_testing(&self) -> bool;

    /// `IsForTopChromeWebUI() const`.
    fn is_for_top_chrome_web_ui(&self) -> bool;

    /// `ShouldSendGpuChannelEarly() const`.
    fn should_send_gpu_channel_early(&self) -> bool;

    /// `IsForGuestsOnly()`.
    fn is_for_guests_only(&self) -> bool;

    /// `IsPrivileged()`.
    fn is_privileged(&self) -> bool;

    /// `IsJitDisabled()`.
    fn is_jit_disabled(&self) -> bool;

    /// `AreV8OptimizationsDisabled()`.
    fn are_v8_optimizations_disabled(&self) -> bool;

    /// `DisallowV8FeatureFlagOverrides()`.
    fn disallow_v8_feature_flag_overrides(&self) -> bool;

    /// `IsPdf()`.
    fn is_pdf(&self) -> bool;

    /// `GetStoragePartition()`.
    fn get_storage_partition(&self) -> Option<&Self::StoragePartition>;

    /// `Shutdown(int exit_code)`.
    fn shutdown(&self, exit_code: i32) -> bool;

    /// `ShutdownRequested()`.
    fn shutdown_requested(&self) -> bool;

    /// `FastShutdownIfPossible(size_t page_count, bool skip_unload_handlers,
    /// bool ignore_workers, bool ignore_keep_alive, bool
    /// ignore_pending_reuse, bool use_outermost_main_frame_check)`. The C++
    /// defaults are `0` and `false`.
    fn fast_shutdown_if_possible(
        &self,
        page_count: usize,
        skip_unload_handlers: bool,
        ignore_workers: bool,
        ignore_keep_alive: bool,
        ignore_pending_reuse: bool,
        use_outermost_main_frame_check: bool,
    ) -> bool;

    /// `FastShutdownStarted()`.
    fn fast_shutdown_started(&self) -> bool;

    /// `GetProcess() const`.
    fn get_process(&self) -> &Self::Process;

    /// `IsReady()`.
    fn is_ready(&self) -> bool;

    /// `GetBrowserContext()`.
    fn get_browser_context(&self) -> &Self::BrowserContext;

    /// `InSameStoragePartition(StoragePartition*)`.
    fn in_same_storage_partition(&self, partition: &Self::StoragePartition) -> bool;

    /// `GetID() const`.
    fn get_id(&self) -> ChildProcessId;

    /// `GetDeprecatedID() const`.
    fn get_deprecated_id(&self) -> i32;

    /// `GetSafeRef() const`. A `base::SafeRef` is never null, and a `Weak`
    /// may be dangling, so callers upgrade it and check.
    fn get_safe_ref(&self) -> Weak<Self>
    where
        Self: Sized;

    /// `IsInitializedAndNotDead()`.
    fn is_initialized_and_not_dead(&self) -> bool;

    /// `IsDeletingSoon()`.
    fn is_deleting_soon(&self) -> bool;

    /// `GetChannel()`.
    fn get_channel(&self) -> Option<&Self::ChannelProxy>;

    /// `CreateBlockedHandle()`.
    fn create_blocked_handle(&self) -> ScopedClosureRunner;

    /// `IsBlocked()`.
    fn is_blocked(&self) -> bool;

    /// `RegisterBlockStateChangedCallback(const BlockStateChangedCallback&)`.
    /// The callback is a `RepeatingCallback<void(bool)>`.
    fn register_block_state_changed_callback(
        &self,
        callback: Rc<dyn Fn(bool)>,
    ) -> CallbackListSubscription;

    /// `Cleanup()`.
    fn cleanup(&self);

    /// `AddPendingView()`.
    fn add_pending_view(&self);

    /// `RemovePendingView()`.
    fn remove_pending_view(&self);

    /// `AddPriorityClient(RenderProcessHostPriorityClient*)`.
    fn add_priority_client(&self, priority_client: Weak<Self::PriorityClient>);

    /// `RemovePriorityClient(RenderProcessHostPriorityClient*)`.
    fn remove_priority_client(&self, priority_client: Weak<Self::PriorityClient>);

    /// `SetPriorityOverride(base::Process::Priority)`.
    fn set_priority_override(&self, priority: Self::ProcessPriority);

    /// `HasPriorityOverride()`.
    fn has_priority_override(&self) -> bool;

    /// `ClearPriorityOverride()`.
    fn clear_priority_override(&self);

    /// `PauseSocketManagerForRenderFrameHost(const GlobalRenderFrameHostId&)`.
    fn pause_socket_manager_for_render_frame_host(
        &self,
        render_frame_host_id: GlobalRenderFrameHostId,
    );

    /// `ResumeSocketManagerForRenderFrameHost(const GlobalRenderFrameHostId&)`.
    fn resume_socket_manager_for_render_frame_host(
        &self,
        render_frame_host_id: GlobalRenderFrameHostId,
    );

    /// `SetSuddenTerminationAllowed(bool)`.
    fn set_sudden_termination_allowed(&self, allowed: bool);

    /// `GetChildProcessIdleTime()`.
    fn get_child_process_idle_time(&self) -> TimeDelta;

    /// `FilterURL(bool empty_allowed, GURL* url)`.
    fn filter_url(&self, empty_allowed: bool, url: &mut GURL) -> FilterUrlResult;

    /// `EnableAudioDebugRecordings(const base::FilePath&)`.
    fn enable_audio_debug_recordings(&self, file: &Path);

    /// `DisableAudioDebugRecordings()`.
    fn disable_audio_debug_recordings(&self);

    /// `StartRtpDump(bool incoming, bool outgoing, WebRtcRtpPacketCallback)`.
    /// The packet callback is a `RepeatingCallback` that gets the header
    /// bytes (`HeapArray<uint8_t>`), the packet length and the direction. The
    /// result is the `OnceCallback` that stops the dump.
    fn start_rtp_dump(
        &self,
        incoming: bool,
        outgoing: bool,
        packet_callback: Rc<dyn Fn(Vec<u8>, usize, bool)>,
    ) -> Box<dyn FnOnce(bool, bool)>;

    /// `BindReceiver(mojo::GenericPendingReceiver)`.
    fn bind_receiver(&self, receiver: Self::GenericPendingReceiver);

    /// `TakeMetricsAllocator()`.
    fn take_metrics_allocator(&self) -> Option<Box<Self::PersistentMemoryAllocator>>;

    /// `GetLastInitTime()`.
    fn get_last_init_time(&self) -> &TimeTicks;

    /// `GetPriority() const`.
    fn get_priority(&self) -> Self::ProcessPriority;

    /// `GetProcessLaunchedTime() const`.
    fn get_process_launched_time(&self) -> TimeTicks;

    /// `GetStartupTimings() const`.
    fn get_startup_timings(&self) -> &StartupTimings;

    /// `GetKeepAliveDurations() const`.
    fn get_keep_alive_durations(&self) -> String;

    /// `GetShutdownDelayRefCount() const`.
    fn get_shutdown_delay_ref_count(&self) -> usize;

    /// `GetRenderFrameHostCount() const`.
    fn get_render_frame_host_count(&self) -> i32;

    /// `ForEachRenderFrameHost(base::FunctionRef<void(RenderFrameHost*)>)`.
    fn for_each_render_frame_host(&self, on_frame: &mut dyn FnMut(&Self::RenderFrameHost));

    /// `RegisterRenderFrameHost(const GlobalRenderFrameHostId&, bool)`.
    fn register_render_frame_host(
        &self,
        render_frame_host_id: GlobalRenderFrameHostId,
        is_outermost_main_frame: bool,
    );

    /// `UnregisterRenderFrameHost(const GlobalRenderFrameHostId&, bool)`.
    fn unregister_render_frame_host(
        &self,
        render_frame_host_id: GlobalRenderFrameHostId,
        is_outermost_main_frame: bool,
    );

    /// `GrantRendererProcessCapability(blink::RendererProcessCapability)`.
    fn grant_renderer_process_capability(&self, capability: Self::RendererProcessCapability);

    /// `IncrementWorkerRefCount()`.
    fn increment_worker_ref_count(&self);

    /// `DecrementWorkerRefCount()`.
    fn decrement_worker_ref_count(&self);

    /// `IncrementPendingReuseRefCount()`.
    fn increment_pending_reuse_ref_count(&self);

    /// `DecrementPendingReuseRefCount()`.
    fn decrement_pending_reuse_ref_count(&self);

    /// `GetPendingReuseRefCountForTesting() const`.
    fn get_pending_reuse_ref_count_for_testing(&self) -> i32;

    /// `DisableRefCounts()`.
    fn disable_ref_counts(&self);

    /// `AreRefCountsDisabled()`.
    fn are_ref_counts_disabled(&self) -> bool;

    /// `GetRendererInterface()`.
    fn get_renderer_interface(&self) -> Option<&Self::RendererInterface>;

    /// `GetRendererVariationsConfiguration()`.
    fn get_renderer_variations_configuration(
        &self,
    ) -> Option<&Self::RendererVariationsConfiguration>;

    /// `MayReuseHost()`.
    fn may_reuse_host(&self) -> bool;

    /// `IsUnused()`.
    fn is_unused(&self) -> bool;

    /// `SetIsUsed()`.
    fn set_is_used(&self);

    /// `HostHasNotBeenUsed()`.
    fn host_has_not_been_used(&self) -> bool;

    /// `IsSpare() const`.
    fn is_spare(&self) -> bool;

    /// `SetProcessLock(const ProcessLock&)`.
    fn set_process_lock(&self, process_lock: &Self::ProcessLock);

    /// `GetProcessLock() const`.
    fn get_process_lock(&self) -> Self::ProcessLock;

    /// `IsProcessLockedToSiteForTesting()`.
    fn is_process_locked_to_site_for_testing(&self) -> bool;

    /// `DelayProcessShutdown(const base::TimeDelta&, const base::TimeDelta&,
    /// const SiteInfo&)`.
    fn delay_process_shutdown(
        &self,
        subframe_shutdown_timeout: &TimeDelta,
        unload_handler_timeout: &TimeDelta,
        site_info: &Self::SiteInfo,
    ) -> ScopedClosureRunner;

    /// `StopTrackingProcessForShutdownDelay()`.
    fn stop_tracking_process_for_shutdown_delay(&self);

    /// `BindCacheStorage(...)`.
    #[allow(clippy::too_many_arguments)]
    fn bind_cache_storage(
        &self,
        cross_origin_embedder_policy: &Self::CrossOriginEmbedderPolicy,
        coep_reporter_remote: PendingRemote<Self::CrossOriginEmbedderPolicyReporter>,
        document_isolation_policy: &Self::DocumentIsolationPolicy,
        dip_reporter_remote: PendingRemote<Self::DocumentIsolationPolicyReporter>,
        bucket_locator: &Self::BucketLocator,
        receiver: PendingReceiver<Self::CacheStorage>,
    );

    /// `BindFileSystemManager(const blink::StorageKey&, ...)`.
    fn bind_file_system_manager(
        &self,
        storage_key: &Self::StorageKey,
        receiver: PendingReceiver<Self::FileSystemManager>,
    );

    /// `BindFileSystemAccessManager(const blink::StorageKey&, ...)`.
    fn bind_file_system_access_manager(
        &self,
        storage_key: &Self::StorageKey,
        receiver: PendingReceiver<Self::FileSystemAccessManager>,
    );

    /// `GetSandboxedFileSystemForBucket(const storage::BucketLocator&, const
    /// std::vector<std::string>&, callback)`.
    fn get_sandboxed_file_system_for_bucket(
        &self,
        bucket_locator: &Self::BucketLocator,
        directory_path_components: &[String],
        callback: Self::GetSandboxedFileSystemCallback,
    );

    /// `BindIndexedDB(const blink::StorageKey&, BucketContext&, ...)`.
    fn bind_indexed_db(
        &self,
        storage_key: &Self::StorageKey,
        bucket_context: &Self::BucketContext,
        receiver: PendingReceiver<Self::IdbFactory>,
    );

    /// `BindBucketManagerHost(base::WeakPtr<BucketContext>, ...)`.
    fn bind_bucket_manager_host(
        &self,
        bucket_context: Weak<Self::BucketContext>,
        receiver: PendingReceiver<Self::BucketManagerHost>,
    );

    /// `BindRestrictedCookieManagerForServiceWorker(const blink::StorageKey&,
    /// ...)`.
    fn bind_restricted_cookie_manager_for_service_worker(
        &self,
        storage_key: &Self::StorageKey,
        receiver: PendingReceiver<Self::RestrictedCookieManager>,
    );

    /// `BindVideoDecodePerfHistory(...)`.
    fn bind_video_decode_perf_history(
        &self,
        receiver: PendingReceiver<Self::VideoDecodePerfHistory>,
    );

    /// `BindQuotaManagerHost(const blink::StorageKey&, ...)`.
    fn bind_quota_manager_host(
        &self,
        storage_key: &Self::StorageKey,
        receiver: PendingReceiver<Self::QuotaManagerHost>,
    );

    /// `CreateLockManager(const blink::StorageKey&, ...)`.
    fn create_lock_manager(
        &self,
        storage_key: &Self::StorageKey,
        receiver: PendingReceiver<Self::LockManager>,
    );

    /// `CreatePermissionService(const url::Origin&, ...)`.
    fn create_permission_service(
        &self,
        origin: &Origin,
        receiver: PendingReceiver<Self::PermissionService>,
    );

    /// `CreatePaymentManagerForOrigin(const url::Origin&, ...)`.
    fn create_payment_manager_for_origin(
        &self,
        origin: &Origin,
        receiver: PendingReceiver<Self::PaymentManager>,
    );

    /// `CreateNotificationService(GlobalRenderFrameHostId, NotificationServiceCreatorType,
    /// const blink::StorageKey&, ...)`.
    fn create_notification_service(
        &self,
        rfh_id: GlobalRenderFrameHostId,
        creator_type: NotificationServiceCreatorType,
        storage_key: &Self::StorageKey,
        receiver: PendingReceiver<Self::NotificationService>,
    );

    /// `CreateOOPVideoDecoder(...)`, when out-of-process video decoding is
    /// built in.
    fn create_oop_video_decoder(&self, receiver: PendingReceiver<Self::VideoDecoder>);

    /// `GetActiveViewCount()`. Declared here; defined in
    /// `render_process_host.cc`, which is not in this slice.
    fn get_active_view_count(&self) -> usize;

    /// `GetWebExposedIsolationLevel()`. Declared here; defined in
    /// `render_process_host.cc`, which is not in this slice.
    fn get_web_exposed_isolation_level(&self) -> WebExposedIsolationLevel;

    /// `PostTaskWhenProcessIsReady(base::OnceClosure)`. Declared here; defined
    /// in `render_process_host.cc`, which is not in this slice.
    fn post_task_when_process_is_ready(&self, task: Box<dyn FnOnce()>);

    /// `CrashHungProcess()`.
    fn crash_hung_process(&self) {}

    /// `GetUnresponsiveDocumentJavascriptCallStack() const`.
    fn get_unresponsive_document_javascript_call_stack(&self) -> &str;

    /// `GetUnresponsiveDocumentToken() const`.
    fn get_unresponsive_document_token(&self) -> &Self::LocalFrameToken;

    /// `GetCrashMemoryMetrics() const`.
    fn get_crash_memory_metrics(&self) -> Option<Self::OomInterventionMetrics>;

    /// `GetInfoForBrowserContextDestructionCrashReporting()`.
    fn get_info_for_browser_context_destruction_crash_reporting(&self) -> String;

    /// `WriteIntoTrace(perfetto::TracedProto<TraceProto>) const`.
    fn write_into_trace(&self, proto: Self::TracedProto);

    /// `DumpProfilingData(base::OnceClosure)`, when clang profiling is inside
    /// the sandbox. The C++ body is empty.
    fn dump_profiling_data(&self, _callback: Box<dyn FnOnce()>) {}

    /// `ReinitializeLogging(uint32_t, base::ScopedFD)`, for ChromeOS.
    fn reinitialize_logging(&self, logging_dest: u32, log_file_descriptor: Self::ScopedFd);

    /// `SetBatterySaverMode(bool)`.
    fn set_battery_saver_mode(&self, battery_saver_mode_enabled: bool);

    /// `GetPrivateMemoryFootprint()`.
    fn get_private_memory_footprint(&self) -> u64;

    /// `IsOnlyHostingPrerenderedFramesOrEmpty()`.
    fn is_only_hosting_prerendered_frames_or_empty(&self) -> bool;

    /// `HasLoadingFrames() const`.
    fn has_loading_frames(&self) -> bool;

    /// `run_renderer_in_process()`.
    fn run_renderer_in_process() -> bool
    where
        Self: Sized;

    /// `SetRunRendererInProcess(bool)`.
    fn set_run_renderer_in_process(value: bool)
    where
        Self: Sized;

    /// `ShutDownInProcessRenderer()`.
    fn shut_down_in_process_renderer()
    where
        Self: Sized;

    /// `AllHostsIterator()`. The C++ iterator over the `IDMap` is a list of the
    /// hosts that are still alive.
    fn all_hosts_iterator() -> Vec<Weak<Self>>
    where
        Self: Sized;

    /// `FromID(ChildProcessId)`.
    fn from_id(render_process_id: ChildProcessId) -> Option<Weak<Self>>
    where
        Self: Sized;

    /// `FromID(int)`: the same lookup with a raw ID, as the second C++
    /// overload.
    fn from_raw_id(render_process_id: i32) -> Option<Weak<Self>>
    where
        Self: Sized;

    /// `FromRendererInstanceId(const base::Token&)`.
    fn from_renderer_instance_id(instance_id: &Token) -> Option<Weak<Self>>
    where
        Self: Sized;

    /// `IsProcessLimitReached()`.
    fn is_process_limit_reached() -> bool
    where
        Self: Sized;

    /// `SetMaxRendererProcessCount(size_t)`.
    fn set_max_renderer_process_count(count: usize)
    where
        Self: Sized;

    /// `GetMaxRendererProcessCount()`.
    fn get_max_renderer_process_count() -> usize
    where
        Self: Sized;

    /// `GetCurrentRenderProcessCountForTesting(RenderProcessCountMode)`. The
    /// C++ default is `kIncludePrerenderOnlyOrEmptyProcess`.
    fn get_current_render_process_count_for_testing(mode: RenderProcessCountMode) -> i32
    where
        Self: Sized;

    /// `InterceptBindHostReceiverForTesting(BindHostReceiverInterceptor)`.
    fn intercept_bind_host_receiver_for_testing(
        callback: BindHostReceiverInterceptor<Self::GenericPendingReceiver>,
    ) where
        Self: Sized;
}
