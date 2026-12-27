// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/public/browser/browser_context.h` and the methods of
//! `content/browser/browser_context.cc` that the header declares.
//!
//! `BrowserContext` is a trait. The C++ class has three kinds of members:
//!
//! - Pure virtual methods, which the embedder implements. They are required
//!   methods, and the objects that they return are associated types, since
//!   the embedder defines them.
//! - Virtual methods with a default body, which are provided methods that
//!   the implementor may override.
//! - Non-virtual methods. They forward to the private `BrowserContextImpl`,
//!   or use other classes. The forwarding calls are required methods named
//!   `impl_*`, and the logic of each method is a provided method.
//!
//! The types of the other slices (download manager, permission controller,
//! storage partition, prefetch service and so on) have no crate, or come
//! from a crate that depends on this one. They are associated types, and
//! the small traits in this module give the calls that the class makes on
//! them.

use chromium_base::feature::Feature;
use chromium_base::time::TimeDelta;
use chromium_base::token::UnguessableToken;
use content_public_s1::content_features::PREFETCH_REQUEST_STATUS_LISTENER_ASYNC;
use content_public_s1::pre_prefetch_handle::PrePrefetchHandle;
use content_public_s1::prefetch_handle::PrefetchHandle;
use content_public_s1::prefetch_priority::PrefetchPriority;
use content_public_s1::prefetch_request_status_listener::PrefetchRequestStatusListener;
use content_public_s1::preload_pipeline_info::PreloadPipelineInfo;
use content_public_s1::zoom_level_delegate::ZoomLevelDelegate;
use net_base_s1::schemeful_site::SchemefulSite;
use net_http_s1::http_request_headers::HttpRequestHeaders;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use url_s2::gurl::GURL;

/// `content::StoragePartitionConfig`, the part that this port uses.
pub trait StoragePartitionConfigInfo {
    /// `in_memory()`: whether the partition is only kept in memory.
    fn in_memory(&self) -> bool;
}

/// `content::StoragePartition`, the calls that `BrowserContext` makes on it.
pub trait StoragePartition {
    /// The `network::SharedURLLoaderFactory` of the embedder.
    type SharedUrlLoaderFactory: ?Sized;
    /// The `leveldb_proto::ProtoDatabaseProvider` of the embedder.
    type ProtoDatabaseProvider: ?Sized;

    /// `set_is_guest()` of `StoragePartitionImpl`, for a `<webview>` guest.
    fn set_is_guest(&self);

    /// `GetURLLoaderFactoryForBrowserProcess()`.
    fn get_url_loader_factory_for_browser_process(&self) -> Rc<Self::SharedUrlLoaderFactory>;

    /// `GetCookieManagerForBrowserProcess()->SetForceKeepSessionState()`.
    fn set_force_keep_session_state_for_cookies(&self);

    /// `GetDOMStorageContext()->SetForceKeepSessionState()`.
    fn set_force_keep_session_state_for_dom_storage(&self);

    /// `GetIndexedDBControl().SetForceKeepSessionState()`.
    fn set_force_keep_session_state_for_indexed_db(&self);

    /// `GetProtoDatabaseProvider()`. `None` when the C++ returns null.
    fn get_proto_database_provider(&self) -> Option<&Self::ProtoDatabaseProvider>;
}

/// `content::SiteInstance`, the calls that `GetStoragePartition(SiteInstance*)`
/// makes on it.
pub trait SiteInstanceStoragePartition {
    /// The storage partition config of the site instance.
    type StoragePartitionConfig;

    /// The address of `GetBrowserContext()`. It is compared with the address
    /// of the browser context, as `CHECK_EQ` does.
    fn browser_context_address(&self) -> *const ();

    /// `GetSecurityPrincipal().GetStoragePartitionConfig()`.
    fn get_storage_partition_config(&self) -> Self::StoragePartitionConfig;

    /// `GetSecurityPrincipal().IsGuest()`.
    fn is_guest(&self) -> bool;
}

/// `ScopedFile`, the part that `CreateTempFileBackedBlob` checks.
pub trait ScopedFileInfo {
    /// `path().empty()`.
    fn path_is_empty(&self) -> bool;
}

/// `ChromeBlobStorageContext`, the calls that `BrowserContext` makes on it.
pub trait ChromeBlobStorageContextApi {
    /// `storage::BlobStorageContext`.
    type BlobStorageContext: ?Sized;
    /// `content::BlobHandle`.
    type BlobHandle;
    /// `storage::ScopedFile`.
    type ScopedFile: ScopedFileInfo;

    /// `context()`, which is `blob_context->context()`, as a weak pointer.
    fn context(&self) -> Weak<Self::BlobStorageContext>;

    /// `CreateMemoryBackedBlob`, which runs on the IO thread. The callback
    /// gets the handle, or `None` where the C++ gets a null `unique_ptr`. As
    /// with `PostTaskAndReplyWithResult`, the implementation calls `callback`
    /// later, on the sequence of the caller, and never inside this call.
    fn create_memory_backed_blob(
        &self,
        data: Rc<[u8]>,
        content_type: String,
        callback: BlobCallback<Self::BlobHandle>,
    );

    /// `CreateTempFileBackedBlob`, which runs on the IO thread. The callback
    /// is called later, on the sequence of the caller, as for
    /// `create_memory_backed_blob`.
    fn create_temp_file_backed_blob(
        &self,
        file: Self::ScopedFile,
        size: i64,
        content_type: String,
        callback: BlobCallback<Self::BlobHandle>,
    );
}

/// `BrowserContext::BlobCallback`: gets the blob handle, or `None` where the
/// C++ gets a null `unique_ptr`.
pub type BlobCallback<H> = Box<dyn FnOnce(Option<Box<H>>)>;

/// The parameters of `PrefetchRequest::CreateBrowserInitiatedWithoutWebContents`,
/// which `StartBrowserPrefetchRequest` passes on.
pub struct BrowserPrefetchRequest<H> {
    pub url: GURL,
    pub embedder_histogram_suffix: String,
    pub javascript_enabled: bool,
    pub no_vary_search_hint: Option<H>,
    pub priority: Option<PrefetchPriority>,
    pub preload_pipeline_info: Option<Rc<PreloadPipelineInfo>>,
    pub additional_headers: HttpRequestHeaders,
    pub request_status_listener: Option<Box<dyn PrefetchRequestStatusListener>>,
    pub ttl: TimeDelta,
    pub should_append_variations_header: bool,
    pub should_disable_block_until_head_timeout: bool,
    pub should_bypass_http_cache: bool,
}

