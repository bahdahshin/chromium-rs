// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/database/
//! storage_service.{h,cc}`: the owner of the segmentation databases, the result
//! cache and the model manager, and of their initialization.
//!
//! The C++ class owns concrete objects. Some of them are not ported in any
//! crate (`CachedResultWriter`, `DatabaseMaintenanceImpl`, `ModelManagerImpl`,
//! `SignalDatabaseImpl`), so the owned objects are the associated types of
//! [`StorageComponents`]. The constructors that build the databases from a
//! `ProtoDatabaseProvider` need those classes, and are not ported. The
//! constructor that takes the components is [`StorageService::new`].
//!
//! The C++ callbacks hold `WeakPtr`s to the service. Here the initialization
//! state is shared, and the callbacks hold a `Weak` to it, so a callback after
//! the service is dropped does nothing, as in C++.

use crate::cached_result_provider::CachedResultProvider;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use components_segmentation_platform_s2::internal::database::signal_database::SignalDatabase;
use components_segmentation_platform_s2::internal::ukm_data_manager::UkmDataManager;
use components_segmentation_platform_s3::internal::database::config_holder::ConfigHolder;
use components_segmentation_platform_s3::internal::database::signal_storage_config::{
    SignalStorageConfig, SignalStorageConfigProtoDb,
};
use components_segmentation_platform_s1::internal::database::database_maintenance::DatabaseMaintenance;
use components_segmentation_platform_s4::segmentation_platform::internal::execution::model_manager::ModelManager;
use components_segmentation_platform_s5::segmentation_platform::internal::database::client_result_prefs::ClientResultPrefs;
use components_segmentation_platform_s6::segmentation_platform::internal::database::segment_info_database::{
    SegmentInfoDatabase, SegmentInfoProtoDb,
};
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// `SuccessCallback` of the service: whether the initialization succeeded.
pub type SuccessCallback = Box<dyn FnOnce(bool)>;

/// `ServiceStatus`: the bits of the status of the service.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ServiceStatus {
    /// Server not yet initialized.
    Uninitialized = 0,
    /// Segmentation information DB is initialized.
    SegmentationInfoDbInitialized = 1,
    /// Signal database is initialized.
    SignalDbInitialized = 1 << 1,
    /// Signal storage config is initialized.
    SignalStorageConfigInitialized = 1 << 2,
}

/// `kDatabaseMaintenanceDelay`.
const DATABASE_MAINTENANCE_DELAY: TimeDelta = TimeDelta::from_secs(30);

/// The segment info database, as the service uses it: `Initialize`.
pub trait SegmentInfoStore {
    /// `Initialize`.
    fn initialize(&self, callback: SuccessCallback);
}

impl<D: SegmentInfoProtoDb + 'static> SegmentInfoStore for SegmentInfoDatabase<D> {
    fn initialize(&self, callback: SuccessCallback) {
        SegmentInfoDatabase::initialize(self, callback);
    }
}

/// The signal storage config, as the service uses it: `InitAndLoad`.
pub trait SignalStorageConfigStore {
    /// `InitAndLoad`.
    fn init_and_load(&mut self, callback: SuccessCallback);
}

impl<D: SignalStorageConfigProtoDb> SignalStorageConfigStore for SignalStorageConfig<D> {
    fn init_and_load(&mut self, callback: SuccessCallback) {
        SignalStorageConfig::init_and_load(self, callback);
    }
}

/// The objects that the service owns.
pub trait StorageComponents: 'static {
    type SegmentInfoDatabase: SegmentInfoStore + 'static;
    type SignalDatabase: SignalDatabase + 'static;
    type SignalStorageConfig: SignalStorageConfigStore + 'static;
    type ModelManager: ModelManager + 'static;
    type CachedResultWriter: 'static;
    type DatabaseMaintenance: DatabaseMaintenance + 'static;
    type UkmDataManager: UkmDataManager + 'static;
}

/// The state of the initialization that the callbacks update. C++ keeps these
/// as members, as `std::optional<bool>`s.
struct InitState<C: StorageComponents> {
    segment_info_database_initialized: Option<bool>,
    signal_database_initialized: Option<bool>,
    signal_storage_config_initialized: Option<bool>,
    init_callback: Option<SuccessCallback>,
    model_manager: Rc<RefCell<C::ModelManager>>,
}

