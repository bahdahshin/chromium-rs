// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `crypto/nss_util_chromeos.cc`: the ChromeOS token manager, which
//! opens the NSS databases of the users, and the TPM token of the system.
//!
//! The C++ keeps the state in a leaky singleton, and its free functions call
//! it. Here the state is [`ChromeOsTokenManager`], a value that the caller owns,
//! and the free functions are its methods. The manager is not shared between
//! threads, which the C++ also requires.
//!
//! The NSS calls are the trait [`ChromeOsNssLibrary`]. The caller supplies them,
//! because the NSS handle of `crypto-s1` is not public.
//!
//! Where the C++ runs work on the thread pool and then replies on the
//! current sequence, the work runs at once on the calling thread, since NSS
//! slot handles cannot move between threads. The reply is queued as a posted
//! task, which [`ChromeOsTokenManager::run_posted_tasks`] runs. Tasks that the
//! C++ posts to the current sequence are queued in the same way.
//!
//! Not ported: the thread checker, `ScopedAllowBlockingForNSS`, and logging.

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// The NSS calls that this file makes.
pub trait ChromeOsNssLibrary {
    /// `PK11SlotInfo`, an owned reference to a slot (`ScopedPK11Slot`).
    type Slot: 'static;
    /// `SECMODModule`, the Chaps module.
    type Module: 'static;

    /// `EnsureNSSInit()`: sets up NSS once.
    fn ensure_nss_init(&self);

    /// `PK11_ReferenceSlot(slot)`: a new reference to the same slot.
    fn reference_slot(&self, slot: &Self::Slot) -> Self::Slot;

    /// `OpenSoftwareNSSDB(path, description)`: opens the database at `path`.
    /// `None` on failure.
    fn open_software_nss_db(&self, path: &Path, description: &str) -> Option<Self::Slot>;

    /// `CloseSoftwareNSSDB(slot)`. Returns true on success.
    fn close_software_nss_db(&self, slot: &Self::Slot) -> bool;

    /// `LoadChaps()`: the Chaps module, or `None` when NSS does not load it.
    fn load_chaps(&mut self) -> Option<Self::Module>;

    /// `GetChapsSlot(chaps_module, slot_id)`. `None` when the slot is not found.
    fn get_chaps_slot(&mut self, module: &Self::Module, slot_id: u64) -> Option<Self::Slot>;
}

/// `SlotReadyCallback`: receives a new reference to the private slot.
pub type SlotReadyCallback<S> = Box<dyn FnOnce(Option<S>)>;

/// `GetSoftwareNSSDBPath`: the database directory of a profile.
pub fn get_software_nss_db_path(profile_directory_path: &Path) -> PathBuf {
    profile_directory_path.join(".pki").join("nssdb")
}

/// `ChromeOSUserData`: the slots of one user.
struct ChromeOsUserData<S> {
    public_slot: Option<S>,
    private_slot: Option<S>,
    private_slot_initialization_started: bool,
    slot_ready_callbacks: Vec<SlotReadyCallback<S>>,
}

impl<S: 'static> ChromeOsUserData<S> {
    fn new(public_slot: Option<S>) -> Self {
        Self {
            public_slot,
            private_slot: None,
            private_slot_initialization_started: false,
            slot_ready_callbacks: Vec::new(),
        }
    }

    /// `GetPublicSlot()`: a new reference to the public slot.
    fn get_public_slot<N: ChromeOsNssLibrary<Slot = S>>(&self, nss: &N) -> Option<S> {
        self.public_slot
            .as_ref()
            .map(|slot| nss.reference_slot(slot))
    }

    /// `GetPrivateSlot(callback)`: a new reference to the private slot if it is
    /// set. Otherwise the callback is kept, and it runs when the slot is set.
    fn get_private_slot<N: ChromeOsNssLibrary<Slot = S>>(
        &mut self,
        nss: &N,
        callback: Option<SlotReadyCallback<S>>,
    ) -> Option<S> {
        if let Some(slot) = self.private_slot.as_ref() {
            return Some(nss.reference_slot(slot));
        }
        if let Some(callback) = callback {
            self.slot_ready_callbacks.push(callback);
        }
        None
    }

    /// `SetPrivateSlot(slot)`: sets the private slot, and runs the callbacks
    /// that wait for it, in order.
    fn set_private_slot<N: ChromeOsNssLibrary<Slot = S>>(&mut self, nss: &N, slot: Option<S>) {
        debug_assert!(self.private_slot.is_none());
        self.private_slot = slot;
        let callbacks = std::mem::take(&mut self.slot_ready_callbacks);
        for callback in callbacks {
            callback(
                self.private_slot
                    .as_ref()
                    .map(|slot| nss.reference_slot(slot)),
            );
        }
    }
}