/// `content::BrowserContext`.
///
/// Implementations are provided by the embedder. The associated types are the
/// embedder's objects and the objects of other slices. Methods that return a
/// pointer that the C++ may return as null return an `Option`.
pub trait BrowserContext {
    /// The `HostZoomMap` type of the zoom level delegate, which the embedder
    /// defines.
    type HostZoomMap;

    /// `content::DownloadManager`.
    type DownloadManager: ?Sized;
    /// `content::DownloadManagerDelegate`.
    type DownloadManagerDelegate: ?Sized;
    /// `content::BrowserPluginGuestManager`.
    type BrowserPluginGuestManager: ?Sized;
    /// `storage::SpecialStoragePolicy`.
    type SpecialStoragePolicy: ?Sized;
    /// `content::PlatformNotificationService`.
    type PlatformNotificationService: ?Sized;
    /// `content::PushMessagingService`.
    type PushMessagingService: ?Sized;
    /// `content::StorageNotificationService`.
    type StorageNotificationService: ?Sized;
    /// `content::SSLHostStateDelegate`.
    type SslHostStateDelegate: ?Sized;
    /// `content::PermissionControllerDelegate`.
    type PermissionControllerDelegate: ?Sized;
    /// `content::ClientHintsControllerDelegate`.
    type ClientHintsControllerDelegate: ?Sized;
    /// `content::BackgroundFetchDelegate`.
    type BackgroundFetchDelegate: ?Sized;
    /// `content::BackgroundSyncController`.
    type BackgroundSyncController: ?Sized;
    /// `content::BrowsingDataRemoverDelegate`.
    type BrowsingDataRemoverDelegate: ?Sized;
    /// `content::FileSystemAccessPermissionContext`.
    type FileSystemAccessPermissionContext: ?Sized;
    /// `content::ContentIndexProvider`.
    type ContentIndexProvider: ?Sized;
    /// `variations::VariationsClient`.
    type VariationsClient: ?Sized;
    /// `content::FederatedIdentityApiPermissionContextDelegate`.
    type FederatedIdentityApiPermissionContextDelegate: ?Sized;
    /// `content::FederatedIdentityAutoReauthnPermissionContextDelegate`.
    type FederatedIdentityAutoReauthnPermissionContextDelegate: ?Sized;
    /// `content::FederatedIdentityPermissionContextDelegate`.
    type FederatedIdentityPermissionContextDelegate: ?Sized;
    /// `content::OriginTrialsControllerDelegate`.
    type OriginTrialsControllerDelegate: ?Sized;
    /// `leveldb_proto::ProtoDatabaseProvider`.
    type ProtoDatabaseProvider: ?Sized;
    /// `download::InProgressDownloadManager`.
    type InProgressDownloadManager: ?Sized;
    /// `media::VideoDecodePerfHistory`.
    type VideoDecodePerfHistory: ?Sized;
    /// `media::VideoDecodeStatsDB`.
    type VideoDecodeStatsDb: ?Sized;
    /// `media::WebrtcVideoPerfHistory`.
    type WebrtcVideoPerfHistory: ?Sized;
    /// `storage::ExternalMountPoints`.
    type ExternalMountPoints: ?Sized;
    /// `content::BrowsingDataRemover`.
    type BrowsingDataRemover: ?Sized;
    /// `content::PermissionController`.
    type PermissionController: ?Sized;
    /// `content::SharedCorsOriginAccessList`.
    type SharedCorsOriginAccessList: ?Sized;
    /// `content::StoragePartitionConfig`.
    type StoragePartitionConfig: StoragePartitionConfigInfo;
    /// `content::StoragePartition`.
    type StoragePartition: StoragePartition<
            SharedUrlLoaderFactory = Self::SharedUrlLoaderFactory,
            ProtoDatabaseProvider = Self::ProtoDatabaseProvider,
        > + ?Sized;
    /// `network::SharedURLLoaderFactory`.
    type SharedUrlLoaderFactory: ?Sized;
    /// `content::SiteInstance`.
    type SiteInstance: SiteInstanceStoragePartition<StoragePartitionConfig = Self::StoragePartitionConfig>
        + ?Sized;
    /// `net::HttpNoVarySearchData`.
    type HttpNoVarySearchData;
    /// `content::BlobHandle`.
    type BlobHandle;
    /// `storage::BlobStorageContext`.
    type BlobStorageContext: ?Sized;
    /// `storage::ScopedFile`.
    type ScopedFile: ScopedFileInfo;
    /// `ChromeBlobStorageContext`.
    type ChromeBlobStorageContext: ChromeBlobStorageContextApi<
            BlobStorageContext = Self::BlobStorageContext,
            BlobHandle = Self::BlobHandle,
            ScopedFile = Self::ScopedFile,
        > + 'static;
    /// `blink::mojom::PushEventStatus`.
    type PushEventStatus;
    /// `blink::mojom::PushSubscription`.
    type PushSubscription;

    // ---- Pure virtual methods ------------------------------------------------

    /// `CreateZoomLevelDelegate(const base::FilePath&)`.
    fn create_zoom_level_delegate(
        &self,
        partition_path: &Path,
    ) -> Box<dyn ZoomLevelDelegate<HostZoomMap = Self::HostZoomMap>>;

    /// `GetPath()`: the directory of the profile.
    fn get_path(&self) -> PathBuf;

    /// `IsOffTheRecord()`: whether this is an incognito-like profile.
    fn is_off_the_record(&self) -> bool;

    /// `GetDownloadManagerDelegate()`.
    fn get_download_manager_delegate(&self) -> Option<&Self::DownloadManagerDelegate>;

    /// `GetGuestManager()`.
    fn get_guest_manager(&self) -> Option<&Self::BrowserPluginGuestManager>;

    /// `GetSpecialStoragePolicy()`.
    fn get_special_storage_policy(&self) -> Option<&Self::SpecialStoragePolicy>;

