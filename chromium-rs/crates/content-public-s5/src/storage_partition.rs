// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/storage_partition.h`.
//!
//! A storage partition is the view that a child process has of the persistent
//! state of a browser context: cookies, local storage, caches and so on. The
//! implementation is in the `content/browser` code, which is not in this slice.
//!
//! Differences from the C++:
//!
//! - The classes of other slices are associated types of [`StoragePartition`]:
//!   the storage contexts, the quota manager, the workers and the others. The
//!   `storage::mojom` interfaces that `chromium-mojom` does not have are
//!   associated types too.
//! - The shared URL loader factories are the traits of `services-network-s1`.
//! - Pointers that the C++ returns are references, as the implementation
//!   always has them. The pointers that may be null are `Option`.
//! - The `base::RepeatingCallback` matchers are `Rc<dyn Fn>`, which can be
//!   `None`, as a null callback can in C++.
//! - `REMOVE_DATA_MASK_*` is a `u32` constant of this module.
//! - `SetDefaultQuotaSettingsForTesting` is an associated function. Its
//!   global value is kept by the implementation, for each thread.

use chromium_base::time::{Time, TimeDelta};
use chromium_mojom::bindings::{PendingReceiver, PendingRemote};
use chromium_mojom::services::network::public::mojom::cert_verifier_service_updater::CertVerifierServiceUpdater;
use chromium_mojom::services::network::public::mojom::cookie_manager::{
    CookieDeletionFilter, CookieManager,
};
use chromium_mojom::services::network::public::mojom::device_bound_sessions::DeviceBoundSessionManager;
use chromium_mojom::services::network::public::mojom::network_context::NetworkContext;
use chromium_mojom::services::network::public::mojom::trust_tokens::TrustTokenQueryAnswerer;
use chromium_mojom::services::network::public::mojom::url_loader_network_service_observer::URLLoaderNetworkServiceObserver;
use chromium_mojom::third_party::blink::public::mojom::storage_key::storage_key::StorageKey;
use content_public_s1::global_routing_id::GlobalRenderFrameHostId;
use content_public_s3::storage_partition_config::StoragePartitionConfig;
use services_network_s1::shared_url_loader_factory::{
    PendingSharedURLLoaderFactory, SharedURLLoaderFactory,
};
use std::collections::BTreeSet;
use std::path::Path;
use std::rc::{Rc, Weak};
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `StoragePartition::REMOVE_DATA_MASK_APPCACHE_DEPRECATED`.
pub const REMOVE_DATA_MASK_APPCACHE_DEPRECATED: u32 = 1 << 0;
/// `REMOVE_DATA_MASK_COOKIES`.
pub const REMOVE_DATA_MASK_COOKIES: u32 = 1 << 1;
/// `REMOVE_DATA_MASK_FILE_SYSTEMS`.
pub const REMOVE_DATA_MASK_FILE_SYSTEMS: u32 = 1 << 2;
/// `REMOVE_DATA_MASK_INDEXEDDB`.
pub const REMOVE_DATA_MASK_INDEXEDDB: u32 = 1 << 3;
/// `REMOVE_DATA_MASK_LOCAL_STORAGE`: local storage and session storage.
pub const REMOVE_DATA_MASK_LOCAL_STORAGE: u32 = 1 << 4;
/// `REMOVE_DATA_MASK_SHADER_CACHE`.
pub const REMOVE_DATA_MASK_SHADER_CACHE: u32 = 1 << 5;
/// `REMOVE_DATA_MASK_WEBSQL_DEPRECATED`.
pub const REMOVE_DATA_MASK_WEBSQL_DEPRECATED: u32 = 1 << 6;
/// `REMOVE_DATA_MASK_SERVICE_WORKERS`.
pub const REMOVE_DATA_MASK_SERVICE_WORKERS: u32 = 1 << 7;
/// `REMOVE_DATA_MASK_CACHE_STORAGE`.
pub const REMOVE_DATA_MASK_CACHE_STORAGE: u32 = 1 << 8;
/// `REMOVE_DATA_MASK_MEDIA_LICENSES`.
pub const REMOVE_DATA_MASK_MEDIA_LICENSES: u32 = 1 << 9;
/// `REMOVE_DATA_MASK_BACKGROUND_FETCH`.
pub const REMOVE_DATA_MASK_BACKGROUND_FETCH: u32 = 1 << 10;
/// `REMOVE_DATA_MASK_INTEREST_GROUPS`.
pub const REMOVE_DATA_MASK_INTEREST_GROUPS: u32 = 1 << 12;
/// `REMOVE_DATA_MASK_INTEREST_GROUP_PERMISSIONS_CACHE`: the cache of the
/// `.well-known` responses for joining and leaving interest groups.
pub const REMOVE_DATA_MASK_INTEREST_GROUP_PERMISSIONS_CACHE: u32 = 1 << 15;
/// `REMOVE_DATA_MASK_INTEREST_GROUPS_INTERNAL`.
pub const REMOVE_DATA_MASK_INTEREST_GROUPS_INTERNAL: u32 = 1 << 18;
/// `REMOVE_DATA_MASK_DEVICE_BOUND_SESSIONS`.
pub const REMOVE_DATA_MASK_DEVICE_BOUND_SESSIONS: u32 = 1 << 19;
/// `REMOVE_DATA_MASK_INTEREST_GROUPS_USER_CLEAR`.
pub const REMOVE_DATA_MASK_INTEREST_GROUPS_USER_CLEAR: u32 = 1 << 20;
/// `REMOVE_DATA_MASK_ACTIVE_KEEPALIVE_LOADS`: in-flight keepalive loads are
/// aborted.
pub const REMOVE_DATA_MASK_ACTIVE_KEEPALIVE_LOADS: u32 = 1 << 21;
/// `REMOVE_DATA_MASK_DECLARATIVE_PERFORMANCE_OBSERVER`.
pub const REMOVE_DATA_MASK_DECLARATIVE_PERFORMANCE_OBSERVER: u32 = 1 << 22;
/// `REMOVE_DATA_MASK_INACTIVE_KEEPALIVE_LOADS`: keepalive loads without an
/// active connection are aborted. These do not close active connections.
pub const REMOVE_DATA_MASK_INACTIVE_KEEPALIVE_LOADS: u32 = 1 << 23;
/// `REMOVE_DATA_MASK_KEEPALIVE_LOADS`: both of the keepalive masks above.
pub const REMOVE_DATA_MASK_KEEPALIVE_LOADS: u32 =
    REMOVE_DATA_MASK_ACTIVE_KEEPALIVE_LOADS | REMOVE_DATA_MASK_INACTIVE_KEEPALIVE_LOADS;
