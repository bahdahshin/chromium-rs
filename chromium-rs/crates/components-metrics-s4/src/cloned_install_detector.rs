//! Port of `components/metrics/cloned_install_detector.h` and `.cc`.
//!
//! The C++ code posts the machine id lookup to a thread pool and replies on
//! the calling sequence. Here both steps are posted to the [`TaskQueue`] that
//! the caller gives, in that order. The reply still runs after the lookup, on
//! the same sequence. If the detector is dropped before the reply, the reply
//! does nothing, as the C++ `WeakPtr` does.
//!
//! The C++ `base::HashMetricName` is supplied as a [`MetricNameHasher`], and
//! the time as a [`Clock`]. The default `MachineIdProvider()` is passed to
//! [`ClonedInstallDetector::new`] instead of being built on each call.
//! `CHECK_IS_TEST()` is not ported: the test override is only set by tests.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::observers::{CallbackList, Subscription};
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, Time, TimeDelta};
use components_metrics_s1::metrics_pref_names::prefs;
use components_metrics_s3::histogram_encoder::MetricNameHasher;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_service::PrefService;

use crate::machine_id_provider::MachineIdProvider;

thread_local! {
    /// `g_machine_id_provider_for_testing`. Per thread, so that tests on
    /// several threads do not share it.
    static MACHINE_ID_PROVIDER_FOR_TESTING: RefCell<Option<Rc<dyn MachineIdProvider>>> =
        const { RefCell::new(None) };
}

/// `UMA.MachineIdState`: the state of generating a machine id and comparing
/// it to a stored value. The values are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
enum MachineIdState {
    GenerationFailed = 0,
    NoStoredValue = 1,
    Changed = 2,
    Unchanged = 3,
}

/// `IdEnumSize`: the number of `MachineIdState` values.
const ID_ENUM_SIZE: i64 = 4;

/// `metrics::ClonedInstallInfo`: fields in prefs that are reported in the
/// system profile.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClonedInstallInfo {
    /// The start of the latest session during which the install was detected
    /// as cloned.
    pub last_detection_timestamp: i64,
    pub last_reset_timestamp: i64,
    pub first_reset_timestamp: i64,
    pub reset_count: i32,
}

/// `kMetricsResetIds`-style state shared with the posted tasks.
struct State {
    /// Indicates that we detected a cloned install during the current session.
    detected_this_session: Cell<bool>,
    /// Cached result of checking `prefs::kMetricsResetIds` for this session.
    should_reset_client_ids: Cell<Option<bool>>,
    /// Cached result of checking `prefs::kMetricsResetUkmClientId` once set.
    should_reset_ukm_client_id: Cell<bool>,
    callback_list: CallbackList<()>,
    histograms: Histograms,
    clock: Rc<dyn Clock>,
    hasher: Rc<dyn MetricNameHasher>,
}

/// `metrics::ClonedInstallDetector`. It detects when the hardware running
/// Chrome changes.
pub struct ClonedInstallDetector {
    state: Rc<State>,
    queue: TaskQueue,
    machine_id_provider: Rc<dyn MachineIdProvider>,
}

impl ClonedInstallDetector {
    /// Creates a detector. Its tasks run on `queue`. `machine_id_provider` is
    /// used unless a test override is set. `hasher` stands for
    /// `base::HashMetricName`, and `clock` for `base::Time::Now()`.
    pub fn new(
        queue: TaskQueue,
        histograms: Histograms,
        clock: Rc<dyn Clock>,
        hasher: Rc<dyn MetricNameHasher>,
        machine_id_provider: Rc<dyn MachineIdProvider>,
    ) -> Self {
        Self {
            state: Rc::new(State {
                detected_this_session: Cell::new(false),
                should_reset_client_ids: Cell::new(None),
                should_reset_ukm_client_id: Cell::new(false),
                callback_list: CallbackList::default(),
                histograms,
                clock,
                hasher,
            }),
            queue,
            machine_id_provider,
        }
    }

    /// `HasMachineId`: whether the provider in use has a machine id.
    fn has_machine_id(&self) -> bool {
        self.provider().has_id()
    }