    /// `GetPlatformNotificationService()`.
    fn get_platform_notification_service(&self) -> Option<&Self::PlatformNotificationService>;

    /// `GetPushMessagingService()`.
    fn get_push_messaging_service(&self) -> Option<&Self::PushMessagingService>;

    /// `GetStorageNotificationService()`.
    fn get_storage_notification_service(&self) -> Option<&Self::StorageNotificationService>;

    /// `GetSSLHostStateDelegate()`.
    fn get_ssl_host_state_delegate(&self) -> Option<&Self::SslHostStateDelegate>;

    /// `GetPermissionControllerDelegate()`.
    fn get_permission_controller_delegate(&self) -> Option<&Self::PermissionControllerDelegate>;

    /// `GetClientHintsControllerDelegate()`.
    fn get_client_hints_controller_delegate(&self) -> Option<&Self::ClientHintsControllerDelegate>;

    /// `GetBackgroundFetchDelegate()`.
    fn get_background_fetch_delegate(&self) -> Option<&Self::BackgroundFetchDelegate>;

    /// `GetBackgroundSyncController()`.
    fn get_background_sync_controller(&self) -> Option<&Self::BackgroundSyncController>;

    /// `GetBrowsingDataRemoverDelegate()`.
    fn get_browsing_data_remover_delegate(&self) -> Option<&Self::BrowsingDataRemoverDelegate>;

    /// `GetFederatedIdentityApiPermissionContext()`. The C++ default returns
    /// the object of `impl()->GetFederatedPermissionContext()`, which this
    /// trait cannot reach, so the embedder must return the object.
    fn get_federated_identity_api_permission_context(
        &self,
    ) -> Option<&Self::FederatedIdentityApiPermissionContextDelegate>;

    /// `GetFederatedIdentityAutoReauthnPermissionContext()`. The C++ default
    /// returns the object of `impl()->GetFederatedPermissionContext()`, which
    /// this trait cannot reach, so the embedder must return the object.
    fn get_federated_identity_auto_reauthn_permission_context(
        &self,
    ) -> Option<&Self::FederatedIdentityAutoReauthnPermissionContextDelegate>;

    /// `GetFederatedIdentityPermissionContext()`. The C++ default returns the
    /// object of `impl()->GetFederatedPermissionContext()`, which this trait
    /// cannot reach, so the embedder must return the object.
    fn get_federated_identity_permission_context(
        &self,
    ) -> Option<&Self::FederatedIdentityPermissionContextDelegate>;

    // ---- Virtual methods with a default body ---------------------------------

    /// `GetURLLoaderFactory()`: the factory of the default storage partition.
    /// `None` when there is no such partition.
    fn get_url_loader_factory(&self) -> Option<Rc<Self::SharedUrlLoaderFactory>> {
        self.get_default_storage_partition()
            .map(|partition| partition.get_url_loader_factory_for_browser_process())
    }

    /// `RetrieveInProgressDownloadManager()`.
    fn retrieve_in_progress_download_manager(
        &self,
    ) -> Option<Box<Self::InProgressDownloadManager>> {
        None
    }

    /// `GetFileSystemAccessPermissionContext()`.
    fn get_file_system_access_permission_context(
        &self,
    ) -> Option<&Self::FileSystemAccessPermissionContext> {
        None
    }

    /// `GetContentIndexProvider()`.
    fn get_content_index_provider(&self) -> Option<&Self::ContentIndexProvider> {
        None
    }

    /// `CanUseDiskWhenOffTheRecord()`.
    fn can_use_disk_when_off_the_record(&self) -> bool {
        false
    }

    /// `ShouldClearSessionStorageOnStartup()`.
    fn should_clear_session_storage_on_startup(&self) -> bool {
        false
    }

    /// `GetVariationsClient()`.
    fn get_variations_client(&self) -> Option<&Self::VariationsClient> {
        None
    }

    /// `CreateVideoDecodePerfHistory()`: keeps the statistics in memory for
    /// off-the-record contexts, and in the profile directory otherwise.
    fn create_video_decode_perf_history(&self) -> Box<Self::VideoDecodePerfHistory> {
        let stats_db = if self.is_off_the_record() || self.media_capabilities_db_in_memory_param() {
            self.new_in_memory_video_decode_stats_db()
        } else {
            let default_partition = self.get_default_storage_partition();
            let db_provider =
                default_partition.and_then(|partition| partition.get_proto_database_provider());
            let path = self.get_path().join("VideoDecodeStats");
            self.new_video_decode_stats_db_at(&path, db_provider)
        };
        self.new_video_decode_perf_history(stats_db)
    }

    /// `GetOriginTrialsControllerDelegate()`.
    fn get_origin_trials_controller_delegate(
        &self,
    ) -> Option<&Self::OriginTrialsControllerDelegate> {
        None
    }

    /// `TakeDefaultProtoDatabaseProvider()`.
    fn take_default_proto_database_provider(&self) -> Option<Box<Self::ProtoDatabaseProvider>> {
        None
    }

    /// `UniqueId()`, which the embedder may override.
    fn unique_id(&self) -> &str {
        self.impl_unique_id()
    }

    // ---- Calls that the C++ makes on the private BrowserContextImpl ----------

    /// `impl()->GetDownloadManager()`.
    fn impl_download_manager(&self) -> Option<&Self::DownloadManager>;

    /// `impl()->GetMountPoints()`.
    fn impl_mount_points(&self) -> Option<&Self::ExternalMountPoints>;

    /// `impl()->GetBrowsingDataRemover()`.
    fn impl_browsing_data_remover(&self) -> Option<&Self::BrowsingDataRemover>;

    /// `impl()->GetPermissionController()`.
    fn impl_permission_controller(&self) -> Option<&Self::PermissionController>;

    /// `impl()->GetOrCreateStoragePartitionMap()->Get(config, can_create)`.
    fn impl_get_or_create_storage_partition(
        &self,
        config: &Self::StoragePartitionConfig,
        can_create: bool,
    ) -> Option<&Self::StoragePartition>;

    /// Whether `impl()->storage_partition_map()` is not null.
    fn impl_storage_partition_map_loaded(&self) -> bool;

    /// `storage_partition_map()->ForEach(fn)`.
    fn impl_for_each_loaded_storage_partition(&self, f: &mut dyn FnMut(&Self::StoragePartition));