/// `REMOVE_DATA_MASK_ALL`.
pub const REMOVE_DATA_MASK_ALL: u32 = 0xFFFF_FFFF;

/// `StoragePartition::StorageKeyPolicyMatcherFunction`: whether a storage key
/// matches the special storage policy `P`. The policy is `None` when the browser
/// context has none, which the C++ passes as a null pointer. The matcher itself
/// may be `None`, and then it matches every storage key.
pub type StorageKeyPolicyMatcherFunction<P> = Rc<dyn Fn(&StorageKey, Option<&P>) -> bool>;

/// The matcher of URLs of `ClearCodeCaches`: whether a URL matches.
pub type UrlMatcherFunction = Rc<dyn Fn(&GURL) -> bool>;

/// `StoragePartition::StorageKeyMatcherFunction`: whether a storage key
/// matches. `None` matches every storage key.
pub type StorageKeyMatcherFunction = Rc<dyn Fn(&StorageKey) -> bool>;

/// `StoragePartition::DataRemovalObserver`: told when the storage partition
/// deletes data for storage keys. The observer is not owned by the partition.
pub trait DataRemovalObserver {
    /// `OnStorageKeyDataCleared`: data was deleted for the storage keys that
    /// `storage_key_policy_matcher` matches, in `[begin, end)`.
    fn on_storage_key_data_cleared(
        &self,
        remove_mask: u32,
        storage_key_policy_matcher: Option<StorageKeyMatcherFunction>,
        begin: Time,
        end: Time,
    );
}