    /// `CheckForClonedInstall`: posts a task to generate a machine ID and
    /// store it to a local state pref. If the newly generated ID is different
    /// than the previously stored one, then the install is considered cloned.
    /// The ID is a 24-bit value based off of machine characteristics. This
    /// value should never be sent over the network.
    pub fn check_for_cloned_install(&self, local_state: Rc<PrefService>) {
        if !self.has_machine_id() {
            return;
        }
        let provider = self.provider();
        let clock = self.state.clock.clone();
        let histograms = self.state.histograms.clone();
        let check_initiated_timestamp = self.state.clock.now();
        let weak: Weak<State> = Rc::downgrade(&self.state);
        self.queue.post(move || {
            // The lookup, which the C++ runs on a thread pool.
            let raw_id = get_machine_id(provider.as_ref(), clock.as_ref(), &histograms);
            // The reply, which the C++ runs on this sequence if the detector
            // is still alive.
            if let Some(state) = weak.upgrade() {
                save_machine_id(&state, &local_state, check_initiated_timestamp, &raw_id);
            }
        });
    }

    /// The provider in use: the test override if one is set.
    fn provider(&self) -> Rc<dyn MachineIdProvider> {
        MACHINE_ID_PROVIDER_FOR_TESTING
            .with(|p| p.borrow().clone())
            .unwrap_or_else(|| self.machine_id_provider.clone())
    }

    /// `RegisterPrefs`.
    pub fn register_prefs(registry: &PrefRegistrySimple) {
        registry.register_boolean_pref(prefs::METRICS_RESET_IDS, false, 0);
        registry.register_boolean_pref(prefs::METRICS_RESET_UKM_CLIENT_ID, false, 0);
        registry.register_integer_pref(prefs::METRICS_MACHINE_ID, 0, 0);
        registry.register_integer_pref(prefs::CLONED_RESET_COUNT, 0, 0);
        registry.register_int64_pref(prefs::FIRST_CLONED_RESET_TIMESTAMP, 0, 0);
        registry.register_int64_pref(prefs::LAST_CLONED_RESET_TIMESTAMP, 0, 0);
        registry.register_int64_pref(
            prefs::SESSION_START_TIMESTAMP_FOR_LAST_CLONED_DETECTION,
            0,
            0,
        );
    }

    /// `ReadClonedInstallInfo`: reads the cloned install fields from
    /// `local_state`.
    pub fn read_cloned_install_info(local_state: &PrefService) -> ClonedInstallInfo {
        ClonedInstallInfo {
            last_detection_timestamp: local_state
                .get_int64(prefs::SESSION_START_TIMESTAMP_FOR_LAST_CLONED_DETECTION),
            last_reset_timestamp: local_state.get_int64(prefs::LAST_CLONED_RESET_TIMESTAMP),
            first_reset_timestamp: local_state.get_int64(prefs::FIRST_CLONED_RESET_TIMESTAMP),
            reset_count: local_state.get_integer(prefs::CLONED_RESET_COUNT),
        }
    }

    /// `ClearClonedInstallInfo`: clears the cloned install fields from
    /// `local_state`.
    pub fn clear_cloned_install_info(local_state: &PrefService) {
        local_state.clear_pref(prefs::CLONED_RESET_COUNT);
        local_state.clear_pref(prefs::FIRST_CLONED_RESET_TIMESTAMP);
        local_state.clear_pref(prefs::LAST_CLONED_RESET_TIMESTAMP);
        local_state.clear_pref(prefs::SESSION_START_TIMESTAMP_FOR_LAST_CLONED_DETECTION);
    }

    /// `RecordClonedInstallInfo`: updates the cloned install fields on reset.
    pub fn record_cloned_install_info(&self, local_state: &PrefService) {
        let cloned = Self::read_cloned_install_info(local_state);
        // Make sure that at the first time of reset, the first_timestamp
        // matches with the last_timestamp.
        let time = self.state.clock.now().to_time_t();
        // Only set the first reset timestamp when the client needs to be reset
        // due to cloned install for the first time.
        if cloned.reset_count == 0 {
            local_state.set_int64(prefs::FIRST_CLONED_RESET_TIMESTAMP, time);
        }
        local_state.set_int64(prefs::LAST_CLONED_RESET_TIMESTAMP, time);
        local_state.set_integer(prefs::CLONED_RESET_COUNT, cloned.reset_count + 1);
        if cloned.last_detection_timestamp == 0 {
            // The detection timestamp is expected to be set when the client is
            // flagged as a clone to be reset. It might be missing, especially
            // on older milestones, or if the user toggled UMA opt-in during
            // the session that detected the clone. The reset time is then used
            // as a fallback value. That is acceptable.
            local_state.set_int64(
                prefs::SESSION_START_TIMESTAMP_FOR_LAST_CLONED_DETECTION,
                time,
            );
        }
    }