    /// `storage_partition_map()->size()`.
    fn impl_loaded_storage_partition_count(&self) -> usize;

    /// `GetOrCreateStoragePartitionMap()->AsyncObliterate(...)`.
    fn impl_async_obliterate_storage_partition(
        &self,
        partition_domain: &str,
        on_gc_required: Box<dyn FnOnce()>,
        done_callback: Box<dyn FnOnce()>,
    );

    /// `GetOrCreateStoragePartitionMap()->GarbageCollect(...)`.
    fn impl_garbage_collect_storage_partitions(
        &self,
        active_paths: HashSet<PathBuf>,
        done: Box<dyn FnOnce()>,
    );

    /// `impl()->NotifyWillBeDestroyed()`.
    fn impl_notify_will_be_destroyed(&self);

    /// `impl()->SetDownloadManagerForTesting(...)`.
    fn impl_set_download_manager_for_testing(&self, download_manager: Box<Self::DownloadManager>);

    /// `impl()->SetPermissionControllerForTesting(...)`.
    fn impl_set_permission_controller_for_testing(
        &self,
        permission_controller: Box<Self::PermissionController>,
    );

    /// `impl()->shared_cors_origin_access_list()`.
    fn impl_shared_cors_origin_access_list(&self) -> Option<&Self::SharedCorsOriginAccessList>;

    /// `impl()->ShutdownStoragePartitions()`.
    fn impl_shutdown_storage_partitions(&self);

    /// `impl()->ShutdownStarted()`.
    fn impl_shutdown_started(&self) -> bool;

    /// `impl()->UniqueId()`.
    fn impl_unique_id(&self) -> &str;

    /// `impl()->UniqueToken()`.
    fn impl_unique_token(&self) -> &UnguessableToken;

    /// `impl()->GetVideoDecodePerfHistory()`.
    fn impl_video_decode_perf_history(&self) -> Option<&Self::VideoDecodePerfHistory>;

    /// `impl()->GetWebrtcVideoPerfHistory()`.
    fn impl_webrtc_video_perf_history(&self) -> Option<&Self::WebrtcVideoPerfHistory>;

    /// `impl()->SetSitesForEmbedderShard(sites)`. `sites` is the sorted,
    /// unique list of the `base::flat_set`.
    fn impl_set_sites_for_embedder_shard(&self, sites: &[SchemefulSite]);

    /// `impl()->CanSetSitesForEmbedderShard()`.
    fn impl_can_set_sites_for_embedder_shard(&self) -> bool;

    /// `impl()->EnablePartialSiteIsolation()`.
    fn impl_enable_partial_site_isolation(&self);

    /// `impl()->CanEnablePartialSiteIsolation()`.
    fn impl_can_enable_partial_site_isolation(&self) -> bool;

    // ---- Calls on other classes that the C++ makes ---------------------------

    /// `StoragePartitionConfig::CreateDefault(this)`.
    fn default_storage_partition_config(&self) -> Self::StoragePartitionConfig;

    /// `SiteInfo::GetStoragePartitionConfigForUrl(this, url)`.
    fn storage_partition_config_for_url(&self, url: &GURL) -> Self::StoragePartitionConfig;

    /// `BrowserContextImpl::From(this)->GetPrefetchService() != nullptr`.
    fn prefetch_service_available(&self) -> bool;

    /// `PrefetchRequest::CreateBrowserInitiatedWithoutWebContents(...)` and
    /// `AddPrefetchRequestWithHandle(...)`.
    fn add_browser_prefetch_request(
        &self,
        request: BrowserPrefetchRequest<Self::HttpNoVarySearchData>,
    ) -> Box<dyn PrefetchHandle>;

    /// `AddPrefetchRequestFromPrePrefetch(handle)`.
    fn add_prefetch_request_from_pre_prefetch(
        &self,
        pre_prefetch_handle: Box<dyn PrePrefetchHandle>,
    ) -> Box<dyn PrefetchHandle>;

    /// `GetPrefetchServiceDelegate()->SetAcceptLanguageHeader(header)`.
    fn set_prefetch_accept_language_header(&self, accept_language_header: String);

    /// `IsPrefetchDuplicate(url, no_vary_search_hint)` of the prefetch service.
    fn prefetch_service_is_duplicate(
        &self,
        url: &GURL,
        no_vary_search_hint: Option<&Self::HttpNoVarySearchData>,
    ) -> bool;

    /// `base::FeatureList::IsEnabled(feature)`.
    fn is_feature_enabled(&self, feature: &Feature) -> bool;

    /// Posts a task to the current sequence, as
    /// `SequencedTaskRunner::GetCurrentDefault()->PostTask()` does.
    fn post_to_current_sequence(&self, task: Box<dyn FnOnce()>);

    /// `base::GetFieldTrialParamByFeatureAsBool(media::kMediaCapabilitiesWithParameters,
    /// "db_in_memory", false)`.
    fn media_capabilities_db_in_memory_param(&self) -> bool;

    /// `std::make_unique<media::InMemoryVideoDecodeStatsDBImpl>()`.
    fn new_in_memory_video_decode_stats_db(&self) -> Box<Self::VideoDecodeStatsDb>;

    /// `media::VideoDecodeStatsDBImpl::Create(path, db_provider)`.
    fn new_video_decode_stats_db_at(
        &self,
        path: &Path,
        db_provider: Option<&Self::ProtoDatabaseProvider>,
    ) -> Box<Self::VideoDecodeStatsDb>;

    /// `std::make_unique<media::VideoDecodePerfHistory>(stats_db)`.
    fn new_video_decode_perf_history(
        &self,
        stats_db: Box<Self::VideoDecodeStatsDb>,
    ) -> Box<Self::VideoDecodePerfHistory>;

    /// `ChromeBlobStorageContext::GetFor(this)`.
    fn chrome_blob_storage_context(&self) -> Rc<Self::ChromeBlobStorageContext>;

    /// `PushMessagingRouter::DeliverMessage(this, ...)`.
    fn push_messaging_router_deliver_message(
        &self,
        origin: &GURL,
        service_worker_registration_id: i64,
        message_id: &str,
        payload: Option<String>,
        record_network_requests: bool,
        callback: Box<dyn FnOnce(Self::PushEventStatus)>,
    );