/// `TPMModuleAndSlot`: the values that the work on the thread pool takes and
/// gives back.
struct TpmModuleAndSlot<N: ChromeOsNssLibrary> {
    chaps_module: Option<Rc<N::Module>>,
    tpm_slot: Option<N::Slot>,
}

/// `ChromeOSTokenManager::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// Initial state.
    InitializationNotStarted,
    /// Initialization of the TPM token was started.
    InitializationStarted,
    /// The TPM token was initialized, but is not yet available to the users.
    TpmTokenInitialized,
    /// The TPM token is enabled. This is a final state.
    TpmTokenEnabled,
    /// The TPM token will never be enabled. This is a final state.
    TpmTokenDisabled,
}

/// `ChromeOSTokenManager`, with the free functions of the file as methods.
/// A task that runs on the manager.
type ManagerTask<N> = Box<dyn FnOnce(&mut ChromeOsTokenManager<N>)>;

pub struct ChromeOsTokenManager<N: ChromeOsNssLibrary> {
    nss: N,
    state: State,
    tpm_ready_callbacks: Vec<ManagerTask<N>>,
    chaps_module: Option<Rc<N::Module>>,
    system_slot: Option<N::Slot>,
    user_map: BTreeMap<String, ChromeOsUserData<N::Slot>>,
    prepared_test_private_slot: Option<N::Slot>,
    /// `ChromeOSTokenManagerDataForTesting::test_system_slot`.
    test_system_slot: Option<N::Slot>,
    posted_tasks: VecDeque<ManagerTask<N>>,
}