/// `content::StoragePartition`.
pub trait StoragePartition {
    /// `storage::SpecialStoragePolicy`.
    type SpecialStoragePolicy: ?Sized;
    /// `storage::QuotaManager`.
    type QuotaManager: ?Sized;
    /// `storage::QuotaManagerProxy`.
    type QuotaManagerProxy: ?Sized;
    /// `storage::QuotaSettings`.
    type QuotaSettings: ?Sized;
    /// `storage::FileSystemContext`.
    type FileSystemContext: ?Sized;
    /// `BackgroundSyncContext`.
    type BackgroundSyncContext: ?Sized;
    /// `DOMStorageContext`.
    type DomStorageContext: ?Sized;
    /// `storage::mojom::LocalStorageControl`.
    type LocalStorageControl: ?Sized;
    /// `storage::mojom::CacheStorageControl`.
    type CacheStorageControl: ?Sized;
    /// `FileSystemAccessEntryFactory`.
    type FileSystemAccessEntryFactory: ?Sized;
    /// `ServiceWorkerContext`.
    type ServiceWorkerContext: ?Sized;
    /// `DedicatedWorkerService`.
    type DedicatedWorkerService: ?Sized;
    /// `SharedWorkerService`.
    type SharedWorkerService: ?Sized;
    /// `GeneratedCodeCacheContext`.
    type GeneratedCodeCacheContext: ?Sized;
    /// `DevToolsBackgroundServicesContext`.
    type DevToolsBackgroundServicesContext: ?Sized;
    /// `ContentIndexContext`.
    type ContentIndexContext: ?Sized;
    /// `HostZoomMap`.
    type HostZoomMap: ?Sized;
    /// `HostZoomLevelContext`.
    type HostZoomLevelContext: ?Sized;
    /// `ZoomLevelDelegate`.
    type ZoomLevelDelegate: ?Sized;
    /// `PlatformNotificationContext`.
    type PlatformNotificationContext: ?Sized;
    /// `CdmStorageDataModel`.
    type CdmStorageDataModel: ?Sized;
    /// `leveldb_proto::ProtoDatabaseProvider`.
    type ProtoDatabaseProvider: ?Sized;
    /// `content::BrowsingDataFilterBuilder`.
    type FilterBuilder: ?Sized;
    /// `content::NavigationRequest`.
    type NavigationRequest: ?Sized;

    /// `GetConfig`.
    fn get_config(&self) -> &StoragePartitionConfig;

    /// `GetPath`: the directory of the partition on the disk.
    fn get_path(&self) -> &Path;

    /// `GetNetworkContext`. The reference is valid only until the network
    /// service restarts, so callers use it in the same task.
    fn get_network_context(&self) -> &dyn NetworkContext;

    /// `IsNetworkContextInitialized`.
    fn is_network_context_initialized(&self) -> bool;

    /// `GetCertVerifierServiceUpdater`.
    fn get_cert_verifier_service_updater(&self) -> &dyn CertVerifierServiceUpdater;

    /// `GetURLLoaderFactoryForBrowserProcess`. The factory may be held, and
    /// works across network process restarts.
    fn get_url_loader_factory_for_browser_process(&self) -> Rc<dyn SharedURLLoaderFactory>;

    /// `GetURLLoaderFactoryForBrowserProcessIOThread`. Consumed on the IO thread
    /// to get the factory.
    fn get_url_loader_factory_for_browser_process_io_thread(
        &self,
    ) -> Box<dyn PendingSharedURLLoaderFactory>;

    /// `GetCookieManagerForBrowserProcess`.
    fn get_cookie_manager_for_browser_process(&self) -> &dyn CookieManager;

    /// `CreateTrustTokenQueryAnswerer`.
    fn create_trust_token_query_answerer(
        &self,
        receiver: PendingReceiver<dyn TrustTokenQueryAnswerer>,
        top_frame_origin: &Origin,
    );

    /// `CreateURLLoaderNetworkObserverForFrame`.
    fn create_url_loader_network_observer_for_frame(
        &self,
        frame_id: &GlobalRenderFrameHostId,
    ) -> PendingRemote<dyn URLLoaderNetworkServiceObserver>;

    /// `CreateURLLoaderNetworkObserverForNavigationRequest`.
    fn create_url_loader_network_observer_for_navigation_request(
        &self,
        navigation_request: &Self::NavigationRequest,
    ) -> PendingRemote<dyn URLLoaderNetworkServiceObserver>;

    /// `GetQuotaManager`.
    fn get_quota_manager(&self) -> &Self::QuotaManager;

