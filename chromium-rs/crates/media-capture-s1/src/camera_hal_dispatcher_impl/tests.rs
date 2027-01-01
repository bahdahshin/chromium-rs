// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `camera_hal_dispatcher_impl.rs`, ported from
//! `camera_hal_dispatcher_impl_unittest.cc`, with the mock services of that file
//! as fakes. The C++ tests wait on a `RunLoop`; these tests wait for the state
//! that the run loop waited for, or for the reply that the test queue receives.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use chromium_base::command_line::CommandLine;
use chromium_base::task::TaskQueue;
use chromium_base::token::{Random, UnguessableToken};
use chromium_mojom::chromeos::ash::components::mojo_service_manager::mojom::mojo_service_manager::{
    ErrorOrServiceState, ServiceObserver, ServiceProvider,
};

use super::*;
use crate::camera_mojo::{CameraModule, CrosCameraService, VideoCaptureDeviceInfoMonitor};
use crate::effects_pipeline::{EffectsConfig, SetEffectResult};
use crate::token_manager::{CameraClientType, TokenManager, TokenSystem};

/// How long a test waits for the dispatcher thread before it fails.
const TIMEOUT: Duration = Duration::from_secs(10);

/// The disconnect handler that a fake service or client keeps.
type DisconnectHandler = Arc<Mutex<Option<Box<dyn FnOnce() + Send>>>>;

/// `GetDefaultCameraEffectsConfigForTesting`.
fn default_camera_effects_config_for_testing() -> EffectsConfig {
    EffectsConfig {
        blur_enabled: false,
        replace_enabled: true,
        relight_enabled: true,
        ..EffectsConfig::new()
    }
}