    /// `PushMessagingRouter::FireSubscriptionChangeEvent(this, ...)`.
    fn push_messaging_router_fire_subscription_change_event(
        &self,
        origin: &GURL,
        service_worker_registration_id: i64,
        new_subscription: Box<Self::PushSubscription>,
        old_subscription: Box<Self::PushSubscription>,
        callback: Box<dyn FnOnce(Self::PushEventStatus)>,
    );

    // ---- Non-virtual methods -------------------------------------------------

    /// `GetDownloadManager()`. The C++ checks it runs on the UI thread, which
    /// is left out.
    fn get_download_manager(&self) -> Option<&Self::DownloadManager> {
        self.impl_download_manager()
    }

    /// `GetMountPoints()`.
    fn get_mount_points(&self) -> Option<&Self::ExternalMountPoints> {
        self.impl_mount_points()
    }

    /// `GetBrowsingDataRemover()`.
    fn get_browsing_data_remover(&self) -> Option<&Self::BrowsingDataRemover> {
        self.impl_browsing_data_remover()
    }

    /// `GetPermissionController()`.
    fn get_permission_controller(&self) -> Option<&Self::PermissionController> {
        self.impl_permission_controller()
    }

    /// `GetStoragePartition(SiteInstance* site_instance, bool can_create)`.
    ///
    /// A site instance of another browser context is a programming error:
    /// the C++ `CHECK_EQ` panics, and so does this method.
    ///
    /// # Panics
    ///
    /// Panics when the site instance belongs to another browser context.
    fn get_storage_partition_for_site_instance(
        &self,
        site_instance: Option<&Self::SiteInstance>,
        can_create: bool,
    ) -> Option<&Self::StoragePartition> {
        let config = match site_instance {
            Some(site) => {
                assert_eq!(
                    site.browser_context_address(),
                    (self as *const Self).cast::<()>(),
                    "site instance belongs to another browser context"
                );
                site.get_storage_partition_config()
            }
            None => self.default_storage_partition_config(),
        };
        let partition = self.get_storage_partition(&config, can_create);
        if let (Some(partition), Some(site)) = (partition, site_instance) {
            if site.is_guest() {
                // Consulted when a service worker starts in this partition, so
                // that the guest's config is used for the worker's process.
                partition.set_is_guest();
            }
        }
        partition
    }

    /// `GetStoragePartition(const StoragePartitionConfig&, bool can_create)`.
    ///
    /// # Panics
    ///
    /// Panics when the context is off the record and the config is not in
    /// memory, as the C++ `CHECK` does.
    fn get_storage_partition(
        &self,
        storage_partition_config: &Self::StoragePartitionConfig,
        can_create: bool,
    ) -> Option<&Self::StoragePartition> {
        if self.is_off_the_record() {
            // An off the record profile MUST only use in memory storage partitions.
            assert!(storage_partition_config.in_memory());
        }
        self.impl_get_or_create_storage_partition(storage_partition_config, can_create)
    }

    /// `GetStoragePartitionForUrl(const GURL& url, bool can_create)`.
    fn get_storage_partition_for_url(
        &self,
        url: &GURL,
        can_create: bool,
    ) -> Option<&Self::StoragePartition> {
        let config = self.storage_partition_config_for_url(url);
        self.get_storage_partition(&config, can_create)
    }

    /// `ForEachLoadedStoragePartition(fn)`.
    fn for_each_loaded_storage_partition(&self, f: &mut dyn FnMut(&Self::StoragePartition)) {
        if !self.impl_storage_partition_map_loaded() {
            return;
        }
        self.impl_for_each_loaded_storage_partition(f);
    }

    /// `GetLoadedStoragePartitionCount()`.
    fn get_loaded_storage_partition_count(&self) -> usize {
        if !self.impl_storage_partition_map_loaded() {
            return 0;
        }
        self.impl_loaded_storage_partition_count()
    }

    /// `AsyncObliterateStoragePartition(...)`.
    fn async_obliterate_storage_partition(
        &self,
        partition_domain: &str,
        on_gc_required: Box<dyn FnOnce()>,
        done_callback: Box<dyn FnOnce()>,
    ) {
        self.impl_async_obliterate_storage_partition(
            partition_domain,
            on_gc_required,
            done_callback,
        );
    }

    /// `GarbageCollectStoragePartitions(active_paths, done)`.
    fn garbage_collect_storage_partitions(
        &self,
        active_paths: HashSet<PathBuf>,
        done: Box<dyn FnOnce()>,
    ) {
        self.impl_garbage_collect_storage_partitions(active_paths, done);
    }

    /// `GetDefaultStoragePartition()`.
    fn get_default_storage_partition(&self) -> Option<&Self::StoragePartition> {
        let config = self.default_storage_partition_config();
        self.get_storage_partition(&config, true)
    }

    /// `StartBrowserPrefetchRequest(...)`. When there is no prefetch service,
    /// the listener is told that the start failed, as a task if the
    /// `PrefetchRequestStatusListenerAsync` feature is on.
    fn start_browser_prefetch_request(
        &self,
        request: BrowserPrefetchRequest<Self::HttpNoVarySearchData>,
    ) -> Option<Box<dyn PrefetchHandle>> {
        if self.prefetch_service_available() {
            return Some(self.add_browser_prefetch_request(request));
        }
        if let Some(listener) = request.request_status_listener {
            if self.is_feature_enabled(&PREFETCH_REQUEST_STATUS_LISTENER_ASYNC) {
                self.post_to_current_sequence(Box::new(move || {
                    listener.on_prefetch_start_failed_generic();
                }));
            } else {
                listener.on_prefetch_start_failed_generic();
            }
        }
        None
    }

    /// `StartPrefetchFromPrePrefetch(pre_prefetch_handle)`.
    fn start_prefetch_from_pre_prefetch(
        &self,
        pre_prefetch_handle: Box<dyn PrePrefetchHandle>,
    ) -> Option<Box<dyn PrefetchHandle>> {
        if !self.prefetch_service_available() {
            return None;
        }
        Some(self.add_prefetch_request_from_pre_prefetch(pre_prefetch_handle))
    }