    /// `ShouldResetClientIds`: returns true for the whole session if a cloned
    /// install was detected in a previous session and UMA client IDs should be
    /// reset in this session. Consumes `prefs::kMetricsResetIds` at most once
    /// per session and persists `prefs::kMetricsResetUkmClientId` when true.
    pub fn should_reset_client_ids(&self, local_state: &PrefService) -> bool {
        // Only check and consume `prefs::kMetricsResetIds` once per session,
        // before any mid-session clone detection can set it for the next
        // session.
        if self.state.should_reset_client_ids.get().is_none() {
            if self.state.detected_this_session.get() {
                self.state.should_reset_client_ids.set(Some(false));
            } else if local_state.has_pref_path(prefs::METRICS_RESET_IDS) {
                let reset = local_state.get_boolean(prefs::METRICS_RESET_IDS);
                self.state.should_reset_client_ids.set(Some(reset));
                local_state.clear_pref(prefs::METRICS_RESET_IDS);
                if reset {
                    // Persist a dedicated UKM reset flag so UKM still resets its
                    // client ID even if UKM is inactive during this session and
                    // only initializes in a later session.
                    local_state.set_boolean(prefs::METRICS_RESET_UKM_CLIENT_ID, true);
                }
            } else {
                self.state.should_reset_client_ids.set(Some(false));
            }
        }
        self.state.should_reset_client_ids.get().unwrap_or(false)
    }

    /// `ShouldResetUkmClientId`: returns true if UKM should reset its client
    /// ID due to a cloned install. Consumes `prefs::kMetricsResetUkmClientId`.
    pub fn should_reset_ukm_client_id(&self, local_state: &PrefService) -> bool {
        if local_state.has_pref_path(prefs::METRICS_RESET_UKM_CLIENT_ID) {
            self.state
                .should_reset_ukm_client_id
                .set(local_state.get_boolean(prefs::METRICS_RESET_UKM_CLIENT_ID));
            local_state.clear_pref(prefs::METRICS_RESET_UKM_CLIENT_ID);
        }
        self.state.should_reset_ukm_client_id.get()
    }

    /// `ClonedInstallDetectedInCurrentSession`.
    pub fn cloned_install_detected_in_current_session(&self) -> bool {
        self.state.detected_this_session.get()
    }

    /// `AddOnClonedInstallDetectedCallback`: adds a callback that is run if
    /// this install is detected as cloned during this session. If the
    /// detection already occurred, the callback runs immediately and None is
    /// returned, where C++ returns an empty subscription.
    pub fn add_on_cloned_install_detected_callback(
        &self,
        callback: Box<dyn FnOnce()>,
    ) -> Option<Subscription> {
        if self.state.detected_this_session.get() {
            // If this install has already been detected as cloned, run the
            // callback immediately.
            callback();
            return None;
        }
        // The list keeps `Fn` closures, so a one-shot callback is taken out
        // of its cell when it first runs.
        let callback = RefCell::new(Some(callback));
        Some(self.state.callback_list.add(move |_: &()| {
            let taken = callback.borrow_mut().take();
            if let Some(callback) = taken {
                callback();
            }
        }))
    }

    /// `SaveMachineIdForTesting`: runs `SaveMachineId` with the current time.
    pub fn save_machine_id_for_testing(&self, local_state: &PrefService, raw_id: &str) {
        save_machine_id(&self.state, local_state, self.state.clock.now(), raw_id);
    }

    /// `SetMachineIdProviderForTesting`: sets the provider that is used instead
    /// of the default ones on this thread. `None` removes it.
    pub fn set_machine_id_provider_for_testing(provider: Option<Rc<dyn MachineIdProvider>>) {
        MACHINE_ID_PROVIDER_FOR_TESTING.with(|p| *p.borrow_mut() = provider);
    }
}