impl<N: ChromeOsNssLibrary + 'static> ChromeOsTokenManager<N> {
    /// Creates the manager. Sets up NSS, as the C++ constructor does.
    pub fn new(nss: N) -> Self {
        nss.ensure_nss_init();
        Self {
            nss,
            state: State::InitializationNotStarted,
            tpm_ready_callbacks: Vec::new(),
            chaps_module: None,
            system_slot: None,
            user_map: BTreeMap::new(),
            prepared_test_private_slot: None,
            test_system_slot: None,
            posted_tasks: VecDeque::new(),
        }
    }

    /// Runs the posted tasks, in order, including the tasks that they post.
    pub fn run_posted_tasks(&mut self) {
        while let Some(task) = self.posted_tasks.pop_front() {
            task(self);
        }
    }

    fn post_task(&mut self, task: impl FnOnce(&mut ChromeOsTokenManager<N>) + 'static) {
        self.posted_tasks.push_back(Box::new(task));
    }

    /// `OpenPersistentNSSDBForPath`.
    fn open_persistent_nssdb_for_path(&self, db_name: &str, path: &Path) -> Option<N::Slot> {
        let nssdb_path = get_software_nss_db_path(path);
        if std::fs::create_dir_all(&nssdb_path).is_err() {
            return None;
        }
        self.nss.open_software_nss_db(&nssdb_path, db_name)
    }

    /// `InitializeTPMTokenInThreadPool`: loads Chaps if it is not loaded, and
    /// finds the slot.
    fn initialize_tpm_token_in_thread_pool(
        nss: &mut N,
        token_slot_id: u64,
        args: &mut TpmModuleAndSlot<N>,
    ) {
        if args.chaps_module.is_none() {
            args.chaps_module = nss.load_chaps().map(Rc::new);
        }
        if let Some(module) = args.chaps_module.clone() {
            args.tpm_slot = nss.get_chaps_slot(&module, token_slot_id);
        }
    }

    /// `InitializeTPMTokenAndSystemSlot`.
    pub fn initialize_tpm_token_and_system_slot(
        &mut self,
        system_slot_id: u64,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        debug_assert_eq!(self.state, State::InitializationNotStarted);
        self.state = State::InitializationStarted;
        let mut args = TpmModuleAndSlot::<N> {
            chaps_module: self.chaps_module.clone(),
            tpm_slot: None,
        };
        Self::initialize_tpm_token_in_thread_pool(&mut self.nss, system_slot_id, &mut args);
        self.post_task(move |manager| {
            manager.on_initialized_tpm_token_and_system_slot(callback, args)
        });
    }

    /// `OnInitializedTPMTokenAndSystemSlot`: the reply of the initialization.
    fn on_initialized_tpm_token_and_system_slot(
        &mut self,
        callback: Box<dyn FnOnce(bool)>,
        args: TpmModuleAndSlot<N>,
    ) {
        self.chaps_module = args.chaps_module;
        self.system_slot = if self.test_system_slot.is_some() {
            // The tests pretend that their test database is the system slot.
            self.test_system_slot
                .as_ref()
                .map(|slot| self.nss.reference_slot(slot))
        } else {
            args.tpm_slot
        };
        if self.system_slot.is_some() {
            self.state = State::TpmTokenInitialized;
        }
        callback(self.system_slot.is_some());
    }

    /// `FinishInitializingTPMTokenAndSystemSlot`.
    pub fn finish_initializing_tpm_token_and_system_slot(&mut self) {
        debug_assert!(!self.is_initialization_finished());
        // Without a TPM, a test system slot that was prepared is used.
        if self.system_slot.is_none() {
            if let Some(test_slot) = self.test_system_slot.as_ref() {
                self.system_slot = Some(self.nss.reference_slot(test_slot));
            }
        }
        self.state = if self.state == State::TpmTokenInitialized {
            State::TpmTokenEnabled
        } else {
            State::TpmTokenDisabled
        };
        self.notify_tpm_ready();
    }

    /// Runs the callbacks that wait for the TPM token, in order.
    fn notify_tpm_ready(&mut self) {
        let callbacks = std::mem::take(&mut self.tpm_ready_callbacks);
        for callback in callbacks {
            callback(self);
        }
    }

    /// `IsTPMTokenEnabled`: calls `callback` with whether the TPM token is
    /// enabled, once the initialization has finished.
    pub fn is_tpm_token_enabled(&mut self, callback: Box<dyn FnOnce(bool)>) {
        if !self.is_initialization_finished() {
            // Call back to this method when the initialization has finished.
            self.tpm_ready_callbacks.push(Box::new(
                move |manager: &mut ChromeOsTokenManager<N>| manager.is_tpm_token_enabled(callback),
            ));
            return;
        }
        let enabled = self.state == State::TpmTokenEnabled;
        self.post_task(move |_| callback(enabled));
    }

    /// `InitializeNSSForChromeOSUser`.
    pub fn initialize_nss_for_chromeos_user(&mut self, username_hash: &str, path: &Path) -> bool {
        if self.user_map.contains_key(username_hash) {
            // This user already exists in the mapping.
            return false;
        }
        let db_name = format!("UserNSSDB {username_hash}");
        let public_slot = self.open_persistent_nssdb_for_path(&db_name, path);
        self.initialize_nss_for_chromeos_user_with_slot(username_hash, public_slot)
    }

    /// `InitializeNSSForChromeOSUserWithSlot`.
    pub fn initialize_nss_for_chromeos_user_with_slot(
        &mut self,
        username_hash: &str,
        public_slot: Option<N::Slot>,
    ) -> bool {
        if self.user_map.contains_key(username_hash) {
            // This user already exists in the mapping.
            return false;
        }
        self.user_map
            .insert(username_hash.to_owned(), ChromeOsUserData::new(public_slot));
        true
    }

    /// `ShouldInitializeTPMForChromeOSUser`.
    pub fn should_initialize_tpm_for_chromeos_user(&self, username_hash: &str) -> bool {
        self.user_map
            .get(username_hash)
            .is_some_and(|user| !user.private_slot_initialization_started)
    }

    /// `WillInitializeTPMForChromeOSUser`.
    pub fn will_initialize_tpm_for_chromeos_user(&mut self, username_hash: &str) {
        if let Some(user) = self.user_map.get_mut(username_hash) {
            user.private_slot_initialization_started = true;
        }
    }

    /// `InitializeTPMForChromeOSUser`. Does nothing without a Chaps module.
    pub fn initialize_tpm_for_chromeos_user(&mut self, username_hash: &str, slot_id: u64) {
        let Some(chaps_module) = self.chaps_module.clone() else {
            return;
        };
        let mut args = TpmModuleAndSlot::<N> {
            chaps_module: Some(chaps_module),
            tpm_slot: None,
        };
        Self::initialize_tpm_token_in_thread_pool(&mut self.nss, slot_id, &mut args);
        let username_hash = username_hash.to_owned();
        self.post_task(move |manager| {
            manager.on_initialized_tpm_for_chromeos_user(&username_hash, args)
        });
    }

    /// `OnInitializedTPMForChromeOSUser`: the reply of the user's TPM slot.
    fn on_initialized_tpm_for_chromeos_user(
        &mut self,
        username_hash: &str,
        mut args: TpmModuleAndSlot<N>,
    ) {
        if let Some(user) = self.user_map.get_mut(username_hash) {
            user.set_private_slot(&self.nss, args.tpm_slot.take());
        }
    }

    /// `InitializePrivateSoftwareSlotForChromeOSUser`: the private slot is the
    /// prepared test slot, if there is one, and the public slot otherwise.
    pub fn initialize_private_software_slot_for_chromeos_user(&mut self, username_hash: &str) {
        let Some(user) = self.user_map.get_mut(username_hash) else {
            return;
        };
        if let Some(prepared) = self.prepared_test_private_slot.take() {
            user.set_private_slot(&self.nss, Some(prepared));
            return;
        }
        let public_slot = user.get_public_slot(&self.nss);
        user.set_private_slot(&self.nss, public_slot);
    }

    /// `GetPublicSlotForChromeOSUser`.
    pub fn get_public_slot_for_chromeos_user(&self, username_hash: &str) -> Option<N::Slot> {
        if username_hash.is_empty() {
            return None;
        }
        self.user_map
            .get(username_hash)
            .and_then(|user| user.get_public_slot(&self.nss))
    }

    /// `GetPrivateSlotForChromeOSUser`. An empty hash gives `None`, and calls
    /// the callback with `None` as a posted task.
    pub fn get_private_slot_for_chromeos_user(
        &mut self,
        username_hash: &str,
        callback: Option<SlotReadyCallback<N::Slot>>,
    ) -> Option<N::Slot> {
        if username_hash.is_empty() {
            if let Some(callback) = callback {
                self.post_task(move |_| callback(None));
            }
            return None;
        }
        let nss = &self.nss;
        self.user_map
            .get_mut(username_hash)
            .and_then(|user| user.get_private_slot(nss, callback))
    }

    /// The destructor of `ChromeOSUserData`: closes the public database of the
    /// user, and then releases its slots.
    fn destroy_user(&self, user: ChromeOsUserData<N::Slot>) {
        if let Some(public_slot) = user.public_slot.as_ref() {
            // The C++ destructor logs a failure, and goes on.
            let _closed = self.nss.close_software_nss_db(public_slot);
        }
    }

    /// `CloseChromeOSUserForTesting`. Closes the public database of the user.
    ///
    /// # Panics
    ///
    /// Panics if the user is not open.
    pub fn close_chromeos_user_for_testing(&mut self, username_hash: &str) {
        let user = self.user_map.remove(username_hash);
        let Some(user) = user else {
            panic!("CloseChromeOSUserForTesting: the user is not open");
        };
        self.destroy_user(user);
    }

    /// `GetSystemNSSKeySlot`: calls `callback` with a new reference to the
    /// system slot, once the initialization has finished.
    pub fn get_system_nss_key_slot(&mut self, callback: Box<dyn FnOnce(Option<N::Slot>)>) {
        if !self.is_initialization_finished() {
            // Call back to this method when the initialization has finished.
            self.tpm_ready_callbacks.push(Box::new(
                move |manager: &mut ChromeOsTokenManager<N>| {
                    manager.get_system_nss_key_slot(callback)
                },
            ));
            return;
        }
        let system_slot = self
            .system_slot
            .as_ref()
            .map(|slot| self.nss.reference_slot(slot));
        self.post_task(move |_| callback(system_slot));
    }

    /// `ResetSystemSlotForTesting`: clears the system slot and the test system
    /// slot.
    pub fn reset_system_slot_for_testing(&mut self) {
        self.system_slot = None;
        self.test_system_slot = None;
    }

    /// `ResetTokenManagerForTesting`: returns the manager to its initial state.
    /// Also clears the system slot and the test system slot.
    ///
    /// # Panics
    ///
    /// Panics if the Chaps module is loaded, which is not supported yet.
    pub fn reset_token_manager_for_testing(&mut self) {
        self.state = State::InitializationNotStarted;
        assert!(
            self.chaps_module.is_none(),
            "configuring the Chaps module for tests is not supported"
        );
        // Outstanding callbacks must not run between tests.
        self.tpm_ready_callbacks.clear();
        // `chromeos_user_map_.clear()` destroys each user, which closes its
        // public database.
        for (_, user) in std::mem::take(&mut self.user_map) {
            self.destroy_user(user);
        }
        self.reset_system_slot_for_testing();
        self.prepared_test_private_slot = None;
    }

    /// `PrepareSystemSlotForTesting`: the slot that stands in for the system
    /// slot. Set it before the initialization starts.
    pub fn prepare_system_slot_for_testing(&mut self, slot: Option<N::Slot>) {
        debug_assert!(self.test_system_slot.is_none());
        debug_assert!(!self.is_initialization_started());
        self.test_system_slot = slot;
    }

    /// `SetPrivateSoftwareSlotForChromeOSUserForTesting`. The slot is used by
    /// the next initialization of a private software slot.
    pub fn set_private_software_slot_for_chromeos_user_for_testing(
        &mut self,
        slot: Option<N::Slot>,
    ) {
        // A prepared slot must not be overwritten. Unsetting is allowed.
        debug_assert!(slot.is_none() || self.prepared_test_private_slot.is_none());
        self.prepared_test_private_slot = slot;
    }

    /// `IsInitializationStarted`.
    pub fn is_initialization_started(&self) -> bool {
        self.state != State::InitializationNotStarted
    }

    /// `IsInitializationFinished`.
    fn is_initialization_finished(&self) -> bool {
        matches!(self.state, State::TpmTokenEnabled | State::TpmTokenDisabled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct FakeSlot {
        id: u32,
    }

    /// An NSS library with slots that are numbered. Chaps has slot 5 only.
    #[derive(Default)]
    struct FakeNss {
        next_id: Cell<u32>,
        opened: RefCell<Vec<String>>,
        closed: RefCell<Vec<u32>>,
        chaps_loads: Cell<u32>,
    }

    impl FakeNss {
        fn new_slot(&self) -> FakeSlot {
            let id = self.next_id.get() + 1;
            self.next_id.set(id);
            FakeSlot { id }
        }
    }

    impl ChromeOsNssLibrary for FakeNss {
        type Slot = FakeSlot;
        type Module = u32;

        fn ensure_nss_init(&self) {}

        fn reference_slot(&self, slot: &FakeSlot) -> FakeSlot {
            slot.clone()
        }

        fn open_software_nss_db(&self, path: &Path, description: &str) -> Option<FakeSlot> {
            self.opened
                .borrow_mut()
                .push(format!("{} {}", path.display(), description));
            Some(self.new_slot())
        }

        fn close_software_nss_db(&self, slot: &FakeSlot) -> bool {
            self.closed.borrow_mut().push(slot.id);
            true
        }

        fn load_chaps(&mut self) -> Option<u32> {
            self.chaps_loads.set(self.chaps_loads.get() + 1);
            Some(9)
        }

        fn get_chaps_slot(&mut self, module: &u32, slot_id: u64) -> Option<FakeSlot> {
            (*module == 9 && slot_id == 5).then_some(FakeSlot { id: 100 })
        }
    }

    type Log = Rc<RefCell<Vec<String>>>;

    fn collector() -> (Log, Log) {
        let log = Rc::new(RefCell::new(Vec::new()));
        (Rc::clone(&log), log)
    }

    #[test]
    fn software_db_path_is_under_the_profile() {
        assert_eq!(
            PathBuf::from("/profile/.pki/nssdb"),
            get_software_nss_db_path(Path::new("/profile"))
        );
    }

    #[test]
    fn tpm_initialization_replies_as_a_posted_task() {
        let mut manager = ChromeOsTokenManager::new(FakeNss::default());
        let (log, reply_log) = collector();
        manager.initialize_tpm_token_and_system_slot(
            5,
            Box::new(move |ok: bool| reply_log.borrow_mut().push(format!("init {ok}"))),
        );
        assert!(log.borrow().is_empty());
        manager.run_posted_tasks();
        assert_eq!(vec!["init true".to_owned()], *log.borrow());
        assert!(manager.is_initialization_started());
    }

    #[test]
    fn tpm_initialization_without_the_slot_fails() {
        let mut manager = ChromeOsTokenManager::new(FakeNss::default());
        let (log, reply_log) = collector();
        manager.initialize_tpm_token_and_system_slot(
            6,
            Box::new(move |ok: bool| reply_log.borrow_mut().push(format!("init {ok}"))),
        );
        manager.run_posted_tasks();
        assert_eq!(vec!["init false".to_owned()], *log.borrow());
        manager.finish_initializing_tpm_token_and_system_slot();
        let (enabled_log, enabled_reply) = collector();
        manager.is_tpm_token_enabled(Box::new(move |enabled: bool| {
            enabled_reply
                .borrow_mut()
                .push(format!("enabled {enabled}"));
        }));
        manager.run_posted_tasks();
        assert_eq!(vec!["enabled false".to_owned()], *enabled_log.borrow());
    }

    #[test]
    fn tpm_enabled_waits_for_the_initialization() {
        let mut manager = ChromeOsTokenManager::new(FakeNss::default());
        let (log, reply_log) = collector();
        manager.is_tpm_token_enabled(Box::new(move |enabled: bool| {
            reply_log.borrow_mut().push(format!("enabled {enabled}"));
        }));
        manager.run_posted_tasks();
        assert!(log.borrow().is_empty());
        manager.initialize_tpm_token_and_system_slot(5, Box::new(|_: bool| {}));
        manager.run_posted_tasks();
        manager.finish_initializing_tpm_token_and_system_slot();
        manager.run_posted_tasks();
        assert_eq!(vec!["enabled true".to_owned()], *log.borrow());
    }

    #[test]
    fn system_slot_is_a_new_reference_once_initialized() {
        let mut manager = ChromeOsTokenManager::new(FakeNss::default());
        let (log, reply_log) = collector();
        manager.get_system_nss_key_slot(Box::new(move |slot: Option<FakeSlot>| {
            reply_log.borrow_mut().push(format!("{slot:?}"));
        }));
        manager.initialize_tpm_token_and_system_slot(5, Box::new(|_: bool| {}));
        manager.run_posted_tasks();
        manager.finish_initializing_tpm_token_and_system_slot();
        manager.run_posted_tasks();
        assert_eq!(
            vec![format!("{:?}", Some(FakeSlot { id: 100 }))],
            *log.borrow()
        );
    }

    #[test]
    fn user_is_initialized_once() {
        let mut manager = ChromeOsTokenManager::new(FakeNss::default());
        assert!(manager.initialize_nss_for_chromeos_user_with_slot("a", None));
        assert!(!manager.initialize_nss_for_chromeos_user_with_slot("a", None));
        assert!(manager.should_initialize_tpm_for_chromeos_user("a"));
        manager.will_initialize_tpm_for_chromeos_user("a");
        assert!(!manager.should_initialize_tpm_for_chromeos_user("a"));
    }

    #[test]
    fn empty_hash_has_no_public_slot() {
        let mut manager = ChromeOsTokenManager::new(FakeNss::default());
        let slot = manager.nss.new_slot();
        assert!(manager.initialize_nss_for_chromeos_user_with_slot("a", Some(slot.clone())));
        assert_eq!(Some(slot), manager.get_public_slot_for_chromeos_user("a"));
        assert_eq!(None, manager.get_public_slot_for_chromeos_user(""));
        assert_eq!(None, manager.get_public_slot_for_chromeos_user("missing"));
    }

    #[test]
    fn private_slot_defaults_to_the_public_slot() {
        let mut manager = ChromeOsTokenManager::new(FakeNss::default());
        let slot = manager.nss.new_slot();
        manager.initialize_nss_for_chromeos_user_with_slot("a", Some(slot.clone()));
        manager.initialize_private_software_slot_for_chromeos_user("a");
        assert_eq!(
            Some(slot),
            manager.get_private_slot_for_chromeos_user("a", None)
        );
    }

    #[test]
    fn private_slot_callback_runs_when_the_slot_is_set() {
        let mut manager = ChromeOsTokenManager::new(FakeNss::default());
        let slot = manager.nss.new_slot();
        manager.initialize_nss_for_chromeos_user_with_slot("a", Some(slot.clone()));
        let (log, reply_log) = collector();
        let waiting = manager.get_private_slot_for_chromeos_user(
            "a",
            Some(Box::new(move |slot: Option<FakeSlot>| {
                reply_log.borrow_mut().push(format!("{slot:?}"));
            })),
        );
        assert_eq!(None, waiting);
        assert!(log.borrow().is_empty());
        manager.set_private_software_slot_for_chromeos_user_for_testing(Some(FakeSlot { id: 77 }));
        manager.initialize_private_software_slot_for_chromeos_user("a");
        assert_eq!(
            vec![format!("{:?}", Some(FakeSlot { id: 77 }))],
            *log.borrow()
        );
    }

    #[test]
    fn close_removes_the_user() {
        let mut manager = ChromeOsTokenManager::new(FakeNss::default());
        manager.initialize_nss_for_chromeos_user_with_slot("a", None);
        manager.close_chromeos_user_for_testing("a");
        assert!(manager.initialize_nss_for_chromeos_user_with_slot("a", None));
    }

    #[test]
    fn close_closes_the_public_database() {
        let mut manager = ChromeOsTokenManager::new(FakeNss::default());
        let slot = manager.nss.new_slot();
        manager.initialize_nss_for_chromeos_user_with_slot("a", Some(slot.clone()));
        manager.close_chromeos_user_for_testing("a");
        assert_eq!(vec![slot.id], *manager.nss.closed.borrow());
    }

    #[test]
    fn reset_closes_the_public_database_of_every_user() {
        let mut manager = ChromeOsTokenManager::new(FakeNss::default());
        let slot_a = manager.nss.new_slot();
        let slot_b = manager.nss.new_slot();
        manager.initialize_nss_for_chromeos_user_with_slot("b", Some(slot_b.clone()));
        manager.initialize_nss_for_chromeos_user_with_slot("a", Some(slot_a.clone()));
        manager.initialize_nss_for_chromeos_user_with_slot("c", None);
        manager.reset_token_manager_for_testing();
        // The users are closed in the order of their names, and a user without a
        // public database is not closed.
        assert_eq!(vec![slot_a.id, slot_b.id], *manager.nss.closed.borrow());
        assert!(manager.initialize_nss_for_chromeos_user_with_slot("a", None));
    }

    #[test]
    fn reset_clears_users_and_state() {
        let mut manager = ChromeOsTokenManager::new(FakeNss::default());
        manager.initialize_nss_for_chromeos_user_with_slot("a", None);
        manager.reset_token_manager_for_testing();
        assert!(!manager.is_initialization_started());
        assert!(manager.initialize_nss_for_chromeos_user_with_slot("a", None));
    }

    #[test]
    #[should_panic(expected = "configuring the Chaps module for tests is not supported")]
    fn reset_panics_when_chaps_is_loaded() {
        let mut manager = ChromeOsTokenManager::new(FakeNss::default());
        manager.initialize_tpm_token_and_system_slot(5, Box::new(|_: bool| {}));
        manager.run_posted_tasks();
        manager.reset_token_manager_for_testing();
    }
}