    /// `UpdatePrefetchServiceDelegateAcceptLanguageHeader(header)`.
    fn update_prefetch_service_delegate_accept_language_header(
        &self,
        accept_language_header: String,
    ) {
        if !self.prefetch_service_available() {
            return;
        }
        self.set_prefetch_accept_language_header(accept_language_header);
    }

    /// `IsPrefetchDuplicate(url, no_vary_search_hint)`. `false` when there is no
    /// prefetch service.
    fn is_prefetch_duplicate(
        &self,
        url: &GURL,
        no_vary_search_hint: Option<&Self::HttpNoVarySearchData>,
    ) -> bool {
        if !self.prefetch_service_available() {
            return false;
        }
        self.prefetch_service_is_duplicate(url, no_vary_search_hint)
    }

    /// `CreateMemoryBackedBlob(data, content_type, callback)`. The data is
    /// never null here: `Rc<[u8]>` cannot be null, where the C++ `CHECK`s it.
    fn create_memory_backed_blob(
        &self,
        data: Rc<[u8]>,
        content_type: &str,
        callback: BlobCallback<Self::BlobHandle>,
    ) {
        let blob_context = self.chrome_blob_storage_context();
        blob_context.create_memory_backed_blob(data, content_type.to_string(), callback);
    }

    /// `CreateTempFileBackedBlob(file, size, content_type, callback)`.
    ///
    /// # Panics
    ///
    /// Panics when the file has no path or `size` is not positive, as the C++
    /// `CHECK`s do. `size` is the value of `base::ByteSize`.
    fn create_temp_file_backed_blob(
        &self,
        file: Self::ScopedFile,
        size: i64,
        content_type: &str,
        callback: BlobCallback<Self::BlobHandle>,
    ) {
        assert!(!file.path_is_empty());
        assert!(size > 0);
        let blob_context = self.chrome_blob_storage_context();
        blob_context.create_temp_file_backed_blob(file, size, content_type.to_string(), callback);
    }

    /// `GetBlobStorageContext()`: a getter that returns the weak pointer of the
    /// blob storage context. It keeps the chrome blob context alive.
    fn get_blob_storage_context(&self) -> Rc<dyn Fn() -> Weak<Self::BlobStorageContext>> {
        let chrome_blob_context = self.chrome_blob_storage_context();
        Rc::new(move || chrome_blob_context.context())
    }

    /// `DeliverPushMessage(...)`.
    fn deliver_push_message(
        &self,
        origin: &GURL,
        service_worker_registration_id: i64,
        message_id: &str,
        payload: Option<String>,
        record_network_requests: bool,
        callback: Box<dyn FnOnce(Self::PushEventStatus)>,
    ) {
        self.push_messaging_router_deliver_message(
            origin,
            service_worker_registration_id,
            message_id,
            payload,
            record_network_requests,
            callback,
        );
    }

    /// `FirePushSubscriptionChangeEvent(...)`.
    fn fire_push_subscription_change_event(
        &self,
        origin: &GURL,
        service_worker_registration_id: i64,
        new_subscription: Box<Self::PushSubscription>,
        old_subscription: Box<Self::PushSubscription>,
        callback: Box<dyn FnOnce(Self::PushEventStatus)>,
    ) {
        self.push_messaging_router_fire_subscription_change_event(
            origin,
            service_worker_registration_id,
            new_subscription,
            old_subscription,
            callback,
        );
    }

    /// `NotifyWillBeDestroyed()`.
    fn notify_will_be_destroyed(&self) {
        self.impl_notify_will_be_destroyed();
    }

    /// `EnsureResourceContextInitialized()`: touching the default storage
    /// partition is enough to initialize the resource context.
    fn ensure_resource_context_initialized(&self) {
        let _ = self.get_default_storage_partition();
    }

    /// `SaveSessionState()`: the default partition keeps its session state.
    /// Nothing is done when there is no default partition.
    fn save_session_state(&self) {
        if let Some(partition) = self.get_default_storage_partition() {
            partition.set_force_keep_session_state_for_cookies();
            partition.set_force_keep_session_state_for_dom_storage();
            partition.set_force_keep_session_state_for_indexed_db();
        }
    }

    /// `SetDownloadManagerForTesting(download_manager)`.
    fn set_download_manager_for_testing(&self, download_manager: Box<Self::DownloadManager>) {
        self.impl_set_download_manager_for_testing(download_manager);
    }

    /// `SetPermissionControllerForTesting(permission_controller)`. The argument
    /// is never null, so the C++ `CHECK` has no counterpart.
    fn set_permission_controller_for_testing(
        &self,
        permission_controller: Box<Self::PermissionController>,
    ) {
        self.impl_set_permission_controller_for_testing(permission_controller);
    }

    /// `GetSharedCorsOriginAccessList()`.
    fn get_shared_cors_origin_access_list(&self) -> Option<&Self::SharedCorsOriginAccessList> {
        self.impl_shared_cors_origin_access_list()
    }

    /// `ShutdownStoragePartitions()`.
    fn shutdown_storage_partitions(&self) {
        self.impl_shutdown_storage_partitions();
    }

    /// `ShutdownStarted()`.
    fn shutdown_started(&self) -> bool {
        self.impl_shutdown_started()
    }

    /// `UniqueToken()`.
    fn unique_token(&self) -> &UnguessableToken {
        self.impl_unique_token()
    }

    /// `GetVideoDecodePerfHistory()`.
    fn get_video_decode_perf_history(&self) -> Option<&Self::VideoDecodePerfHistory> {
        self.impl_video_decode_perf_history()
    }

    /// `GetWebrtcVideoPerfHistory()`.
    fn get_webrtc_video_perf_history(&self) -> Option<&Self::WebrtcVideoPerfHistory> {
        self.impl_webrtc_video_perf_history()
    }

    /// `SetSitesForEmbedderShard(sites)`. `sites` is the sorted, unique list of
    /// the `base::flat_set`.
    fn set_sites_for_embedder_shard(&self, sites: &[SchemefulSite]) {
        self.impl_set_sites_for_embedder_shard(sites);
    }

    /// `CanSetSitesForEmbedderShard()`.
    fn can_set_sites_for_embedder_shard(&self) -> bool {
        self.impl_can_set_sites_for_embedder_shard()
    }