/// Waits until `condition` holds, or fails the test after [`TIMEOUT`].
fn wait_until(what: &str, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + TIMEOUT;
    while !condition() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// The token system of the tests: counters instead of randomness, and no
/// system calls that can fail.
#[derive(Default)]
struct FakeTokenSystem {
    counter: AtomicU64,
}

impl Random for FakeTokenSystem {
    fn next_u64(&self) -> u64 {
        // Never zero, so that the tokens are never empty.
        self.counter.fetch_add(1, Ordering::SeqCst) + 1
    }
}

impl TokenSystem for FakeTokenSystem {
    fn arc_camera_gid(&self) -> u32 {
        0
    }

    fn create_directory(&self, _dir: &Path) -> bool {
        true
    }

    fn set_posix_permissions(&self, _dir: &Path, _mode: u32) -> bool {
        true
    }

    fn chown_group(&self, _dir: &Path, _gid: u32) -> bool {
        true
    }

    fn create_file(&self, _path: &Path, _contents: &[u8]) -> bool {
        true
    }
}

/// The flag files: which ones exist, and which operations were made.
#[derive(Default)]
struct FakeFileSystem {
    existing: Mutex<BTreeSet<PathBuf>>,
    deleted: Mutex<Vec<PathBuf>>,
    created: Mutex<Vec<PathBuf>>,
}

impl CameraFileSystem for FakeFileSystem {
    fn delete_file(&self, path: &Path) -> bool {
        locked(&self.deleted).push(path.to_path_buf());
        locked(&self.existing).remove(path)
    }

    fn path_exists(&self, path: &Path) -> bool {
        locked(&self.existing).contains(path)
    }

    fn create_file_always(&self, path: &Path) {
        locked(&self.created).push(path.to_path_buf());
        locked(&self.existing).insert(path.to_path_buf());
    }
}

/// A service manager that is not bound, as on a device without one.
struct UnboundServiceManager;

impl ServiceManagerProxy for UnboundServiceManager {
    fn is_bound(&self) -> bool {
        false
    }

    fn register(&self, _service_name: &str, _provider: Box<dyn ServiceProvider + Send + Sync>) {
        panic!("not used by these tests");
    }

    fn add_service_observer(&self, _observer: Box<dyn ServiceObserver + Send + Sync>) {
        panic!("not used by these tests");
    }

    fn query(&self, _service_name: &str, _callback: Box<dyn FnOnce(ErrorOrServiceState) + Send>) {
        panic!("not used by these tests");
    }

    fn request_cros_camera_service(&self) -> Box<dyn CrosCameraService> {
        panic!("not used by these tests");
    }

    fn request_video_capture_device_info_monitor(&self) -> Box<dyn VideoCaptureDeviceInfoMonitor> {
        panic!("not used by these tests");
    }
}

/// What the fake cros-camera service was asked.
#[derive(Default)]
struct ServiceLog {
    /// The client types of `GetCameraModule`.
    get_camera_module: Vec<CameraClientType>,
    /// The states of `SetAutoFramingState`.
    set_auto_framing_state: Vec<CameraAutoFramingState>,
    /// The configs of `SetCameraEffect`.
    set_camera_effect: Vec<Option<EffectsConfig>>,
    /// How many times `AddCrosCameraServiceObserver` was called.
    add_observer: u32,
}

/// `MockCrosCameraService`. It answers at once, as the mock does, with the
/// result in `effect_result`.
struct FakeCrosCameraService {
    log: Arc<Mutex<ServiceLog>>,
    effect_result: Arc<Mutex<SetEffectResult>>,
    disconnect_handler: DisconnectHandler,
}

impl CrosCameraService for FakeCrosCameraService {
    fn get_camera_module(
        &mut self,
        client_type: CameraClientType,
        callback: Box<dyn FnOnce(PendingCameraModule) + Send>,
    ) {
        locked(&self.log).get_camera_module.push(client_type);
        callback(Box::new(FakeCameraModule));
    }

    fn set_auto_framing_state(&mut self, state: CameraAutoFramingState) {
        locked(&self.log).set_auto_framing_state.push(state);
    }

    fn get_camera_sw_privacy_switch_state(
        &mut self,
        callback: Box<dyn FnOnce(CameraPrivacySwitchState) + Send>,
    ) {
        callback(CameraPrivacySwitchState::Unknown);
    }

    fn set_camera_sw_privacy_switch_state(&mut self, _state: CameraPrivacySwitchState) {}

    fn get_auto_framing_supported(&mut self, callback: Box<dyn FnOnce(bool) + Send>) {
        callback(false);
    }

    fn set_camera_effect(
        &mut self,
        config: Option<EffectsConfig>,
        callback: Box<dyn FnOnce(SetEffectResult) + Send>,
    ) {
        locked(&self.log).set_camera_effect.push(config);
        let result = *locked(&self.effect_result);
        callback(result);
    }

    fn add_cros_camera_service_observer(
        &mut self,
        _observer: std::sync::Weak<dyn CrosCameraServiceObserver>,
    ) {
        locked(&self.log).add_observer += 1;
    }

    fn set_disconnect_handler(&mut self, handler: Box<dyn FnOnce() + Send>) {
        *locked(&self.disconnect_handler) = Some(handler);
    }
}

struct FakeCameraModule;

impl CameraModule for FakeCameraModule {}

/// The service handle of a test, with what it recorded.
struct FakeService {
    log: Arc<Mutex<ServiceLog>>,
    effect_result: Arc<Mutex<SetEffectResult>>,
    disconnect_handler: DisconnectHandler,
}

impl FakeService {
    fn new() -> Self {
        Self {
            log: Arc::new(Mutex::new(ServiceLog::default())),
            effect_result: Arc::new(Mutex::new(SetEffectResult::Ok)),
            disconnect_handler: Arc::new(Mutex::new(None)),
        }
    }

    fn connection(&self) -> Box<dyn CrosCameraService> {
        Box::new(FakeCrosCameraService {
            log: Arc::clone(&self.log),
            effect_result: Arc::clone(&self.effect_result),
            disconnect_handler: Arc::clone(&self.disconnect_handler),
        })
    }
}

/// `MockCameraHalClient`: counts the channels that it was given.
#[derive(Clone, Default)]
struct FakeCameraHalClient {
    set_up_channel: Arc<Mutex<u32>>,
    /// The handler that runs when the pipe of the client drops.
    disconnect_handler: DisconnectHandler,
}

impl CameraHalClient for FakeCameraHalClient {
    fn set_up_channel(&mut self, _camera_module: PendingCameraModule) {
        *locked(&self.set_up_channel) += 1;
    }

    fn set_disconnect_handler(&mut self, handler: Box<dyn FnOnce() + Send>) {
        *locked(&self.disconnect_handler) = Some(handler);
    }
}

/// `MockCameraActiveClientObserver`: records the changes.
#[derive(Default)]
struct FakeActiveClientObserver {
    changes: Mutex<Vec<(CameraClientType, bool, BTreeSet<String>)>>,
}

impl CameraActiveClientObserver for FakeActiveClientObserver {
    fn on_active_client_change(
        &self,
        client_type: CameraClientType,
        is_new_active_client: bool,
        active_device_ids: &BTreeSet<String>,
    ) {
        locked(&self.changes).push((client_type, is_new_active_client, active_device_ids.clone()));
    }
}

/// `MockCameraEffectObserver`: counts the notifications and keeps the last
/// effects.
#[derive(Default)]
struct FakeEffectObserver {
    notifications: Mutex<u32>,
    new_effects: Mutex<Option<EffectsConfig>>,
}

impl CameraEffectObserver for FakeEffectObserver {
    fn on_camera_effect_changed(&self, new_effects: Option<&EffectsConfig>) {
        *locked(&self.notifications) += 1;
        *locked(&self.new_effects) = new_effects.cloned();
    }
}

/// `MockCameraPrivacySwitchObserver`: records the states it is told.
#[derive(Default)]
struct FakePrivacySwitchObserver {
    hardware: Mutex<Vec<(String, CameraPrivacySwitchState)>>,
    software: Mutex<Vec<CameraPrivacySwitchState>>,
}

impl CameraPrivacySwitchObserver for FakePrivacySwitchObserver {
    fn on_camera_hw_privacy_switch_state_changed(
        &self,
        device_id: &str,
        state: CameraPrivacySwitchState,
    ) {
        locked(&self.hardware).push((device_id.to_owned(), state));
    }

    fn on_camera_sw_privacy_switch_state_changed(&self, state: CameraPrivacySwitchState) {
        locked(&self.software).push(state);
    }
}

/// The dispatcher under test, with the queue that receives the replies.
struct Fixture {
    dispatcher: CameraHalDispatcherImpl,
    reply_queue: TaskQueue,
}

impl Fixture {
    fn new() -> Self {
        let dispatcher = CameraHalDispatcherImpl::new(CameraHalDispatcherDeps {
            service_manager: Arc::new(UnboundServiceManager),
            service_names: CameraServiceNames::default(),
            file_system: Arc::new(FakeFileSystem::default()),
            token_system: Arc::new(FakeTokenSystem::default()),
            command_line: CommandLine::from_argv(["chrome"]),
            video_conference_enabled: false,
        });
        dispatcher.add_camera_id_to_device_id_entry(0, "0");
        assert!(dispatcher.core.start_threads());
        // Initialize the camera effects. These need the thread to run.
        locked(&dispatcher.core.state).initial_effects =
            Some(default_camera_effects_config_for_testing());
        Self {
            dispatcher,
            reply_queue: TaskQueue::default(),
        }
    }

    /// Runs `task` on the dispatcher thread, as `GetProxyTaskRunner()->PostTask`.
    fn post(&self, task: impl FnOnce(Arc<Core>) + Send + 'static) {
        assert!(self.dispatcher.core.post_to_proxy(task));
    }

    /// Connects `service` as `BindCameraService` does.
    fn bind(&self, service: &FakeService) {
        let connection = service.connection();
        self.post(move |core| core.bind_camera_service_on_proxy_thread(connection));
    }

    /// Registers `client`, and records its reply in `results`.
    fn register(
        &self,
        client: &FakeCameraHalClient,
        client_type: CameraClientType,
        token: Option<UnguessableToken>,
        results: &Arc<Mutex<Vec<i32>>>,
    ) {
        let results = Arc::clone(results);
        self.dispatcher.register_client_with_token(
            Box::new(client.clone()),
            client_type,
            token,
            Some(self.reply_queue.remote_poster()),
            Box::new(move |result| locked(&results).push(result)),
        );
    }

    /// Runs the replies that reached the test queue, until `count` are in
    /// `results`.
    fn wait_for_replies(&self, results: &Arc<Mutex<Vec<i32>>>, count: usize) {
        wait_until("a reply", || {
            self.reply_queue
                .run_until_remote_task(Duration::from_millis(5));
            locked(results).len() >= count
        });
    }
}

/// Tests that the CameraHalDispatcherImpl correctly re-establishes a Mojo channel
/// for the client when the client reconnects after crash.
#[test]
fn client_connection_error() {
    let fixture = Fixture::new();
    let service = FakeService::new();
    fixture.bind(&service);

    let results = Arc::new(Mutex::new(Vec::new()));
    let client = FakeCameraHalClient::default();
    let token = fixture
        .dispatcher
        .get_token_for_trusted_client(CameraClientType::Testing);
    fixture.register(&client, CameraClientType::Testing, token, &results);
    fixture.wait_for_replies(&results, 1);

    // The first registration establishes the channel from the service.
    wait_until("the first channel", || *locked(&client.set_up_channel) == 1);
    fixture.wait_for_replies(&results, 1);
    assert_eq!(locked(&results)[0], 0);
    {
        let log = locked(&service.log);
        assert_eq!(log.get_camera_module, vec![CameraClientType::Testing]);
        assert_eq!(log.set_auto_framing_state.len(), 1);
        assert_eq!(log.set_camera_effect.len(), 1);
        assert_eq!(log.add_observer, 1);
    }

    // Re-create a new client to simulate a client crash. The pipe of the old
    // client drops first, which runs its disconnect handler on the dispatcher
    // thread. The channel is then made again from the same camera service
    // instance.
    let handler = locked(&client.disconnect_handler)
        .take()
        .expect("the client has a disconnect handler");
    fixture.post(move |_| handler());
    let new_client = FakeCameraHalClient::default();
    let results = Arc::new(Mutex::new(Vec::new()));
    fixture.register(&new_client, CameraClientType::Testing, token, &results);
    fixture.wait_for_replies(&results, 1);
    wait_until("the second channel", || {
        *locked(&new_client.set_up_channel) == 1
    });
    assert_eq!(locked(&results)[0], 0);
    let log = locked(&service.log);
    assert_eq!(
        log.get_camera_module,
        vec![CameraClientType::Testing, CameraClientType::Testing]
    );
    // These calls happen only on the first connection.
    assert_eq!(log.set_auto_framing_state.len(), 1);
    assert_eq!(log.set_camera_effect.len(), 1);
    assert_eq!(log.add_observer, 1);
}

/// Tests that trusted camera HAL clients (e.g., Chrome, Android, Testing) can be
/// registered successfully.
#[test]
fn register_client_success() {
    let fixture = Fixture::new();
    let service = FakeService::new();
    fixture.bind(&service);

    let results = Arc::new(Mutex::new(Vec::new()));
    for (index, client_type) in TokenManager::<SharedTokenSystem>::TRUSTED_CLIENT_TYPES
        .iter()
        .enumerate()
    {
        let client = FakeCameraHalClient::default();
        let token = fixture
            .dispatcher
            .get_token_for_trusted_client(*client_type);
        fixture.register(&client, *client_type, token, &results);
        fixture.wait_for_replies(&results, index + 1);
        wait_until("a channel", || *locked(&client.set_up_channel) == 1);
        assert_eq!(locked(&results)[index], 0);
    }

    let log = locked(&service.log);
    assert_eq!(
        log.get_camera_module,
        TokenManager::<SharedTokenSystem>::TRUSTED_CLIENT_TYPES.to_vec()
    );
    // The first client connection, which comes after the bind, makes these calls.
    assert_eq!(log.set_auto_framing_state.len(), 1);
    assert_eq!(log.set_camera_effect.len(), 1);
    assert_eq!(log.add_observer, 1);
}

/// Tests that CameraHalClient registration fails when a wrong (empty) token is
/// provided.
#[test]
fn register_client_fail() {
    let fixture = Fixture::new();
    let service = FakeService::new();
    fixture.bind(&service);

    let results = Arc::new(Mutex::new(Vec::new()));
    let client = FakeCameraHalClient::default();
    // An empty token makes the authentication fail.
    fixture.register(&client, CameraClientType::Testing, None, &results);
    fixture.wait_for_replies(&results, 1);
    assert_eq!(locked(&results)[0], -EPERM);
    assert_eq!(*locked(&client.set_up_channel), 0);

    let log = locked(&service.log);
    assert!(log.get_camera_module.is_empty());
    assert_eq!(log.set_auto_framing_state.len(), 1);
    assert_eq!(log.set_camera_effect.len(), 1);
    assert_eq!(log.add_observer, 1);
}

/// Tests that CameraHalDispatcherImpl correctly fires CameraActiveClientObserver
/// when a camera device is opened or closed by a client.
#[test]
fn camera_active_client_observer_test() {
    let fixture = Fixture::new();
    let observer = Arc::new(FakeActiveClientObserver::default());
    fixture
        .dispatcher
        .add_active_client_observer(observer.clone());

    fixture
        .dispatcher
        .camera_device_activity_change(0, true, CameraClientType::Testing);
    assert_eq!(
        *locked(&observer.changes),
        vec![(
            CameraClientType::Testing,
            true,
            BTreeSet::from(["0".to_owned()])
        )]
    );

    fixture
        .dispatcher
        .camera_device_activity_change(0, false, CameraClientType::Testing);
    assert_eq!(
        locked(&observer.changes)[1],
        (CameraClientType::Testing, false, BTreeSet::new())
    );
    fixture
        .dispatcher
        .remove_active_client_observer(&(observer.clone() as Arc<dyn CameraActiveClientObserver>));
}

/// Tests that CameraHalDispatcherImpl correctly fires CameraEffectObserver when
/// the mojom call is replied from camera hal server.
/// As `ObserverListThreadSafe::NotifyWrapper` of the C++ class: an observer that
/// an earlier observer of the same notification removes is not called.
#[test]
fn observer_removed_during_a_notification_is_not_called() {
    let list = ObserverListThreadSafe::<FakeActiveClientObserver>::default();
    let first = Arc::new(FakeActiveClientObserver::default());
    let second = Arc::new(FakeActiveClientObserver::default());
    list.add_observer(Arc::clone(&first));
    list.add_observer(Arc::clone(&second));

    let mut calls = 0;
    list.notify(|observer| {
        calls += 1;
        if calls == 1 {
            list.remove_observer(&second);
        }
        observer.on_active_client_change(CameraClientType::Testing, true, &BTreeSet::new());
    });

    assert_eq!(calls, 1);
    assert_eq!(locked(&first.changes).len(), 1);
    assert!(locked(&second.changes).is_empty());
}

#[test]
fn camera_effect_observer() {
    let fixture = Fixture::new();
    let observer = Arc::new(FakeEffectObserver::default());
    fixture
        .dispatcher
        .add_camera_effect_observer(observer.clone());
    let config = default_camera_effects_config_for_testing();

    // Set effects for the first time.
    let first = config.clone();
    fixture.post(move |core| {
        core.on_set_camera_effects_complete_on_proxy_thread(Some(first), true, SetEffectResult::Ok);
    });
    wait_until("the first notification", || {
        *locked(&observer.notifications) == 1
    });
    assert_eq!(*locked(&observer.new_effects), Some(config.clone()));

    let mut new_config = default_camera_effects_config_for_testing();
    new_config.blur_enabled = !new_config.blur_enabled;
    new_config.relight_enabled = !new_config.relight_enabled;
    new_config.replace_enabled = !new_config.replace_enabled;

    // Fire the default config if the setting is from register and failed.
    let second = new_config.clone();
    fixture.post(move |core| {
        core.on_set_camera_effects_complete_on_proxy_thread(
            Some(second),
            true,
            SetEffectResult::Error,
        );
    });
    wait_until("the second notification", || {
        *locked(&observer.notifications) == 2
    });
    assert_eq!(*locked(&observer.new_effects), Some(EffectsConfig::new()));

    // Fire the previous config if the setting is not from register and failed.
    let third = new_config.clone();
    fixture.post(move |core| {
        core.on_set_camera_effects_complete_on_proxy_thread(
            Some(third),
            false,
            SetEffectResult::Error,
        );
    });
    wait_until("the third notification", || {
        *locked(&observer.notifications) == 3
    });
    assert_eq!(*locked(&observer.new_effects), Some(EffectsConfig::new()));

    // Fire the new config if the setting is successful.
    let fourth = new_config.clone();
    fixture.post(move |core| {
        core.on_set_camera_effects_complete_on_proxy_thread(
            Some(fourth),
            false,
            SetEffectResult::Ok,
        );
    });
    wait_until("the fourth notification", || {
        *locked(&observer.notifications) == 4
    });
    assert_eq!(*locked(&observer.new_effects), Some(new_config));
}

/// Tests that SetCameraEffects behave correctly.
#[test]
fn set_camera_effects() {
    let fixture = Fixture::new();
    let observer = Arc::new(FakeEffectObserver::default());
    fixture
        .dispatcher
        .add_camera_effect_observer(observer.clone());

    // Case (1): SetCameraEffects fails when the camera service is not connected.
    let mut config = EffectsConfig::new();
    fixture.dispatcher.set_camera_effects(Some(config.clone()));
    wait_until("the unconnected notification", || {
        *locked(&observer.notifications) == 1
    });
    assert_eq!(*locked(&observer.new_effects), None);

    // Case (2): connecting the service sets the initial effects, and that
    // succeeds.
    let service = FakeService::new();
    fixture.bind(&service);
    wait_until("the notification of the initial effects", || {
        *locked(&observer.notifications) == 2
    });
    assert_eq!(*locked(&observer.new_effects), Some(config.clone()));
    assert_eq!(
        locked(&service.log).set_camera_effect.len(),
        1,
        "the bind sets the initial effects once"
    );

    // Case (3): when the service succeeds, the expected effects are updated.
    config.blur_enabled = true;
    fixture.dispatcher.set_camera_effects(Some(config.clone()));
    wait_until("the notification of case 3", || {
        *locked(&observer.notifications) == 3
    });
    assert_eq!(*locked(&observer.new_effects), Some(config.clone()));

    // Case (4): when the service fails, the expected effects are not updated.
    *locked(&service.effect_result) = SetEffectResult::Error;
    fixture
        .dispatcher
        .set_camera_effects(Some(default_camera_effects_config_for_testing()));
    wait_until("the notification of case 4", || {
        *locked(&observer.notifications) == 4
    });
    assert_eq!(*locked(&observer.new_effects), Some(config));
}

/// The flag files follow the command line: the enable file is created, and the
/// disable file removed, and the other way round.
#[test]
fn create_enable_disable_file_enables_and_disables() {
    let file_system = FakeFileSystem::default();
    let enable = Path::new("/run/test/enable");
    let disable = Path::new("/run/test/disable");

    create_enable_disable_file(&file_system, enable, disable, true, false);
    assert_eq!(*locked(&file_system.created), vec![enable.to_path_buf()]);
    assert!(locked(&file_system.existing).contains(enable));
    assert_eq!(*locked(&file_system.deleted), vec![disable.to_path_buf()]);

    // Disabling removes the enable file, and creates the disable file.
    create_enable_disable_file(&file_system, enable, disable, false, false);
    assert!(locked(&file_system.existing).contains(disable));
    assert!(!locked(&file_system.existing).contains(enable));
}

/// A file that is already there is not created again, and removing both files
/// creates neither.
#[test]
fn create_enable_disable_file_keeps_and_removes() {
    let file_system = FakeFileSystem::default();
    let enable = Path::new("/run/test/enable");
    let disable = Path::new("/run/test/disable");
    locked(&file_system.existing).insert(enable.to_path_buf());

    create_enable_disable_file(&file_system, enable, disable, true, false);
    assert!(locked(&file_system.created).is_empty());

    create_enable_disable_file(&file_system, enable, disable, true, true);
    assert!(!locked(&file_system.existing).contains(enable));
    assert!(!locked(&file_system.existing).contains(disable));
    assert!(locked(&file_system.created).is_empty());
}

/// A duplicated open notification, and the close of a camera that is not open,
/// change nothing.
#[test]
fn duplicate_and_unknown_activity_are_ignored() {
    let fixture = Fixture::new();
    let observer = Arc::new(FakeActiveClientObserver::default());
    fixture
        .dispatcher
        .add_active_client_observer(observer.clone());

    fixture
        .dispatcher
        .camera_device_activity_change(0, false, CameraClientType::Chrome);
    fixture
        .dispatcher
        .camera_device_activity_change(0, true, CameraClientType::Chrome);
    fixture
        .dispatcher
        .camera_device_activity_change(0, true, CameraClientType::Chrome);
    assert_eq!(locked(&observer.changes).len(), 1);
}

/// The hardware privacy switch states are kept for the observers that come
/// later, and the software state is sent to observers.
#[test]
fn privacy_switch_states_are_kept_and_sent() {
    let fixture = Fixture::new();
    let first = Arc::new(FakePrivacySwitchObserver::default());
    let before = fixture
        .dispatcher
        .add_camera_privacy_switch_observer(first.clone());
    assert!(before.is_empty());

    fixture
        .dispatcher
        .camera_privacy_switch_state_change(CameraPrivacySwitchState::On, 0);
    assert_eq!(
        *locked(&first.hardware),
        vec![("0".to_owned(), CameraPrivacySwitchState::On)]
    );

    let second = Arc::new(FakePrivacySwitchObserver::default());
    let known = fixture
        .dispatcher
        .add_camera_privacy_switch_observer(second.clone());
    assert_eq!(
        known,
        BTreeMap::from([("0".to_owned(), CameraPrivacySwitchState::On)])
    );

    fixture
        .dispatcher
        .camera_sw_privacy_switch_state_change(CameraPrivacySwitchState::Off);
    assert_eq!(
        *locked(&second.software),
        vec![CameraPrivacySwitchState::Off]
    );
}

/// Without a running thread, the privacy and effect calls do not post anything:
/// the state is reported at once.
#[test]
fn calls_without_a_started_dispatcher_answer_at_once() {
    let file_system = Arc::new(FakeFileSystem::default());
    let dispatcher = CameraHalDispatcherImpl::new(CameraHalDispatcherDeps {
        service_manager: Arc::new(UnboundServiceManager),
        service_names: CameraServiceNames::default(),
        file_system,
        token_system: Arc::new(FakeTokenSystem::default()),
        command_line: CommandLine::from_argv(["chrome"]),
        video_conference_enabled: false,
    });
    assert!(!dispatcher.is_started());

    let observer = Arc::new(FakeEffectObserver::default());
    dispatcher.add_camera_effect_observer(observer.clone());
    dispatcher.set_camera_effects(Some(EffectsConfig::new()));
    assert_eq!(*locked(&observer.notifications), 1);
    assert_eq!(*locked(&observer.new_effects), None);

    let answers = Arc::new(Mutex::new(VecDeque::new()));
    let sink = Arc::clone(&answers);
    dispatcher.get_camera_sw_privacy_switch_state(Box::new(move |state| {
        locked(&sink).push_back(state);
    }));
    assert_eq!(
        locked(&answers).pop_front(),
        Some(CameraPrivacySwitchState::Unknown)
    );
}

/// A dispatcher with its thread running, and the device id of camera 0.
fn started_dispatcher() -> CameraHalDispatcherImpl {
    let dispatcher = CameraHalDispatcherImpl::new(CameraHalDispatcherDeps {
        service_manager: Arc::new(UnboundServiceManager),
        service_names: CameraServiceNames::default(),
        file_system: Arc::new(FakeFileSystem::default()),
        token_system: Arc::new(FakeTokenSystem::default()),
        command_line: CommandLine::from_argv(["chrome"]),
        video_conference_enabled: false,
    });
    dispatcher.add_camera_id_to_device_id_entry(0, "0");
    assert!(dispatcher.core.start_threads());
    dispatcher
}

/// Runs `task` on a thread of its own, and fails the test if it does not return
/// within [`TIMEOUT`]. A lock that is held across an observer call makes the
/// task wait forever.
fn run_or_deadlock(what: &str, task: impl FnOnce() + Send + 'static) {
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        task();
        let _ = done_tx.send(());
    });
    assert!(
        done_rx.recv_timeout(TIMEOUT).is_ok(),
        "{what} did not return: the dispatcher deadlocked"
    );
}