/// `StorageService`.
pub struct StorageService<'a, C: StorageComponents> {
    /// All client Configs.
    config_holder: ConfigHolder,
    /// Client result prefs. Not made by the constructor of [`StorageService::new`].
    client_result_prefs: Option<ClientResultPrefs<'a>>,
    /// Result cache. Not made by the constructor of [`StorageService::new`].
    cached_result_provider: Option<CachedResultProvider>,
    /// Writes to result cache. Not made by the constructor of [`StorageService::new`].
    cached_result_writer: Option<C::CachedResultWriter>,
    /// Databases.
    segment_info_database: Rc<C::SegmentInfoDatabase>,
    signal_database: Rc<RefCell<C::SignalDatabase>>,
    signal_storage_config: Rc<RefCell<C::SignalStorageConfig>>,
    /// Provides provider for default and server models.
    model_manager: Rc<RefCell<C::ModelManager>>,
    /// The data manager is owned by the database client and is kept alive until
    /// all profiles (keyed services) are destroyed. Its reference count is
    /// taken with `add_ref` and dropped with `remove_ref`.
    ukm_data_manager: Rc<RefCell<C::UkmDataManager>>,
    /// The profile ID of the current profile, used to query the UKM database.
    profile_id: String,
    /// Database maintenance. Not made by the constructor of [`StorageService::new`].
    database_maintenance: Option<Rc<C::DatabaseMaintenance>>,
    /// The initialization state, shared with the database callbacks.
    init: Rc<RefCell<InitState<C>>>,
}

impl<'a, C: StorageComponents> StorageService<'a, C> {
    /// `StorageService(std::unique_ptr<SegmentInfoDatabase>, ...)`, for tests.
    /// Takes the components that are already made. The cached results, the
    /// writer, the prefs and the database maintenance are not made, as in C++.
    /// The reference count of the UKM manager is not taken here, as in C++.
    pub fn new(
        segment_info_database: C::SegmentInfoDatabase,
        signal_database: C::SignalDatabase,
        signal_storage_config: C::SignalStorageConfig,
        model_manager: C::ModelManager,
        config_holder: ConfigHolder,
        ukm_data_manager: Rc<RefCell<C::UkmDataManager>>,
    ) -> Self {
        let model_manager = Rc::new(RefCell::new(model_manager));
        StorageService {
            config_holder,
            client_result_prefs: None,
            cached_result_provider: None,
            cached_result_writer: None,
            segment_info_database: Rc::new(segment_info_database),
            signal_database: Rc::new(RefCell::new(signal_database)),
            signal_storage_config: Rc::new(RefCell::new(signal_storage_config)),
            model_manager: model_manager.clone(),
            ukm_data_manager,
            profile_id: String::new(),
            database_maintenance: None,
            init: Rc::new(RefCell::new(InitState {
                segment_info_database_initialized: None,
                signal_database_initialized: None,
                signal_storage_config_initialized: None,
                init_callback: None,
                model_manager,
            })),
        }
    }

    /// `GetWeakPtr`. The service must be in an `Rc` to have weak pointers.
    pub fn get_weak_ptr(self: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(self)
    }

    /// `Initialize`. Initializes all the databases. The callback is called once,
    /// with whether all of them initialized.
    pub fn initialize(&self, callback: SuccessCallback) {
        debug_assert!(self.init.borrow().init_callback.is_none());
        self.init.borrow_mut().init_callback = Some(callback);

        let weak = Rc::downgrade(&self.init);
        self.segment_info_database
            .initialize(Box::new(move |success| {
                if let Some(state) = weak.upgrade() {
                    state.borrow_mut().segment_info_database_initialized = Some(success);
                    finish_if_all_initialized::<C>(&state);
                }
            }));

        let weak = Rc::downgrade(&self.init);
        self.signal_database
            .borrow_mut()
            .initialize(Box::new(move |success| {
                if let Some(state) = weak.upgrade() {
                    state.borrow_mut().signal_database_initialized = Some(success);
                    finish_if_all_initialized::<C>(&state);
                }
            }));

        let weak = Rc::downgrade(&self.init);
        self.signal_storage_config
            .borrow_mut()
            .init_and_load(Box::new(move |success| {
                if let Some(state) = weak.upgrade() {
                    state.borrow_mut().signal_storage_config_initialized = Some(success);
                    finish_if_all_initialized::<C>(&state);
                }
            }));
    }

    /// `GetServiceStatus`. The bits of [`ServiceStatus`]. A database that has
    /// called back is set, whether it succeeded or not, as in C++.
    pub fn get_service_status(&self) -> i32 {
        let init = self.init.borrow();
        let mut status = ServiceStatus::Uninitialized as i32;
        if init.segment_info_database_initialized.is_some() {
            status |= ServiceStatus::SegmentationInfoDbInitialized as i32;
        }
        if init.signal_database_initialized.is_some() {
            status |= ServiceStatus::SignalDbInitialized as i32;
        }
        if init.signal_storage_config_initialized.is_some() {
            status |= ServiceStatus::SignalStorageConfigInitialized as i32;
        }
        status
    }