    /// `EnablePartialSiteIsolation()`.
    fn enable_partial_site_isolation(&self) {
        self.impl_enable_partial_site_isolation();
    }

    /// `CanEnablePartialSiteIsolation()`.
    fn can_enable_partial_site_isolation(&self) -> bool {
        self.impl_can_enable_partial_site_isolation()
    }
}

/// `BrowserContext::FromUniqueToken(token)`. The C++ looks the token up in a
/// process-wide registry of contexts. This port looks it up among the
/// contexts that the caller gives, which is the registry of the embedder.
/// As in the C++, a context whose shutdown has started is not returned.
pub fn from_unique_token<'a, B, I>(contexts: I, unique_token: &UnguessableToken) -> Option<&'a B>
where
    B: BrowserContext + ?Sized + 'a,
    I: IntoIterator<Item = &'a B>,
{
    contexts
        .into_iter()
        .find(|context| context.unique_token() == unique_token && !context.shutdown_started())
}

/// `BrowserContext::GetWeakPtr()`. The C++ WeakPtrFactory is the `Rc` that
/// owns the context.
pub fn get_weak_ptr<B: BrowserContext + ?Sized>(this: &Rc<B>) -> Weak<B> {
    Rc::downgrade(this)
}

#[cfg(test)]
mod tests {
    use super::*;

    // The embedder objects of the fake are `()`, which implement the small
    // traits with empty bodies. Only the token and the shutdown state of
    // `FakeContext` are used by the tests.

    impl StoragePartitionConfigInfo for () {
        fn in_memory(&self) -> bool {
            true
        }
    }

    impl ScopedFileInfo for () {
        fn path_is_empty(&self) -> bool {
            false
        }
    }

    impl SiteInstanceStoragePartition for () {
        type StoragePartitionConfig = ();

        fn browser_context_address(&self) -> *const () {
            std::ptr::null()
        }

        fn get_storage_partition_config(&self) -> Self::StoragePartitionConfig {}

        fn is_guest(&self) -> bool {
            false
        }
    }

    impl StoragePartition for () {
        type SharedUrlLoaderFactory = ();
        type ProtoDatabaseProvider = ();

        fn set_is_guest(&self) {}

        fn get_url_loader_factory_for_browser_process(&self) -> Rc<()> {
            Rc::new(())
        }

        fn set_force_keep_session_state_for_cookies(&self) {}

        fn set_force_keep_session_state_for_dom_storage(&self) {}

        fn set_force_keep_session_state_for_indexed_db(&self) {}

        fn get_proto_database_provider(&self) -> Option<&()> {
            None
        }
    }

    impl ChromeBlobStorageContextApi for () {
        type BlobStorageContext = ();
        type BlobHandle = ();
        type ScopedFile = ();

        fn context(&self) -> Weak<()> {
            Weak::new()
        }

        fn create_memory_backed_blob(
            &self,
            _data: Rc<[u8]>,
            _content_type: String,
            callback: BlobCallback<()>,
        ) {
            callback(None);
        }

        fn create_temp_file_backed_blob(
            &self,
            _file: (),
            _size: i64,
            _content_type: String,
            callback: BlobCallback<()>,
        ) {
            callback(None);
        }
    }

    /// A browser context whose only state is its token and its shutdown flag.
    struct FakeContext {
        token: UnguessableToken,
        shutdown: bool,
    }

    impl FakeContext {
        fn new(token: UnguessableToken, shutdown: bool) -> Self {
            Self { token, shutdown }
        }
    }

    fn token(high: u64, low: u64) -> UnguessableToken {
        UnguessableToken::deserialize(high, low).expect("the test tokens are not zero")
    }

    impl BrowserContext for FakeContext {
        type HostZoomMap = ();
        type DownloadManager = ();
        type DownloadManagerDelegate = ();
        type BrowserPluginGuestManager = ();
        type SpecialStoragePolicy = ();
        type PlatformNotificationService = ();
        type PushMessagingService = ();
        type StorageNotificationService = ();
        type SslHostStateDelegate = ();
        type PermissionControllerDelegate = ();
        type ClientHintsControllerDelegate = ();
        type BackgroundFetchDelegate = ();
        type BackgroundSyncController = ();
        type BrowsingDataRemoverDelegate = ();
        type FileSystemAccessPermissionContext = ();
        type ContentIndexProvider = ();
        type VariationsClient = ();
        type FederatedIdentityApiPermissionContextDelegate = ();
        type FederatedIdentityAutoReauthnPermissionContextDelegate = ();
        type FederatedIdentityPermissionContextDelegate = ();
        type OriginTrialsControllerDelegate = ();
        type ProtoDatabaseProvider = ();
        type InProgressDownloadManager = ();
        type VideoDecodePerfHistory = ();
        type VideoDecodeStatsDb = ();
        type WebrtcVideoPerfHistory = ();
        type ExternalMountPoints = ();
        type BrowsingDataRemover = ();
        type PermissionController = ();
        type SharedCorsOriginAccessList = ();
        type StoragePartitionConfig = ();
        type StoragePartition = ();
        type SharedUrlLoaderFactory = ();
        type SiteInstance = ();
        type HttpNoVarySearchData = ();
        type BlobHandle = ();
        type BlobStorageContext = ();
        type ScopedFile = ();
        type ChromeBlobStorageContext = ();
        type PushEventStatus = ();
        type PushSubscription = ();

        fn create_zoom_level_delegate(
            &self,
            _partition_path: &Path,
        ) -> Box<dyn ZoomLevelDelegate<HostZoomMap = ()>> {
            panic!("not used by the tests")
        }

        fn get_path(&self) -> PathBuf {
            PathBuf::new()
        }

        fn is_off_the_record(&self) -> bool {
            false
        }

        fn get_download_manager_delegate(&self) -> Option<&()> {
            None
        }

        fn get_guest_manager(&self) -> Option<&()> {
            None
        }

        fn get_special_storage_policy(&self) -> Option<&()> {
            None
        }

        fn get_platform_notification_service(&self) -> Option<&()> {
            None
        }

        fn get_push_messaging_service(&self) -> Option<&()> {
            None
        }

        fn get_storage_notification_service(&self) -> Option<&()> {
            None
        }