    /// `GetQuotaManagerProxy`.
    fn get_quota_manager_proxy(&self) -> &Self::QuotaManagerProxy;

    /// `GetBackgroundSyncContext`.
    fn get_background_sync_context(&self) -> &Self::BackgroundSyncContext;

    /// `GetFileSystemContext`.
    fn get_file_system_context(&self) -> &Self::FileSystemContext;

    /// `GetDOMStorageContext`.
    fn get_dom_storage_context(&self) -> &Self::DomStorageContext;

    /// `GetLocalStorageControl`.
    fn get_local_storage_control(&self) -> &Self::LocalStorageControl;

    /// `GetIndexedDBControl`.
    fn get_indexed_db_control(
        &self,
    ) -> &dyn chromium_mojom::components::services::storage::privileged::mojom::indexed_db_control::IndexedDBControl;

    /// `GetFileSystemAccessEntryFactory`.
    fn get_file_system_access_entry_factory(&self) -> &Self::FileSystemAccessEntryFactory;

    /// `GetServiceWorkerContext`.
    fn get_service_worker_context(&self) -> &Self::ServiceWorkerContext;

    /// `GetDedicatedWorkerService`.
    fn get_dedicated_worker_service(&self) -> &Self::DedicatedWorkerService;

    /// `GetSharedWorkerService`.
    fn get_shared_worker_service(&self) -> &Self::SharedWorkerService;

    /// `GetCacheStorageControl`.
    fn get_cache_storage_control(&self) -> &Self::CacheStorageControl;

    /// `GetGeneratedCodeCacheContext`.
    fn get_generated_code_cache_context(&self) -> &Self::GeneratedCodeCacheContext;

    /// `GetDevToolsBackgroundServicesContext`.
    fn get_dev_tools_background_services_context(&self)
        -> &Self::DevToolsBackgroundServicesContext;

    /// `GetContentIndexContext`.
    fn get_content_index_context(&self) -> &Self::ContentIndexContext;

    /// `GetHostZoomMap`.
    fn get_host_zoom_map(&self) -> &Self::HostZoomMap;

    /// `GetHostZoomLevelContext`.
    fn get_host_zoom_level_context(&self) -> &Self::HostZoomLevelContext;

    /// `GetZoomLevelDelegate`.
    fn get_zoom_level_delegate(&self) -> &Self::ZoomLevelDelegate;

    /// `GetPlatformNotificationContext`.
    fn get_platform_notification_context(&self) -> &Self::PlatformNotificationContext;

    /// `GetCdmStorageDataModel`.
    fn get_cdm_storage_data_model(&self) -> &Self::CdmStorageDataModel;

    /// `GetDeviceBoundSessionManager`.
    fn get_device_bound_session_manager(&self) -> &dyn DeviceBoundSessionManager;

    /// `OverrideDeviceBoundSessionManagerForTesting`. `None` removes the
    /// override, as the C++ accepts a null pointer.
    fn override_device_bound_session_manager_for_testing(
        &self,
        device_bound_session_manager: Option<Box<dyn DeviceBoundSessionManager>>,
    );

    /// `DeleteStaleSessionData`: clears the session cookies and storage that
    /// are stale. Only after session restore has completed.
    fn delete_stale_session_data(&self);

    /// `GetProtoDatabaseProvider`. Creates the provider if it does not exist.
    fn get_proto_database_provider(&self) -> &Self::ProtoDatabaseProvider;

    /// `SetProtoDatabaseProvider`. Must be called before the first call to
    /// [`StoragePartition::get_proto_database_provider`]. The provider is
    /// optional in the C++, which accepts a null pointer.
    fn set_proto_database_provider(
        &self,
        optional_proto_db_provider: Option<Box<Self::ProtoDatabaseProvider>>,
    );

    /// `ClearDataForOrigin`: a best-effort deletion of the data of
    /// `remove_mask` for `storage_origin`. `callback` is called when the
    /// deletion is done, or scheduled.
    fn clear_data_for_origin(
        &self,
        remove_mask: u32,
        storage_origin: &GURL,
        callback: Box<dyn FnOnce()>,
    );