    /// `ExecuteDatabaseMaintenanceTasks`. At startup the tasks run after a delay
    /// on `task_queue`, which is the current sequence in C++. Otherwise they run
    /// now. Without database maintenance (the constructor of [`StorageService::new`]
    /// does not make it), there is nothing to run.
    pub fn execute_database_maintenance_tasks(&self, is_startup: bool, task_queue: &TaskQueue) {
        let Some(maintenance) = self.database_maintenance.as_ref() else {
            return;
        };
        if is_startup {
            // Initiate database maintenance tasks with a small delay at startup.
            let weak = Rc::downgrade(maintenance);
            task_queue.post_delayed(DATABASE_MAINTENANCE_DELAY, move || {
                if let Some(maintenance) = weak.upgrade() {
                    maintenance.execute_maintenance_tasks();
                }
            });
            return;
        }
        // This runs at least after a short time since initialization.
        maintenance.execute_maintenance_tasks();
    }

    /// `config_holder()`.
    pub fn config_holder(&self) -> &ConfigHolder {
        &self.config_holder
    }

    /// `client_result_prefs()`. None when the prefs were not made.
    pub fn client_result_prefs_mut(&mut self) -> Option<&mut ClientResultPrefs<'a>> {
        self.client_result_prefs.as_mut()
    }

    /// `cached_result_provider()`. None when it was not made.
    pub fn cached_result_provider(&self) -> Option<&CachedResultProvider> {
        self.cached_result_provider.as_ref()
    }

    /// `cached_result_writer()`. None when it was not made.
    pub fn cached_result_writer(&self) -> Option<&C::CachedResultWriter> {
        self.cached_result_writer.as_ref()
    }

    /// `model_manager()`.
    pub fn model_manager(&self) -> std::cell::RefMut<'_, C::ModelManager> {
        self.model_manager.borrow_mut()
    }

    /// `segment_info_database()`.
    pub fn segment_info_database(&self) -> &C::SegmentInfoDatabase {
        &self.segment_info_database
    }

    /// `signal_database()`.
    pub fn signal_database(&self) -> std::cell::RefMut<'_, C::SignalDatabase> {
        self.signal_database.borrow_mut()
    }

    /// `signal_storage_config()`.
    pub fn signal_storage_config(&self) -> std::cell::RefMut<'_, C::SignalStorageConfig> {
        self.signal_storage_config.borrow_mut()
    }

    /// `ukm_data_manager()`.
    pub fn ukm_data_manager(&self) -> &Rc<RefCell<C::UkmDataManager>> {
        &self.ukm_data_manager
    }

    /// `profile_id()`.
    pub fn profile_id(&self) -> &str {
        &self.profile_id
    }

    /// `set_cached_result_writer_for_testing`.
    pub fn set_cached_result_writer_for_testing(&mut self, writer: C::CachedResultWriter) {
        self.cached_result_writer = Some(writer);
    }

    /// `set_cached_result_provider_for_testing`.
    pub fn set_cached_result_provider_for_testing(&mut self, provider: CachedResultProvider) {
        self.cached_result_provider = Some(provider);
    }

    /// `set_profile_id_for_testing`.
    pub fn set_profile_id_for_testing(&mut self, profile_id: &str) {
        self.profile_id = profile_id.to_string();
    }
}

impl<C: StorageComponents> Drop for StorageService<'_, C> {
    /// `~StorageService`: releases the reference on the UKM manager.
    fn drop(&mut self) {
        self.ukm_data_manager.borrow_mut().remove_ref();
    }
}

/// `MaybeFinishInitialization`. Once all three databases have called back, the
/// model manager is initialized when all succeeded, and the callback runs.
/// Nothing runs before all three have called back.
fn finish_if_all_initialized<C: StorageComponents>(state: &Rc<RefCell<InitState<C>>>) {
    let (callback, model_manager, init_success) = {
        let mut init = state.borrow_mut();
        let (Some(segment_info), Some(signal), Some(signal_storage_config)) = (
            init.segment_info_database_initialized,
            init.signal_database_initialized,
            init.signal_storage_config_initialized,
        ) else {
            return;
        };
        let init_success = segment_info && signal && signal_storage_config;
        (
            init.init_callback.take(),
            init.model_manager.clone(),
            init_success,
        )
    };
    // The borrow of the state is released before any callback runs, so that a
    // callback may use the service.
    if init_success {
        model_manager.borrow_mut().initialize();
    }
    if let Some(callback) = callback {
        callback(init_success);
    }
}