        fn get_ssl_host_state_delegate(&self) -> Option<&()> {
            None
        }

        fn get_permission_controller_delegate(&self) -> Option<&()> {
            None
        }

        fn get_client_hints_controller_delegate(&self) -> Option<&()> {
            None
        }

        fn get_background_fetch_delegate(&self) -> Option<&()> {
            None
        }

        fn get_background_sync_controller(&self) -> Option<&()> {
            None
        }

        fn get_browsing_data_remover_delegate(&self) -> Option<&()> {
            None
        }

        fn get_federated_identity_api_permission_context(&self) -> Option<&()> {
            None
        }

        fn get_federated_identity_auto_reauthn_permission_context(&self) -> Option<&()> {
            None
        }

        fn get_federated_identity_permission_context(&self) -> Option<&()> {
            None
        }

        fn impl_download_manager(&self) -> Option<&()> {
            None
        }

        fn impl_mount_points(&self) -> Option<&()> {
            None
        }

        fn impl_browsing_data_remover(&self) -> Option<&()> {
            None
        }

        fn impl_permission_controller(&self) -> Option<&()> {
            None
        }

        fn impl_get_or_create_storage_partition(
            &self,
            _config: &(),
            _can_create: bool,
        ) -> Option<&()> {
            None
        }

        fn impl_storage_partition_map_loaded(&self) -> bool {
            false
        }

        fn impl_for_each_loaded_storage_partition(&self, _f: &mut dyn FnMut(&())) {}

        fn impl_loaded_storage_partition_count(&self) -> usize {
            0
        }

        fn impl_async_obliterate_storage_partition(
            &self,
            _partition_domain: &str,
            _on_gc_required: Box<dyn FnOnce()>,
            _done_callback: Box<dyn FnOnce()>,
        ) {
        }

        fn impl_garbage_collect_storage_partitions(
            &self,
            _active_paths: HashSet<PathBuf>,
            _done: Box<dyn FnOnce()>,
        ) {
        }

        fn impl_notify_will_be_destroyed(&self) {}

        fn impl_set_download_manager_for_testing(&self, _download_manager: Box<()>) {}

        fn impl_set_permission_controller_for_testing(&self, _permission_controller: Box<()>) {}

        fn impl_shared_cors_origin_access_list(&self) -> Option<&()> {
            None
        }

        fn impl_shutdown_storage_partitions(&self) {}

        fn impl_shutdown_started(&self) -> bool {
            self.shutdown
        }

        fn impl_unique_id(&self) -> &str {
            "fake"
        }

        fn impl_unique_token(&self) -> &UnguessableToken {
            &self.token
        }

        fn impl_video_decode_perf_history(&self) -> Option<&()> {
            None
        }

        fn impl_webrtc_video_perf_history(&self) -> Option<&()> {
            None
        }

        fn impl_set_sites_for_embedder_shard(&self, _sites: &[SchemefulSite]) {}

        fn impl_can_set_sites_for_embedder_shard(&self) -> bool {
            false
        }

        fn impl_enable_partial_site_isolation(&self) {}

        fn impl_can_enable_partial_site_isolation(&self) -> bool {
            false
        }

        fn default_storage_partition_config(&self) {}

        fn storage_partition_config_for_url(&self, _url: &GURL) {}

        fn prefetch_service_available(&self) -> bool {
            false
        }

        fn add_browser_prefetch_request(
            &self,
            _request: BrowserPrefetchRequest<()>,
        ) -> Box<dyn PrefetchHandle> {
            panic!("not used by the tests")
        }

        fn add_prefetch_request_from_pre_prefetch(
            &self,
            _pre_prefetch_handle: Box<dyn PrePrefetchHandle>,
        ) -> Box<dyn PrefetchHandle> {
            panic!("not used by the tests")
        }

        fn set_prefetch_accept_language_header(&self, _accept_language_header: String) {}

        fn prefetch_service_is_duplicate(&self, _url: &GURL, _hint: Option<&()>) -> bool {
            false
        }

        fn is_feature_enabled(&self, _feature: &Feature) -> bool {
            false
        }

        fn post_to_current_sequence(&self, task: Box<dyn FnOnce()>) {
            task();
        }

        fn media_capabilities_db_in_memory_param(&self) -> bool {
            false
        }

        fn new_in_memory_video_decode_stats_db(&self) -> Box<()> {
            panic!("not used by the tests")
        }

        fn new_video_decode_stats_db_at(&self, _path: &Path, _db_provider: Option<&()>) -> Box<()> {
            panic!("not used by the tests")
        }

        fn new_video_decode_perf_history(&self, _stats_db: Box<()>) -> Box<()> {
            panic!("not used by the tests")
        }

        fn chrome_blob_storage_context(&self) -> Rc<()> {
            panic!("not used by the tests")
        }

        fn push_messaging_router_deliver_message(
            &self,
            _origin: &GURL,
            _service_worker_registration_id: i64,
            _message_id: &str,
            _payload: Option<String>,
            _record_network_requests: bool,
            _callback: Box<dyn FnOnce(())>,
        ) {
            panic!("not used by the tests")
        }

        fn push_messaging_router_fire_subscription_change_event(
            &self,
            _origin: &GURL,
            _service_worker_registration_id: i64,
            _new_subscription: Box<()>,
            _old_subscription: Box<()>,
            _callback: Box<dyn FnOnce(())>,
        ) {
            panic!("not used by the tests")
        }
    }

    #[test]
    fn from_unique_token_returns_a_live_context() {
        let contexts = [FakeContext::new(token(1, 2), false)];
        let found = from_unique_token(contexts.iter(), &token(1, 2));
        assert!(found.is_some_and(|context| context.impl_unique_token() == &token(1, 2)));
    }

    #[test]
    fn from_unique_token_does_not_return_a_context_after_shutdown_started() {
        let contexts = [FakeContext::new(token(1, 2), true)];
        assert!(from_unique_token(contexts.iter(), &token(1, 2)).is_none());
    }

    #[test]
    fn from_unique_token_returns_none_for_an_unknown_token() {
        let contexts = [FakeContext::new(token(1, 2), false)];
        assert!(from_unique_token(contexts.iter(), &token(3, 4)).is_none());
    }
}