/// An active client observer that calls back into the dispatcher from its
/// callback. It holds a weak handle, so that it does not keep the dispatcher
/// alive.
struct ReentrantActiveObserver {
    dispatcher: Weak<CameraHalDispatcherImpl>,
    /// The observer that the callback adds to the dispatcher.
    added: Arc<FakeActiveClientObserver>,
    /// The privacy observer that the callback adds to the dispatcher.
    added_privacy: Arc<FakePrivacySwitchObserver>,
    calls: Mutex<u32>,
}

impl CameraActiveClientObserver for ReentrantActiveObserver {
    fn on_active_client_change(
        &self,
        _client_type: CameraClientType,
        _is_new_active_client: bool,
        _active_device_ids: &BTreeSet<String>,
    ) {
        *locked(&self.calls) += 1;
        if let Some(dispatcher) = self.dispatcher.upgrade() {
            dispatcher.add_active_client_observer(self.added.clone());
            let _ = dispatcher.add_camera_privacy_switch_observer(self.added_privacy.clone());
        }
    }
}

/// A privacy switch observer that calls back into the dispatcher from its
/// callback.
struct ReentrantPrivacyObserver {
    dispatcher: Weak<CameraHalDispatcherImpl>,
    added: Arc<FakePrivacySwitchObserver>,
    calls: Mutex<u32>,
}