/// `GetMachineId`: the raw machine id, with the time it took recorded to
/// `UMA.GetMachineIdDuration`.
fn get_machine_id(
    provider: &dyn MachineIdProvider,
    clock: &dyn Clock,
    histograms: &Histograms,
) -> String {
    let start = clock.now_ticks();
    let id = provider.get_machine_id();
    let elapsed = clock.now_ticks() - start;
    histograms.record("UMA.GetMachineIdDuration", elapsed.in_micros());
    id
}

/// `HashRawId`: keeps 24 bits of the hash of the raw id.
fn hash_raw_id(hasher: &dyn MetricNameHasher, value: &str) -> u32 {
    let hash = hasher.hash_metric_name(value);
    // Only use 24 bits from the 64-bit hash.
    (hash & ((1 << 24) - 1)) as u32
}

/// `LogMachineIdState`.
fn log_machine_id_state(histograms: &Histograms, state: MachineIdState) {
    histograms.record("UMA.MachineIdState", state as i64);
    debug_assert!((state as i64) < ID_ENUM_SIZE);
}

/// `LogCheckForClonedInstallDuration`.
fn log_check_for_cloned_install_duration(histograms: &Histograms, duration: TimeDelta) {
    histograms.record("UMA.CheckForClonedInstallDuration", duration.in_micros());
}