    /// `ClearDataForBuckets`: deletes the data of each bucket name for the
    /// storage key.
    fn clear_data_for_buckets(
        &self,
        storage_key: &StorageKey,
        storage_buckets: &BTreeSet<String>,
        callback: Box<dyn FnOnce()>,
    );

    /// `ClearData(remove_mask, storage_key, begin, end, callback)`: deletes the
    /// data for the storage key if its origin is opaque, and otherwise all the
    /// data of the partition.
    fn clear_data(
        &self,
        remove_mask: u32,
        storage_key: &StorageKey,
        begin: Time,
        end: Time,
        callback: Box<dyn FnOnce()>,
    );

    /// `ClearData` with filters: deletes the data of the partition.
    ///
    /// - `filter_builder` selects the origins or domains. `None` if there is no
    ///   such filter.
    /// - `storage_key_policy_matcher` selects the storage keys by the special
    ///   storage policy. It does not apply to device bound sessions, which the
    ///   filter builder alone selects.
    /// - `cookie_deletion_filter` selects the cookies, when `remove_mask` has
    ///   [`REMOVE_DATA_MASK_COOKIES`]. Its own time interval is ignored: `begin`
    ///   and `end` are used.
    /// - When `perform_storage_cleanup` is true, the traces of the deleted data
    ///   are removed from the disk. This is expensive.
    #[allow(clippy::too_many_arguments)]
    fn clear_data_with_filter(
        &self,
        remove_mask: u32,
        filter_builder: Option<&Self::FilterBuilder>,
        storage_key_policy_matcher: Option<
            StorageKeyPolicyMatcherFunction<Self::SpecialStoragePolicy>,
        >,
        cookie_deletion_filter: Option<CookieDeletionFilter>,
        perform_storage_cleanup: bool,
        begin: Time,
        end: Time,
        callback: Box<dyn FnOnce()>,
    );

    /// `ClearCodeCaches`: deletes the code caches in `[begin, end]`, for the
    /// URLs that `url_matcher` matches. `None` matches every URL.
    fn clear_code_caches(
        &self,
        begin: Time,
        end: Time,
        url_matcher: Option<UrlMatcherFunction>,
        callback: Box<dyn FnOnce()>,
    );

    /// `Flush`: writes the unwritten data to the file system. Does not sync.
    fn flush(&self);

    /// `ResetURLLoaderFactories`: resets the factories bound to the network
    /// context of the partition.
    fn reset_url_loader_factories(&self);

    /// `ClearBluetoothAllowedDevicesMap`.
    fn clear_bluetooth_allowed_devices_map(&self);

    /// `ClearBluetoothAllowedDevicesMapForOrigin`.
    fn clear_bluetooth_allowed_devices_map_for_origin(&self, origin: &Origin);

    /// `IsGuest`: whether the partition is used for a guest, such as a
    /// `<webview>`.
    fn is_guest(&self) -> bool;

    /// `AddObserver`.
    fn add_observer(&self, observer: Weak<dyn DataRemovalObserver>);

    /// `RemoveObserver`.
    fn remove_observer(&self, observer: &Weak<dyn DataRemovalObserver>);

    /// `FlushNetworkInterfaceForTesting`.
    fn flush_network_interface_for_testing(&self);

    /// `FlushCertVerifierInterfaceForTesting`.
    fn flush_cert_verifier_interface_for_testing(&self);

    /// `WaitForDeletionTasksForTesting`: waits until all deletion tasks are
    /// finished.
    fn wait_for_deletion_tasks_for_testing(&self);

    /// `SetNetworkContextForTesting`.
    fn set_network_context_for_testing(
        &self,
        network_context_remote: PendingRemote<dyn NetworkContext>,
    );

    /// `GetProtoDatabaseProviderForTesting`: the provider, without creating one.
    fn get_proto_database_provider_for_testing(&self) -> Option<&Self::ProtoDatabaseProvider>;

    /// `SetDefaultQuotaSettingsForTesting`. `None` clears the setting. The
    /// implementation keeps the value until the next call.
    fn set_default_quota_settings_for_testing(settings: Option<&Self::QuotaSettings>)
    where
        Self: Sized;

    /// `OverrideDeleteStaleSessionCleanupDelayForTesting`.
    fn override_delete_stale_session_cleanup_delay_for_testing(&self, delay: TimeDelta);
}