impl CameraPrivacySwitchObserver for ReentrantPrivacyObserver {
    fn on_camera_hw_privacy_switch_state_changed(
        &self,
        _device_id: &str,
        _state: CameraPrivacySwitchState,
    ) {
        *locked(&self.calls) += 1;
        if let Some(dispatcher) = self.dispatcher.upgrade() {
            let _ = dispatcher.add_camera_privacy_switch_observer(self.added.clone());
        }
    }

    fn on_camera_sw_privacy_switch_state_changed(&self, _state: CameraPrivacySwitchState) {}
}

/// The active client observers are called without the lock of the opened cameras
/// held, so an observer can add another one from its callback.
#[test]
fn active_client_observers_can_call_back_on_a_client_change() {
    let dispatcher = Arc::new(started_dispatcher());
    let reentrant = Arc::new(ReentrantActiveObserver {
        dispatcher: Arc::downgrade(&dispatcher),
        added: Arc::new(FakeActiveClientObserver::default()),
        added_privacy: Arc::new(FakePrivacySwitchObserver::default()),
        calls: Mutex::new(0),
    });
    dispatcher.add_active_client_observer(reentrant.clone());

    let worker = Arc::clone(&dispatcher);
    run_or_deadlock("the camera opening", move || {
        worker.camera_device_activity_change(0, true, CameraClientType::Chrome);
    });
    assert_eq!(*locked(&reentrant.calls), 1);
    // The observer that the callback added was told the active client at once,
    // with the device id of the camera.
    assert_eq!(
        *locked(&reentrant.added.changes),
        vec![(
            CameraClientType::Chrome,
            true,
            BTreeSet::from(["0".to_owned()])
        )]
    );
}