/// `SaveMachineId`: converts `raw_id` into a 24-bit hash and stores it in
/// `local_state`. `check_initiated_timestamp` is written to `local_state` if a
/// machine ID mismatch is detected.
fn save_machine_id(
    state: &State,
    local_state: &PrefService,
    check_initiated_timestamp: Time,
    raw_id: &str,
) {
    if raw_id.is_empty() {
        log_machine_id_state(&state.histograms, MachineIdState::GenerationFailed);
        local_state.clear_pref(prefs::METRICS_MACHINE_ID);
        return;
    }
    let hashed_id = hash_raw_id(state.hasher.as_ref(), raw_id);
    let mut id_state = MachineIdState::NoStoredValue;
    if local_state.has_pref_path(prefs::METRICS_MACHINE_ID) {
        if local_state.get_integer(prefs::METRICS_MACHINE_ID) != hashed_id as i32 {
            debug_assert!(!state.detected_this_session.get());
            id_state = MachineIdState::Changed;
            state.detected_this_session.set(true);
            local_state.set_boolean(prefs::METRICS_RESET_IDS, true);
            local_state.set_boolean(prefs::METRICS_RESET_UKM_CLIENT_ID, true);
            local_state.set_int64(
                prefs::SESSION_START_TIMESTAMP_FOR_LAST_CLONED_DETECTION,
                check_initiated_timestamp.to_time_t(),
            );
            // The callbacks run with no borrow held by this code.
            state.callback_list.notify(&());
        } else {
            id_state = MachineIdState::Unchanged;
        }
    }
    log_machine_id_state(&state.histograms, id_state);
    local_state.set_integer(prefs::METRICS_MACHINE_ID, hashed_id as i32);
    log_check_for_cloned_install_duration(
        &state.histograms,
        state.clock.now() - check_initiated_timestamp,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;
    use components_prefs_s1::persistent_pref_store::{
        PersistentPrefStore, PrefReadError, ReadErrorDelegate,
    };
    use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType};
    use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
    use components_prefs_s1::pref_store::PrefStore;
    use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
    use components_prefs_s1::{Dict, Value};
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;
    use std::cell::RefCell;

    /// `base::HashMetricName("test")` as the 64-bit value of the first eight
    /// bytes of the MD5 digest, big-endian. Its low 24 bits are
    /// `kTestHashedId`.
    const HASH_OF_TEST: u64 = 688_887_797_400_064_883;
    const TEST_RAW_ID: &str = "test";
    /// `kTestHashedId`: the hashed machine id for `kTestRawId`.
    const TEST_HASHED_ID: i32 = 2_216_819;

    /// A hasher that knows the one input the tests use.
    struct TestHasher;

    impl MetricNameHasher for TestHasher {
        fn hash_metric_name(&self, name: &str) -> u64 {
            assert_eq!(name, TEST_RAW_ID, "the tests only hash the test id");
            HASH_OF_TEST
        }
    }

    struct NoMachineId;

    impl MachineIdProvider for NoMachineId {
        fn has_id(&self) -> bool {
            false
        }
        fn get_machine_id(&self) -> String {
            String::new()
        }
    }

    /// A user pref store that keeps its values in memory. It has no disk, so
    /// the reads and writes are synchronous.
    #[derive(Default)]
    struct MemoryPrefStore {
        values: RefCell<Dict>,
    }

    impl PrefStore for MemoryPrefStore {
        fn get_value(&self, key: &str) -> Option<Value> {
            self.values.borrow().get(key).cloned()
        }
        fn get_values(&self) -> Dict {
            self.values.borrow().clone()
        }
    }

    impl WriteablePrefStore for MemoryPrefStore {
        fn set_value(&self, key: &str, value: Value, _flags: u32) {
            self.values.borrow_mut().insert(key.to_string(), value);
        }
        fn remove_value(&self, key: &str, _flags: u32) {
            self.values.borrow_mut().remove(key);
        }
        fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
            match self.values.borrow_mut().get_mut(key) {
                Some(value) => {
                    visit(value);
                    true
                }
                None => false,
            }
        }
        fn report_value_changed(&self, _key: &str, _flags: u32) {}
        fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
            self.values.borrow_mut().insert(key.to_string(), value);
        }
        fn remove_values_by_prefix_silently(&self, prefix: &str) {
            self.values
                .borrow_mut()
                .retain(|key, _| !key.starts_with(prefix));
        }
    }

    impl PersistentPrefStore for MemoryPrefStore {
        fn read_only(&self) -> bool {
            false
        }
        fn get_read_error(&self) -> PrefReadError {
            PrefReadError::None
        }
        fn read_prefs(&self) -> PrefReadError {
            PrefReadError::None
        }
        fn read_prefs_async(&self, _error_delegate: Option<Box<dyn ReadErrorDelegate>>) {}
        fn schedule_pending_lossy_writes(&self) {}
        fn on_store_deletion_from_disk(&self) {}
        fn has_read_error_delegate(&self) -> bool {
            false
        }
    }

    /// Registers the prefs of `ClonedInstallDetector::register_prefs`, which
    /// `PrefRegistrySimple` registers in the same way: the int64 prefs are
    /// strings with `RegisteredPrefType::Int64`.
    fn register_test_prefs(registry: &PrefRegistry) {
        registry.register_preference(
            prefs::METRICS_RESET_IDS,
            Value::Bool(false),
            0,
            RegisteredPrefType::Other,
        );
        registry.register_preference(
            prefs::METRICS_RESET_UKM_CLIENT_ID,
            Value::Bool(false),
            0,
            RegisteredPrefType::Other,
        );
        registry.register_preference(
            prefs::METRICS_MACHINE_ID,
            Value::Int(0),
            0,
            RegisteredPrefType::Other,
        );
        registry.register_preference(
            prefs::CLONED_RESET_COUNT,
            Value::Int(0),
            0,
            RegisteredPrefType::Other,
        );
        for path in [
            prefs::FIRST_CLONED_RESET_TIMESTAMP,
            prefs::LAST_CLONED_RESET_TIMESTAMP,
            prefs::SESSION_START_TIMESTAMP_FOR_LAST_CLONED_DETECTION,
        ] {
            registry.register_preference(
                path,
                Value::String("0".to_string()),
                0,
                RegisteredPrefType::Int64,
            );
        }
    }

    fn make_prefs() -> Rc<PrefService> {
        let registry = Rc::new(PrefRegistry::new());
        register_test_prefs(&registry);
        let mut factory = PrefServiceFactory::default();
        factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
        factory.create(registry)
    }

    fn make_detector(clock: &TestClock) -> ClonedInstallDetector {
        ClonedInstallDetector::new(
            TaskQueue::default(),
            Histograms::default(),
            Rc::new(clock.clone()),
            Rc::new(TestHasher),
            Rc::new(NoMachineId),
        )
    }

    /// `ClonedInstallDetector::RegisterPrefs`: registers each pref with the
    /// type that the C++ registration gives it. The int64 prefs are stored as
    /// strings with the `Int64` type. The tests above build their own registry
    /// with the same prefs, because `PrefServiceFactory` needs an
    /// `Rc<PrefRegistry>`, so this test is the one that calls `register_prefs`.
    #[test]
    fn register_prefs_registers_the_cloned_install_prefs() {
        let registry = PrefRegistrySimple::new();
        ClonedInstallDetector::register_prefs(&registry);
        for path in [
            prefs::METRICS_RESET_IDS,
            prefs::METRICS_RESET_UKM_CLIENT_ID,
            prefs::METRICS_MACHINE_ID,
            prefs::CLONED_RESET_COUNT,
        ] {
            assert_eq!(
                registry.registry().get_registered_pref_type(path),
                Some(RegisteredPrefType::Other),
                "{path}"
            );
        }
        for path in [
            prefs::FIRST_CLONED_RESET_TIMESTAMP,
            prefs::LAST_CLONED_RESET_TIMESTAMP,
            prefs::SESSION_START_TIMESTAMP_FOR_LAST_CLONED_DETECTION,
        ] {
            assert_eq!(
                registry.registry().get_registered_pref_type(path),
                Some(RegisteredPrefType::Int64),
                "{path}"
            );
        }
    }

    #[test]
    fn save_id() {
        let clock = TestClock::default();
        let prefs = make_prefs();
        let detector = make_detector(&clock);
        save_machine_id(&detector.state, &prefs, clock.now(), TEST_RAW_ID);
        assert_eq!(TEST_HASHED_ID, prefs.get_integer(prefs::METRICS_MACHINE_ID));
        assert_eq!(
            0,
            prefs.get_int64(prefs::SESSION_START_TIMESTAMP_FOR_LAST_CLONED_DETECTION)
        );
    }

    #[test]
    fn detect_clone() {
        let clock = TestClock::default();
        let prefs = make_prefs();
        // Save a machine id that will cause a clone to be detected.
        prefs.set_integer(prefs::METRICS_MACHINE_ID, TEST_HASHED_ID + 1);
        let check_requested_time = clock.now();
        let detector = make_detector(&clock);
        save_machine_id(&detector.state, &prefs, check_requested_time, TEST_RAW_ID);
        assert!(prefs.get_boolean(prefs::METRICS_RESET_IDS));
        assert!(prefs.get_boolean(prefs::METRICS_RESET_UKM_CLIENT_ID));
        // Detection happens mid-session; METRICS_RESET_IDS must not be consumed
        // until the next session.
        assert!(!detector.should_reset_client_ids(&prefs));
        assert!(prefs.get_boolean(prefs::METRICS_RESET_IDS));
        assert_eq!(
            check_requested_time.to_time_t(),
            prefs.get_int64(prefs::SESSION_START_TIMESTAMP_FOR_LAST_CLONED_DETECTION)
        );
        // In the next session, a new detector consumes the pref and returns true.
        let next_session_detector = make_detector(&clock);
        assert!(next_session_detector.should_reset_client_ids(&prefs));
        assert!(!prefs.get_boolean(prefs::METRICS_RESET_IDS));
        assert!(prefs.get_boolean(prefs::METRICS_RESET_UKM_CLIENT_ID));
    }

    #[test]
    fn should_reset_client_ids() {
        let clock = TestClock::default();
        let prefs = make_prefs();
        // Session 1: no reset at startup, then clone detected mid-session.
        let detector = make_detector(&clock);
        assert!(!detector.should_reset_client_ids(&prefs));
        assert!(!detector.should_reset_ukm_client_id(&prefs));
        prefs.set_integer(prefs::METRICS_MACHINE_ID, TEST_HASHED_ID + 1);
        save_machine_id(&detector.state, &prefs, clock.now(), TEST_RAW_ID);
        // Calling should_reset_client_ids later in session 1 must not consume
        // METRICS_RESET_IDS.
        assert!(!detector.should_reset_client_ids(&prefs));
        assert!(prefs.get_boolean(prefs::METRICS_RESET_IDS));
        // Calling should_reset_ukm_client_id mid-session returns true and
        // consumes METRICS_RESET_UKM_CLIENT_ID without touching METRICS_RESET_IDS.
        assert!(detector.should_reset_ukm_client_id(&prefs));
        assert!(detector.should_reset_ukm_client_id(&prefs));
        assert!(!prefs.get_boolean(prefs::METRICS_RESET_UKM_CLIENT_ID));
        assert!(prefs.get_boolean(prefs::METRICS_RESET_IDS));
        // Session 2: repeated calls consistently return true for the session.
        let next = make_detector(&clock);
        assert!(next.should_reset_client_ids(&prefs));
        assert!(next.should_reset_client_ids(&prefs));
        assert!(!prefs.get_boolean(prefs::METRICS_RESET_IDS));
        assert!(next.should_reset_ukm_client_id(&prefs));
        assert!(next.should_reset_ukm_client_id(&prefs));
        assert!(!prefs.get_boolean(prefs::METRICS_RESET_UKM_CLIENT_ID));
    }

    #[test]
    fn ukm_resets_in_later_session_when_inactive() {
        let clock = TestClock::default();
        let prefs = make_prefs();
        // Session 1: clone detected.
        prefs.set_integer(prefs::METRICS_MACHINE_ID, TEST_HASHED_ID + 1);
        let session1 = make_detector(&clock);
        session1.save_machine_id_for_testing(&prefs, TEST_RAW_ID);
        assert!(prefs.get_boolean(prefs::METRICS_RESET_IDS));
        // Session 2: UMA resets, but UKM is inactive and never asks.
        let session2 = make_detector(&clock);
        assert!(session2.should_reset_client_ids(&prefs));
        assert!(!prefs.get_boolean(prefs::METRICS_RESET_IDS));
        assert!(prefs.get_boolean(prefs::METRICS_RESET_UKM_CLIENT_ID));
        // Session 3: UMA does not reset again, while UKM activates and resets.
        let session3 = make_detector(&clock);
        assert!(!session3.should_reset_client_ids(&prefs));
        assert!(session3.should_reset_ukm_client_id(&prefs));
        assert!(!prefs.get_boolean(prefs::METRICS_RESET_UKM_CLIENT_ID));
        // Session 4: neither UMA nor UKM resets.
        let session4 = make_detector(&clock);
        assert!(!session4.should_reset_client_ids(&prefs));
        assert!(!session4.should_reset_ukm_client_id(&prefs));
    }

    #[test]
    fn cloned_install_detected_in_current_session() {
        let clock = TestClock::default();
        let prefs = make_prefs();
        let detector = make_detector(&clock);
        assert!(!detector.should_reset_client_ids(&prefs));
        assert!(!detector.cloned_install_detected_in_current_session());
        // Save a machine id that will cause a clone to be detected.
        prefs.set_integer(prefs::METRICS_MACHINE_ID, TEST_HASHED_ID + 1);
        save_machine_id(&detector.state, &prefs, clock.now(), TEST_RAW_ID);
        // The current session flag is true before and after
        // should_reset_client_ids is called, which does not consume
        // METRICS_RESET_IDS.
        assert!(detector.cloned_install_detected_in_current_session());
        assert!(!detector.should_reset_client_ids(&prefs));
        assert!(detector.cloned_install_detected_in_current_session());
        assert!(prefs.get_boolean(prefs::METRICS_RESET_IDS));
    }

    #[test]
    fn cloned_install_detected_callback() {
        let clock = TestClock::default();
        let prefs = make_prefs();
        let detector = make_detector(&clock);
        // A callback that sets `callback_called` when a clone is detected.
        let callback_called = Rc::new(Cell::new(false));
        let flag = callback_called.clone();
        let _subscription =
            detector.add_on_cloned_install_detected_callback(Box::new(move || flag.set(true)));
        // Save a machine id that will not cause a clone to be detected.
        prefs.set_integer(prefs::METRICS_MACHINE_ID, TEST_HASHED_ID);
        save_machine_id(&detector.state, &prefs, clock.now(), TEST_RAW_ID);
        assert!(!detector.cloned_install_detected_in_current_session());
        assert!(!callback_called.get());
        // Save a machine id that will cause a clone to be detected.
        prefs.set_integer(prefs::METRICS_MACHINE_ID, TEST_HASHED_ID + 1);
        save_machine_id(&detector.state, &prefs, clock.now(), TEST_RAW_ID);
        assert!(detector.cloned_install_detected_in_current_session());
        assert!(callback_called.get());
        // A callback added after the detection runs immediately.
        let called_later = Rc::new(Cell::new(false));
        let flag2 = called_later.clone();
        let subscription2 =
            detector.add_on_cloned_install_detected_callback(Box::new(move || flag2.set(true)));
        assert!(called_later.get());
        assert!(subscription2.is_none());
    }
}