/// The privacy switch observers are called without any lock held, so that an
/// observer can add another one from its callback.
#[test]
fn privacy_switch_observers_can_call_back_on_a_hardware_change() {
    let dispatcher = Arc::new(started_dispatcher());
    let reentrant = Arc::new(ReentrantPrivacyObserver {
        dispatcher: Arc::downgrade(&dispatcher),
        added: Arc::new(FakePrivacySwitchObserver::default()),
        calls: Mutex::new(0),
    });
    dispatcher.add_camera_privacy_switch_observer(reentrant.clone());

    let worker = Arc::clone(&dispatcher);
    run_or_deadlock("the privacy switch change", move || {
        worker.camera_privacy_switch_state_change(CameraPrivacySwitchState::On, 0);
    });
    assert_eq!(*locked(&reentrant.calls), 1);

    dispatcher.camera_sw_privacy_switch_state_change(CameraPrivacySwitchState::Off);
    assert_eq!(
        *locked(&reentrant.added.software),
        vec![CameraPrivacySwitchState::Off]
    );
}

/// A camera service that disconnects tells the active client observers that the
/// clients are inactive. An observer that calls back from there does not
/// deadlock either.
#[test]
fn active_client_observers_can_call_back_on_a_service_disconnect() {
    let dispatcher = Arc::new(started_dispatcher());
    let reentrant = Arc::new(ReentrantActiveObserver {
        dispatcher: Arc::downgrade(&dispatcher),
        added: Arc::new(FakeActiveClientObserver::default()),
        added_privacy: Arc::new(FakePrivacySwitchObserver::default()),
        calls: Mutex::new(0),
    });
    dispatcher.add_active_client_observer(reentrant.clone());
    dispatcher.camera_device_activity_change(0, true, CameraClientType::Chrome);
    assert_eq!(*locked(&reentrant.calls), 1);

    let worker = Arc::clone(&dispatcher);
    run_or_deadlock("the service disconnect", move || {
        worker.core.on_camera_service_connection_error();
    });
    assert_eq!(*locked(&reentrant.calls), 2);
    assert_eq!(
        locked(&reentrant.added.changes).last(),
        Some(&(CameraClientType::Chrome, false, BTreeSet::new()))
    );
}

/// A camera HAL client calls the dispatcher through the pipe that
/// `ServiceProvider::Request` gives it, and the calls reach the dispatcher.
#[test]
fn request_serves_camera_hal_dispatcher_calls_on_the_pipe() {
    let fixture = Fixture::new();
    let observer = Arc::new(FakePrivacySwitchObserver::default());
    fixture
        .dispatcher
        .add_camera_privacy_switch_observer(observer.clone());

    let queue = TaskQueue::default();
    let (remote, receiver) = chromium_mojom::bindings::pipe::<dyn CameraHalDispatcher>(&queue);
    let handle = ScopedMessagePipeHandle::from_receiver(receiver).into_handle();
    fixture
        .dispatcher
        .request(ProcessIdentity::default(), handle);
    let remote = remote.bind();

    remote.call(|dispatcher| {
        dispatcher.camera_sw_privacy_switch_state_change(CameraPrivacySwitchState::Off);
    });
    remote.call(|dispatcher| {
        dispatcher.camera_privacy_switch_state_change(CameraPrivacySwitchState::On, 0);
    });
    queue.run_until_idle();

    assert_eq!(
        *locked(&observer.software),
        vec![CameraPrivacySwitchState::Off]
    );
    assert_eq!(
        *locked(&observer.hardware),
        vec![("0".to_owned(), CameraPrivacySwitchState::On)]
    );
}
