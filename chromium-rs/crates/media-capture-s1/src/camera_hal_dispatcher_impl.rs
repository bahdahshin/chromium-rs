// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/capture/video/chromeos/camera_hal_dispatcher_impl.cc` and its
//! header.
//!
//! [`CameraHalDispatcherImpl`] hosts the CameraHalDispatcher service for the
//! Plug-in VM host and for camera tests. Camera HAL clients register with it,
//! and it connects them to the camera HAL server through the cros-camera
//! service.
//!
//! The C++ class owns a thread, `CameraProxyThread`, on which all Mojo
//! communication happens. Here that thread is a `std::thread` that runs a
//! [`TaskQueue`]. The state that the thread uses is kept in a mutex, and the
//! public methods post closures to the thread with a [`RemotePoster`], and
//! wait for them where the C++ code waits on a `WaitableEvent`.
//!
//! The Mojo remotes and receivers are traits in [`crate::camera_mojo`], and the
//! system calls are traits too: [`CameraFileSystem`] and the token system.
//! Their implementations are supplied by the caller in
//! [`CameraHalDispatcherDeps`].

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::thread::JoinHandle;
use std::time::Duration;

use chromium_base::command_line::CommandLine;
use chromium_base::task::{RemotePoster, TaskQueue};
use chromium_base::token::{Random, UnguessableToken};
use chromium_mojom::bindings::{Handle, ReceiverSet};
use chromium_mojom::chromeos::ash::components::mojo_service_manager::mojom::mojo_service_manager::{
    ProcessIdentity, ServiceProvider,
};
use services_service_manager_public_cpp_1::stand_ins::ScopedMessagePipeHandle;

use crate::camera_mojo::{
    CameraAutoFramingState, CameraHalClient, CameraHalDispatcher, CameraPrivacySwitchState,
    CrosCameraService, CrosCameraServiceObserver, PendingCameraModule, ServiceManagerProxy,
    VideoCaptureDeviceInfoMonitor, VideoCaptureDeviceInfoObserver,
};
use crate::effects_pipeline::{EffectsConfig, SetEffectResult};
use crate::mojo_service_manager_observer::MojoServiceManagerObserver;
use crate::token_manager::{CameraClientType, TokenManager, TokenSystem};
use crate::video_capture_features_chromeos::switches;

/// `EPERM`, the Linux value, from `asm-generic/errno-base.h`.
const EPERM: i32 = 1;

const FORCE_ENABLE_AE_PATH: &str = "/run/camera/force_enable_face_ae";
const FORCE_DISABLE_AE_PATH: &str = "/run/camera/force_disable_face_ae";
const FORCE_ENABLE_AUTO_FRAMING_PATH: &str = "/run/camera/force_enable_auto_framing";
const FORCE_DISABLE_AUTO_FRAMING_PATH: &str = "/run/camera/force_disable_auto_framing";
const FORCE_ENABLE_EFFECTS_PATH: &str = "/run/camera/force_enable_effects";
const FORCE_DISABLE_EFFECTS_PATH: &str = "/run/camera/force_disable_effects";
const CROS_CAMERA_TEST_PATH: &str = "/usr/local/bin/cros_camera_test";

/// `CameraHalDispatcherImpl::CameraEffectsControllerCallback`.
pub type CameraEffectsControllerCallback =
    Box<dyn Fn(Option<EffectsConfig>, SetEffectResult) + Send + Sync>;

/// `CameraHalDispatcherImpl::CameraEffectObserverCallback`.
pub type CameraEffectObserverCallback = Box<dyn FnOnce(Option<EffectsConfig>) + Send>;

/// `RegisterClientWithTokenCallback`, of the CameraHalDispatcher mojom. It
/// replies with the result: 0, or `-EPERM` when the token is not accepted.
pub type RegisterClientWithTokenCallback = Box<dyn FnOnce(i32) + Send>;

/// The names of the services that the dispatcher requests and registers. The
/// values are those of `chromeos::mojo_services` in
/// `third_party/cros_system_api/mojo/service_constants.h`, which is not in the
/// source tree, so the caller supplies them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CameraServiceNames {
    /// `chromeos::mojo_services::kCrosCameraService`.
    pub cros_camera_service: String,
    /// `chromeos::mojo_services::kCrosCameraHalDispatcher`.
    pub cros_camera_hal_dispatcher: String,
    /// `chromeos::mojo_services::kVideoCaptureDeviceInfoMonitor`.
    pub video_capture_device_info_monitor: String,
}

/// The file operations that the dispatcher uses for its flag files and for the
/// test binary.
pub trait CameraFileSystem: Send + Sync {
    /// `base::DeleteFile`. Returns false when the file could not be deleted.
    fn delete_file(&self, path: &Path) -> bool;

    /// `base::PathExists`.
    fn path_exists(&self, path: &Path) -> bool;

    /// `base::File` with `FLAG_CREATE_ALWAYS | FLAG_WRITE`, then `Close()`. The
    /// C++ code does not check the result.
    fn create_file_always(&self, path: &Path);
}

/// What [`CameraHalDispatcherImpl`] needs from its environment.
pub struct CameraHalDispatcherDeps {
    /// The service manager of the device.
    pub service_manager: Arc<dyn ServiceManagerProxy>,
    /// The names of the services.
    pub service_names: CameraServiceNames,
    /// The files of the flags and of the test binary.
    pub file_system: Arc<dyn CameraFileSystem>,
    /// The randomness and the system calls of the token manager.
    pub token_system: Arc<dyn TokenSystem + Send + Sync>,
    /// `base::CommandLine::ForCurrentProcess()`.
    pub command_line: CommandLine,
    /// `ash::features::IsVideoConferenceEnabled()`.
    pub video_conference_enabled: bool,
}

/// The token system of the dispatcher, shared with the threads that use the
/// token manager.
#[derive(Clone)]
pub struct SharedTokenSystem(Arc<dyn TokenSystem + Send + Sync>);

impl Random for SharedTokenSystem {
    fn next_u64(&self) -> u64 {
        self.0.next_u64()
    }
}

impl TokenSystem for SharedTokenSystem {
    fn arc_camera_gid(&self) -> u32 {
        self.0.arc_camera_gid()
    }

    fn create_directory(&self, dir: &Path) -> bool {
        self.0.create_directory(dir)
    }

    fn set_posix_permissions(&self, dir: &Path, mode: u32) -> bool {
        self.0.set_posix_permissions(dir, mode)
    }

    fn chown_group(&self, dir: &Path, gid: u32) -> bool {
        self.0.chown_group(dir, gid)
    }

    fn create_file(&self, path: &Path, contents: &[u8]) -> bool {
        self.0.create_file(path, contents)
    }
}

/// The state of a client observer: its type, which authentication can change,
/// and its auth token.
pub struct CameraClientObserverState {
    client_type: Mutex<CameraClientType>,
    auth_token: Option<UnguessableToken>,
}

impl CameraClientObserverState {
    /// `CameraClientObserver(type, auth_token)`. An empty token is `None`.
    pub fn new(client_type: CameraClientType, auth_token: Option<UnguessableToken>) -> Self {
        Self {
            client_type: Mutex::new(client_type),
            auth_token,
        }
    }

    /// `GetType()`.
    pub fn get_type(&self) -> CameraClientType {
        *lock(&self.client_type)
    }

    /// `GetAuthToken()`.
    pub fn get_auth_token(&self) -> Option<UnguessableToken> {
        self.auth_token
    }

    /// `Authenticate(TokenManager*)`: when the token is accepted, the type is
    /// the one that the token manager authenticated.
    pub fn authenticate(&self, token_manager: &TokenManager<SharedTokenSystem>) -> bool {
        let client_type = self.get_type();
        match token_manager.authenticate_client(client_type, self.auth_token) {
            Some(authenticated_type) => {
                *lock(&self.client_type) = authenticated_type;
                true
            }
            None => false,
        }
    }
}

/// `media::CameraClientObserver`: a client that the dispatcher connects to the
/// camera HAL server.
pub trait CameraClientObserver: Send + Sync {
    /// The state that the base class holds.
    fn client_observer_state(&self) -> &CameraClientObserverState;

    /// `OnChannelCreated`: the camera module of the HAL server is available.
    fn on_channel_created(&self, camera_module: PendingCameraModule);

    /// `GetType()`.
    fn get_type(&self) -> CameraClientType {
        self.client_observer_state().get_type()
    }

    /// `GetAuthToken()`.
    fn get_auth_token(&self) -> Option<UnguessableToken> {
        self.client_observer_state().get_auth_token()
    }

    /// `Authenticate(TokenManager*)`.
    fn authenticate(&self, token_manager: &TokenManager<SharedTokenSystem>) -> bool {
        self.client_observer_state().authenticate(token_manager)
    }
}

/// `media::CameraActiveClientObserver`. The default calls do nothing.
pub trait CameraActiveClientObserver: Send + Sync {
    /// `OnActiveClientChange`. `is_new_active_client` is true if the client of
    /// `client_type` becomes active. `active_device_ids` are the devices of the
    /// open cameras of the client; empty means that the client is inactive.
    fn on_active_client_change(
        &self,
        _client_type: CameraClientType,
        _is_new_active_client: bool,
        _active_device_ids: &BTreeSet<String>,
    ) {
    }
}

/// `media::CameraPrivacySwitchObserver`. The default calls do nothing.
pub trait CameraPrivacySwitchObserver: Send + Sync {
    /// `OnCameraHWPrivacySwitchStateChanged`.
    fn on_camera_hw_privacy_switch_state_changed(
        &self,
        _device_id: &str,
        _state: CameraPrivacySwitchState,
    ) {
    }

    /// `OnCameraSWPrivacySwitchStateChanged`.
    fn on_camera_sw_privacy_switch_state_changed(&self, _state: CameraPrivacySwitchState) {}
}

/// `media::CameraEffectObserver`: told the new camera effects. The default call
/// does nothing.
pub trait CameraEffectObserver: Send + Sync {
    /// `OnCameraEffectChanged`. `new_effects` is `None` when the camera
    /// effects could not be set, because the HAL server is not there.
    fn on_camera_effect_changed(&self, _new_effects: Option<&EffectsConfig>) {}
}

/// `base::ScopedObservationTraits<CameraHalDispatcherImpl, CameraEffectObserver>`.
/// A scoped observation adds and removes the observer with these calls.
pub struct ScopedObservationTraits;

impl ScopedObservationTraits {
    /// `AddObserver`.
    pub fn add_observer(source: &CameraHalDispatcherImpl, observer: Arc<dyn CameraEffectObserver>) {
        source.add_camera_effect_observer(observer);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(
        source: &CameraHalDispatcherImpl,
        observer: &Arc<dyn CameraEffectObserver>,
    ) {
        source.remove_camera_effect_observer(observer);
    }
}

/// A list of observers that other threads can change. The observers are called
/// on the thread that makes the change, after the list is unlocked.
struct ObserverListThreadSafe<T: ?Sized>(Mutex<Vec<Arc<T>>>);

impl<T: ?Sized> Default for ObserverListThreadSafe<T> {
    fn default() -> Self {
        Self(Mutex::new(Vec::new()))
    }
}

impl<T: ?Sized> ObserverListThreadSafe<T> {
    fn add_observer(&self, observer: Arc<T>) {
        let mut observers = lock(&self.0);
        if !observers.iter().any(|o| Arc::ptr_eq(o, &observer)) {
            observers.push(observer);
        }
    }

    fn remove_observer(&self, observer: &Arc<T>) {
        lock(&self.0).retain(|o| !Arc::ptr_eq(o, observer));
    }

    fn snapshot(&self) -> Vec<Arc<T>> {
        lock(&self.0).clone()
    }

    fn contains(&self, observer: &Arc<T>) -> bool {
        lock(&self.0).iter().any(|o| Arc::ptr_eq(o, observer))
    }

    /// Calls the observers in the order of the list. As `NotifyWrapper` of the
    /// C++ class, an observer that is removed before its turn is not called.
    fn notify(&self, mut call: impl FnMut(&T)) {
        for observer in self.snapshot() {
            if self.contains(&observer) {
                call(observer.as_ref());
            }
        }
    }
}

/// `media::CameraHalDispatcherImpl`.
///
/// Dropping the dispatcher stops its thread, as the C++ destructor does.
pub struct CameraHalDispatcherImpl {
    core: Arc<Core>,
}

impl CameraHalDispatcherImpl {
    /// The constructor of the C++ class, which is private there. The port
    /// makes it public, since no singleton is needed to create it.
    pub fn new(deps: CameraHalDispatcherDeps) -> Self {
        let core = Arc::new_cyclic(|weak| Core {
            weak: weak.clone(),
            service_manager: deps.service_manager,
            service_names: deps.service_names,
            file_system: deps.file_system,
            command_line: deps.command_line,
            video_conference_enabled: deps.video_conference_enabled,
            token_manager: Mutex::new(TokenManager::new(SharedTokenSystem(deps.token_system))),
            proxy: Mutex::new(None),
            state: Mutex::new(ProxyState::default()),
            opened_camera_id_map: Mutex::new(BTreeMap::new()),
            camera_id_to_device_id: Mutex::new(BTreeMap::new()),
            device_id_to_hw_privacy_switch_state: Mutex::new(BTreeMap::new()),
            active_client_observers: ObserverListThreadSafe::default(),
            privacy_switch_observers: ObserverListThreadSafe::default(),
            camera_effect_observers: ObserverListThreadSafe::default(),
            mojo_service_manager_observer: Mutex::new(None),
            vcd_info_observer_impl: Mutex::new(None),
            receiver_generation: AtomicU64::new(0),
        });
        Self { core }
    }

    /// `GetInstance()`: the process-wide dispatcher. `make_deps` is called once,
    /// when the dispatcher is created; later calls return the same dispatcher.
    pub fn get_instance(
        make_deps: impl FnOnce() -> CameraHalDispatcherDeps,
    ) -> &'static CameraHalDispatcherImpl {
        static INSTANCE: OnceLock<CameraHalDispatcherImpl> = OnceLock::new();
        INSTANCE.get_or_init(|| Self::new(make_deps()))
    }

    /// `Start()`: starts the thread, writes the flag files, and connects to the
    /// services. Returns false if the thread or the test token could not be
    /// started.
    pub fn start(&self) -> bool {
        self.core.start()
    }

    /// `AddClientObserver`: registers `observer` and gives `result_callback` the
    /// result. Waits until the observer is registered. Requires a started
    /// dispatcher.
    pub fn add_client_observer(
        &self,
        observer: Arc<dyn CameraClientObserver>,
        result_callback: Box<dyn FnOnce(i32) + Send>,
    ) {
        self.core.add_client_observer(observer, result_callback);
    }

    /// `IsStarted()`.
    pub fn is_started(&self) -> bool {
        self.core.is_started()
    }

    /// `AddActiveClientObserver`: tells `observer` the active clients now, then
    /// reports the changes.
    pub fn add_active_client_observer(&self, observer: Arc<dyn CameraActiveClientObserver>) {
        self.core.add_active_client_observer(observer);
    }

    /// `RemoveActiveClientObserver`.
    pub fn remove_active_client_observer(&self, observer: &Arc<dyn CameraActiveClientObserver>) {
        self.core.active_client_observers.remove_observer(observer);
    }

    /// `AddCameraPrivacySwitchObserver`: returns the hardware privacy switch
    /// state of each device that has reported one.
    pub fn add_camera_privacy_switch_observer(
        &self,
        observer: Arc<dyn CameraPrivacySwitchObserver>,
    ) -> BTreeMap<String, CameraPrivacySwitchState> {
        self.core.privacy_switch_observers.add_observer(observer);
        lock(&self.core.device_id_to_hw_privacy_switch_state).clone()
    }

    /// `RemoveCameraPrivacySwitchObserver`.
    pub fn remove_camera_privacy_switch_observer(
        &self,
        observer: &Arc<dyn CameraPrivacySwitchObserver>,
    ) {
        self.core.privacy_switch_observers.remove_observer(observer);
    }

    /// `AddCameraEffectObserver`.
    pub fn add_camera_effect_observer(&self, observer: Arc<dyn CameraEffectObserver>) {
        self.core.camera_effect_observers.add_observer(observer);
    }

    /// `RemoveCameraEffectObserver`.
    pub fn remove_camera_effect_observer(&self, observer: &Arc<dyn CameraEffectObserver>) {
        self.core.camera_effect_observers.remove_observer(observer);
    }

    /// `RemoveClientObservers`: removes the observers and waits until they are
    /// removed.
    pub fn remove_client_observers(&self, client_observers: Vec<Arc<dyn CameraClientObserver>>) {
        self.core.remove_client_observers(client_observers);
    }

    /// `GetCameraSWPrivacySwitchState`: `callback` gets the state, which is
    /// `Unknown` when the service is not connected.
    pub fn get_camera_sw_privacy_switch_state(
        &self,
        callback: Box<dyn FnOnce(CameraPrivacySwitchState) + Send>,
    ) {
        self.core.get_camera_sw_privacy_switch_state(callback);
    }

    /// `SetCameraSWPrivacySwitchState`.
    pub fn set_camera_sw_privacy_switch_state(&self, state: CameraPrivacySwitchState) {
        self.core.set_camera_sw_privacy_switch_state(state);
    }

    /// `RegisterPluginVmToken`.
    pub fn register_plugin_vm_token(&self, token: Option<UnguessableToken>) {
        lock(&self.core.token_manager).register_plugin_vm_token(token);
    }

    /// `UnregisterPluginVmToken`.
    pub fn unregister_plugin_vm_token(&self, token: Option<UnguessableToken>) {
        lock(&self.core.token_manager).unregister_plugin_vm_token(token);
    }

    /// `AddCameraIdToDeviceIdEntry`.
    pub fn add_camera_id_to_device_id_entry(&self, camera_id: i32, device_id: &str) {
        self.core
            .add_camera_id_to_device_id_entry(camera_id, device_id);
    }

    /// `RegisterClientWithToken`, the call of a client through the
    /// CameraHalDispatcher mojom. `reply_to` is the queue of the caller: the
    /// reply is posted to it, as `BindPostTaskToCurrentDefault` does in the C++
    /// code. Without a queue, the reply runs on the dispatcher thread.
    pub fn register_client_with_token(
        &self,
        client: Box<dyn CameraHalClient>,
        client_type: CameraClientType,
        auth_token: Option<UnguessableToken>,
        reply_to: Option<RemotePoster>,
        callback: RegisterClientWithTokenCallback,
    ) {
        self.core
            .register_client_with_token(client, client_type, auth_token, reply_to, callback);
    }

    /// `CameraDeviceActivityChange`.
    pub fn camera_device_activity_change(
        &self,
        camera_id: i32,
        opened: bool,
        client_type: CameraClientType,
    ) {
        self.core
            .camera_device_activity_change(camera_id, opened, client_type);
    }

    /// `CameraPrivacySwitchStateChange`.
    pub fn camera_privacy_switch_state_change(
        &self,
        state: CameraPrivacySwitchState,
        camera_id: i32,
    ) {
        self.core
            .camera_privacy_switch_state_change(state, camera_id);
    }

    /// `CameraSWPrivacySwitchStateChange`.
    pub fn camera_sw_privacy_switch_state_change(&self, state: CameraPrivacySwitchState) {
        self.core.camera_sw_privacy_switch_state_change(state);
    }

    /// `CameraEffectChange`: does nothing, as in the C++ code.
    pub fn camera_effect_change(&self, config: Option<EffectsConfig>) {
        self.core.camera_effect_change(config);
    }

    /// `AutoFramingStateChange`: does nothing, as in the C++ code.
    pub fn auto_framing_state_change(&self, state: CameraAutoFramingState) {
        self.core.auto_framing_state_change(state);
    }

    /// `GetTokenForTrustedClient`: `None` for a client that is not trusted.
    pub fn get_token_for_trusted_client(
        &self,
        client_type: CameraClientType,
    ) -> Option<UnguessableToken> {
        lock(&self.core.token_manager).get_token_for_trusted_client(client_type)
    }

    /// `SetAutoFramingState`.
    pub fn set_auto_framing_state(&self, state: CameraAutoFramingState) {
        self.core.set_auto_framing_state(state);
    }

    /// `GetAutoFramingSupported`. The reply goes to `reply_to`, as for
    /// [`Self::register_client_with_token`].
    pub fn get_auto_framing_supported(
        &self,
        reply_to: Option<RemotePoster>,
        callback: Box<dyn FnOnce(bool) + Send>,
    ) {
        self.core.get_auto_framing_supported(reply_to, callback);
    }

    /// `SetCameraEffects`. A null config is `None`.
    pub fn set_camera_effects(&self, config: Option<EffectsConfig>) {
        self.core.set_camera_effects(config);
    }

    /// `GetTokenManagerForTesting`. The guard gives access to the manager, as
    /// the C++ pointer does.
    pub fn get_token_manager_for_testing(&self) -> MutexGuard<'_, TokenManager<SharedTokenSystem>> {
        lock(&self.core.token_manager)
    }

    /// `ServiceProvider::Request`: a client asked for the CameraHalDispatcher
    /// service through `receiver`.
    pub fn request(&self, identity: ProcessIdentity, receiver: Handle) {
        self.core.request(identity, receiver);
    }
}

impl Drop for CameraHalDispatcherImpl {
    /// `~CameraHalDispatcherImpl`: stops the thread when it runs.
    fn drop(&mut self) {
        self.core.stop_proxy_thread();
    }
}

/// Locks a mutex, and keeps going after a panic in another thread.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The key of an observer: its address, as the C++ code sorts raw pointers.
fn observer_key(observer: &Arc<dyn CameraClientObserver>) -> usize {
    Arc::as_ptr(observer) as *const () as usize
}

/// Wraps `callback` so that it runs on the queue of the caller, when there is
/// one.
fn reply_on<T: Send + 'static>(
    reply_to: Option<RemotePoster>,
    callback: Box<dyn FnOnce(T) + Send>,
) -> Box<dyn FnOnce(T) + Send> {
    match reply_to {
        None => callback,
        Some(poster) => Box::new(move |value| {
            let _ = poster.post(move || callback(value));
        }),
    }
}

/// `CreateEnableDisableFile`.
fn create_enable_disable_file(
    file_system: &dyn CameraFileSystem,
    enable_path: &Path,
    disable_path: &Path,
    should_enable: bool,
    should_remove_both: bool,
) {
    // Remove the enable file when the target is to disable, or to remove both.
    if !should_enable || should_remove_both {
        file_system.delete_file(enable_path);
    }
    // Remove the disable file when the target is to enable, or to remove both.
    if should_enable || should_remove_both {
        file_system.delete_file(disable_path);
    }
    if should_remove_both {
        return;
    }
    let new_file = if should_enable {
        enable_path
    } else {
        disable_path
    };
    // Add the file if it does not exist yet.
    if !file_system.path_exists(new_file) {
        file_system.create_file_always(new_file);
    }
}

/// The client observer of a camera HAL client that registered with
/// `RegisterClientWithToken`. It owns the remote to the client.
struct MojoCameraClientObserver {
    state: CameraClientObserverState,
    client: Mutex<Box<dyn CameraHalClient>>,
}

impl MojoCameraClientObserver {
    fn new(
        client: Box<dyn CameraHalClient>,
        client_type: CameraClientType,
        auth_token: Option<UnguessableToken>,
    ) -> Self {
        Self {
            state: CameraClientObserverState::new(client_type, auth_token),
            client: Mutex::new(client),
        }
    }

    /// `client().set_disconnect_handler(...)`.
    fn set_client_disconnect_handler(&self, handler: Box<dyn FnOnce() + Send>) {
        lock(&self.client).set_disconnect_handler(handler);
    }
}

impl CameraClientObserver for MojoCameraClientObserver {
    fn client_observer_state(&self) -> &CameraClientObserverState {
        &self.state
    }

    fn on_channel_created(&self, camera_module: PendingCameraModule) {
        lock(&self.client).set_up_channel(camera_module);
    }
}

/// A one-shot event, as `base::WaitableEvent` with manual reset.
#[derive(Default)]
struct Signal {
    signaled: Mutex<bool>,
    changed: Condvar,
}

impl Signal {
    fn signal(&self) {
        *lock(&self.signaled) = true;
        self.changed.notify_all();
    }

    fn wait(&self) {
        let mut signaled = lock(&self.signaled);
        while !*signaled {
            signaled = self
                .changed
                .wait(signaled)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}

/// The thread that runs the Mojo communication.
struct ProxyThread {
    poster: RemotePoster,
    quit: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

/// The state that only the proxy thread changes.
#[derive(Default)]
struct ProxyState {
    camera_service: Option<Box<dyn CrosCameraService>>,
    camera_service_observer: Option<Arc<dyn CrosCameraServiceObserver>>,
    client_observers: BTreeMap<usize, Arc<dyn CameraClientObserver>>,
    mojo_client_observers: BTreeMap<usize, Arc<dyn CameraClientObserver>>,
    current_auto_framing_state: CameraAutoFramingState,
    auto_framing_supported_callback: Option<Box<dyn FnOnce(bool) + Send>>,
    current_effects: Option<EffectsConfig>,
    initial_effects: Option<EffectsConfig>,
}

/// The shared state of the dispatcher. The public type is a handle to it.
struct Core {
    /// The handle that the tasks and the callbacks of the dispatcher use.
    weak: Weak<Core>,
    service_manager: Arc<dyn ServiceManagerProxy>,
    service_names: CameraServiceNames,
    file_system: Arc<dyn CameraFileSystem>,
    command_line: CommandLine,
    video_conference_enabled: bool,
    token_manager: Mutex<TokenManager<SharedTokenSystem>>,
    /// `proxy_thread_`: `Some` while the thread runs.
    proxy: Mutex<Option<ProxyThread>>,
    state: Mutex<ProxyState>,
    opened_camera_id_map: Mutex<BTreeMap<CameraClientType, BTreeSet<i32>>>,
    camera_id_to_device_id: Mutex<BTreeMap<i32, String>>,
    device_id_to_hw_privacy_switch_state: Mutex<BTreeMap<String, CameraPrivacySwitchState>>,
    active_client_observers: ObserverListThreadSafe<dyn CameraActiveClientObserver>,
    privacy_switch_observers: ObserverListThreadSafe<dyn CameraPrivacySwitchObserver>,
    camera_effect_observers: ObserverListThreadSafe<dyn CameraEffectObserver>,
    mojo_service_manager_observer: MojoObserverSlot,
    vcd_info_observer_impl: Mutex<Option<Arc<VcdInfoObserverImpl>>>,
    /// Counts the stops of the proxy thread. A CameraHalDispatcher pipe that was
    /// bound before a stop does not serve calls after it, as `receiver_set_` is
    /// cleared by `StopOnProxyThread`.
    receiver_generation: AtomicU64,
}

// The CameraHalDispatcher pipes that `ServiceProvider::Request` gave to a
// thread. Pipe ends are `Rc`-based, so they are bound on the thread that takes
// them out of the handle table, as `ServiceReceiver` does.
thread_local! {
    static CAMERA_HAL_DISPATCHER_RECEIVERS: ReceiverSet<dyn CameraHalDispatcher> =
        ReceiverSet::default();
}

/// Serves the CameraHalDispatcher calls of one pipe. It holds a weak handle to
/// the dispatcher, so that the pipe does not keep the dispatcher alive.
struct CameraHalDispatcherTarget {
    core: Weak<Core>,
    /// The value of `Core::receiver_generation` when the pipe was bound.
    generation: u64,
}

impl CameraHalDispatcherTarget {
    /// The dispatcher, if it still exists and the pipe was not cleared.
    fn live_core(&self) -> Option<Arc<Core>> {
        let core = self.core.upgrade()?;
        (core.receiver_generation.load(Ordering::SeqCst) == self.generation).then_some(core)
    }
}

impl CameraHalDispatcher for CameraHalDispatcherTarget {
    fn register_client_with_token(
        &self,
        client: Box<dyn CameraHalClient>,
        client_type: CameraClientType,
        auth_token: Option<UnguessableToken>,
        callback: Box<dyn FnOnce(i32) + Send>,
    ) {
        // The reply runs on the proxy thread: the pipe has no queue of its own
        // here to post it to.
        if let Some(core) = self.live_core() {
            core.register_client_with_token(client, client_type, auth_token, None, callback);
        }
    }

    fn camera_device_activity_change(
        &self,
        camera_id: i32,
        opened: bool,
        client_type: CameraClientType,
    ) {
        if let Some(core) = self.live_core() {
            core.camera_device_activity_change(camera_id, opened, client_type);
        }
    }

    fn camera_privacy_switch_state_change(&self, state: CameraPrivacySwitchState, camera_id: i32) {
        if let Some(core) = self.live_core() {
            core.camera_privacy_switch_state_change(state, camera_id);
        }
    }

    fn camera_sw_privacy_switch_state_change(&self, state: CameraPrivacySwitchState) {
        if let Some(core) = self.live_core() {
            core.camera_sw_privacy_switch_state_change(state);
        }
    }

    fn camera_effect_change(&self, config: Option<EffectsConfig>) {
        if let Some(core) = self.live_core() {
            core.camera_effect_change(config);
        }
    }

    fn auto_framing_state_change(&self, state: CameraAutoFramingState) {
        if let Some(core) = self.live_core() {
            core.auto_framing_state_change(state);
        }
    }
}

impl Core {
    /// Posts `task` to the proxy thread. Returns false when the thread is not
    /// running.
    fn post_to_proxy(&self, task: impl FnOnce(Arc<Core>) + Send + 'static) -> bool {
        let poster = lock(&self.proxy).as_ref().map(|proxy| proxy.poster.clone());
        let Some(poster) = poster else {
            return false;
        };
        let weak = self.weak.clone();
        poster.post(move || {
            if let Some(core) = weak.upgrade() {
                task(core);
            }
        })
    }

    /// `StartThreads`: starts the proxy thread.
    fn start_threads(&self) -> bool {
        debug_assert!(!self.is_started());
        let (poster_tx, poster_rx) = mpsc::channel();
        let quit = Arc::new(AtomicBool::new(false));
        let thread_quit = Arc::clone(&quit);
        let spawned = std::thread::Builder::new()
            .name("CameraProxyThread".to_owned())
            .spawn(move || {
                let queue = TaskQueue::default();
                if poster_tx.send(queue.remote_poster()).is_err() {
                    return;
                }
                while !thread_quit.load(Ordering::SeqCst) {
                    queue.run_until_remote_task(Duration::from_millis(10));
                }
            });
        let Ok(join) = spawned else {
            return false;
        };
        let Ok(poster) = poster_rx.recv() else {
            return false;
        };
        *lock(&self.proxy) = Some(ProxyThread {
            poster,
            quit,
            join: Some(join),
        });
        true
    }

    /// Stops the proxy thread after the tasks that are queued. Does nothing
    /// when the thread is not running.
    fn stop_proxy_thread(&self) {
        let Some(mut proxy) = lock(&self.proxy).take() else {
            return;
        };
        let weak = self.weak.clone();
        let _ = proxy.poster.post(move || {
            if let Some(core) = weak.upgrade() {
                core.stop_on_proxy_thread();
            }
        });
        let quit = Arc::clone(&proxy.quit);
        let _ = proxy
            .poster
            .post(move || quit.store(true, Ordering::SeqCst));
        if let Some(join) = proxy.join.take() {
            let _ = join.join();
        }
    }

    fn is_started(&self) -> bool {
        lock(&self.proxy).is_some()
    }

    /// `Start()`.
    fn start(&self) -> bool {
        debug_assert!(!self.is_started());
        if !self.start_threads() {
            return false;
        }
        let command_line = &self.command_line;
        create_enable_disable_file(
            self.file_system.as_ref(),
            Path::new(FORCE_ENABLE_AE_PATH),
            Path::new(FORCE_DISABLE_AE_PATH),
            command_line.switch_value(switches::FORCE_CONTROL_FACE_AE) == "enable",
            !command_line.has_switch(switches::FORCE_CONTROL_FACE_AE),
        );
        create_enable_disable_file(
            self.file_system.as_ref(),
            Path::new(FORCE_ENABLE_AUTO_FRAMING_PATH),
            Path::new(FORCE_DISABLE_AUTO_FRAMING_PATH),
            command_line.switch_value(switches::AUTO_FRAMING_OVERRIDE)
                == switches::AUTO_FRAMING_FORCE_ENABLED,
            !command_line.has_switch(switches::AUTO_FRAMING_OVERRIDE),
        );
        create_enable_disable_file(
            self.file_system.as_ref(),
            Path::new(FORCE_ENABLE_EFFECTS_PATH),
            Path::new(FORCE_DISABLE_EFFECTS_PATH),
            self.video_conference_enabled,
            false,
        );

        // The tokens are generated before the socket is available, since once
        // it is, every client connects and fetches a token.
        if self.has_cros_camera_test() && !lock(&self.token_manager).generate_test_client_token() {
            return false;
        }

        let weak = self.weak.clone();
        let observer = MojoServiceManagerObserver::create(
            self.service_manager.as_ref(),
            &self.service_names.cros_camera_service,
            Box::new(move || {
                if let Some(core) = weak.upgrade() {
                    core.try_connect_to_camera_service();
                }
            }),
            Box::new(|| {}),
        );
        *lock(&self.mojo_service_manager_observer) = observer;

        let weak = self.weak.clone();
        let vcd_info_observer_impl = VcdInfoObserverImpl::new(
            Arc::clone(&self.service_manager),
            &self.service_names.video_capture_device_info_monitor,
            Box::new(move |camera_id, device_id| {
                if let Some(core) = weak.upgrade() {
                    core.add_camera_id_to_device_id_entry(camera_id, device_id);
                }
            }),
        );
        *lock(&self.vcd_info_observer_impl) = Some(vcd_info_observer_impl);

        if self.service_manager.is_bound() {
            self.service_manager.register(
                &self.service_names.cros_camera_hal_dispatcher,
                Box::new(ServiceProviderTarget(self.weak.clone())),
            );
        }
        true
    }

    /// `HasCrosCameraTest`.
    fn has_cros_camera_test(&self) -> bool {
        self.file_system
            .path_exists(Path::new(CROS_CAMERA_TEST_PATH))
    }

    /// `TryConnectToCameraService`.
    fn try_connect_to_camera_service(&self) {
        assert!(
            self.service_manager.is_bound(),
            "CHECK(IsServiceManagerBound()) failed"
        );
        let camera_service = self.service_manager.request_cros_camera_service();
        let _ = self.post_to_proxy(move |core| {
            core.bind_camera_service_on_proxy_thread(camera_service);
        });
    }

    /// `BindCameraServiceOnProxyThread`.
    fn bind_camera_service_on_proxy_thread(&self, mut camera_service: Box<dyn CrosCameraService>) {
        let weak = self.weak.clone();
        camera_service.set_disconnect_handler(Box::new(move || {
            if let Some(core) = weak.upgrade() {
                core.on_camera_service_connection_error();
            }
        }));
        let mut guard = lock(&self.state);
        let state: &mut ProxyState = &mut guard;
        debug_assert!(state.camera_service.is_none());
        state.camera_service = Some(camera_service);
        if let Some(service) = state.camera_service.as_mut() {
            if let Some(callback) = state.auto_framing_supported_callback.take() {
                service.get_auto_framing_supported(callback);
            }
            service.set_auto_framing_state(state.current_auto_framing_state);
        }

        // Only called when an effect is set.
        if state.initial_effects.is_some() || state.current_effects.is_some() {
            // The current effects are newer than the initial ones, since the
            // camera server may have crashed and restarted: use them.
            let config = if state.current_effects.is_none() {
                state.initial_effects.clone()
            } else {
                state.current_effects.clone()
            };
            self.set_camera_effects_on_proxy_thread(state, config, true);
        }

        let observer_target: Arc<dyn CrosCameraServiceObserver> =
            Arc::new(CrosCameraServiceObserverTarget(self.weak.clone()));
        let observer_weak = Arc::downgrade(&observer_target);
        state.camera_service_observer = Some(observer_target);
        if let Some(service) = state.camera_service.as_mut() {
            service.add_cros_camera_service_observer(observer_weak);
        }

        // Set up the channels of the clients that registered before the service
        // started, or after it disconnected.
        let client_observers: Vec<Arc<dyn CameraClientObserver>> =
            state.client_observers.values().cloned().collect();
        for client_observer in &client_observers {
            self.establish_mojo_channel(state, client_observer);
        }
    }

    /// `AddClientObserver`.
    fn add_client_observer(
        &self,
        observer: Arc<dyn CameraClientObserver>,
        result_callback: Box<dyn FnOnce(i32) + Send>,
    ) {
        debug_assert!(self.is_started());
        let added = Arc::new(Signal::default());
        let added_signal = Arc::clone(&added);
        if !self.post_to_proxy(move |core| {
            core.add_client_observer_on_proxy_thread(observer, result_callback, Some(added_signal));
        }) {
            return;
        }
        added.wait();
    }

    /// `AddClientObserverOnProxyThread`.
    fn add_client_observer_on_proxy_thread(
        &self,
        observer: Arc<dyn CameraClientObserver>,
        result_callback: Box<dyn FnOnce(i32) + Send>,
        added: Option<Arc<Signal>>,
    ) {
        let authenticated = {
            let token_manager = lock(&self.token_manager);
            observer.authenticate(&token_manager)
        };
        if !authenticated {
            result_callback(-EPERM);
            // `added` is signaled on this path too, so that a caller that waits
            // for it returns.
            if let Some(added) = added {
                added.signal();
            }
            return;
        }
        {
            let mut guard = lock(&self.state);
            let state: &mut ProxyState = &mut guard;
            // If the cros camera service is stopped, the observer stays in the
            // list, and its channel is set up when the service starts.
            if state.camera_service.is_some() {
                self.establish_mojo_channel(state, &observer);
            }
            state
                .client_observers
                .insert(observer_key(&observer), observer);
        }
        result_callback(0);
        if let Some(added) = added {
            added.signal();
        }
    }

    /// `EstablishMojoChannel`.
    fn establish_mojo_channel(
        &self,
        state: &mut ProxyState,
        client_observer: &Arc<dyn CameraClientObserver>,
    ) {
        let client_type = client_observer.get_type();
        let auth_token = client_observer.get_auth_token();
        let weak = self.weak.clone();
        if let Some(service) = state.camera_service.as_mut() {
            service.get_camera_module(
                client_type,
                Box::new(move |camera_module| {
                    if let Some(core) = weak.upgrade() {
                        let _ = core.post_to_proxy(move |core| {
                            core.on_get_camera_module(auth_token, camera_module);
                        });
                    }
                }),
            );
        }
    }

    /// `OnGetCameraModule`.
    fn on_get_camera_module(
        &self,
        auth_token: Option<UnguessableToken>,
        camera_module: PendingCameraModule,
    ) {
        let observer = lock(&self.state)
            .client_observers
            .values()
            .find(|observer| observer.get_auth_token() == auth_token)
            .cloned();
        if let Some(observer) = observer {
            observer.on_channel_created(camera_module);
        }
    }

    /// `OnCameraServiceConnectionError`.
    fn on_camera_service_connection_error(&self) {
        // The observers are called after every lock is released, so that an
        // observer can call back into the dispatcher.
        let (inactive_clients, service, service_observer) = {
            let mut opened_camera_id_map = lock(&self.opened_camera_id_map);
            let (service, service_observer) = {
                let mut guard = lock(&self.state);
                let state: &mut ProxyState = &mut guard;
                (
                    state.camera_service.take(),
                    state.camera_service_observer.take(),
                )
            };
            let inactive_clients: Vec<CameraClientType> = opened_camera_id_map
                .iter()
                .filter(|(_, camera_ids)| !camera_ids.is_empty())
                .map(|(client_type, _)| *client_type)
                .collect();
            opened_camera_id_map.clear();
            (inactive_clients, service, service_observer)
        };
        // Dropping the service and its observer may run code of the caller.
        drop(service);
        drop(service_observer);
        for client_type in inactive_clients {
            self.active_client_observers.notify(|observer| {
                observer.on_active_client_change(client_type, false, &BTreeSet::new());
            });
        }

        lock(&self.device_id_to_hw_privacy_switch_state).clear();
        self.privacy_switch_observers.notify(|observer| {
            observer
                .on_camera_hw_privacy_switch_state_changed("", CameraPrivacySwitchState::Unknown);
        });
    }

    /// `OnCameraHalClientConnectionError`.
    fn on_camera_hal_client_connection_error(
        &self,
        client_observer: Arc<dyn CameraClientObserver>,
    ) {
        self.cleanup_client_on_proxy_thread(&client_observer);
    }

    /// `CleanupClientOnProxyThread`: forgets the client, and tells the active
    /// client observers that it is no longer active.
    fn cleanup_client_on_proxy_thread(&self, client_observer: &Arc<dyn CameraClientObserver>) {
        let client_type = client_observer.get_type();
        let was_active = {
            let mut opened_camera_id_map = lock(&self.opened_camera_id_map);
            let was_active = opened_camera_id_map
                .get(&client_type)
                .is_some_and(|camera_ids| !camera_ids.is_empty());
            opened_camera_id_map.remove(&client_type);
            was_active
        };
        // The observers are called without the lock, so that they can call back.
        if was_active {
            self.active_client_observers.notify(|observer| {
                observer.on_active_client_change(client_type, false, &BTreeSet::new());
            });
        }

        let key = observer_key(client_observer);
        let mut guard = lock(&self.state);
        let state: &mut ProxyState = &mut guard;
        state.mojo_client_observers.remove(&key);
        state.client_observers.remove(&key);
    }

    /// `RemoveClientObserversOnProxyThread`.
    fn remove_client_observers_on_proxy_thread(
        &self,
        client_observers: Vec<Arc<dyn CameraClientObserver>>,
        removed: Arc<Signal>,
    ) {
        for client_observer in &client_observers {
            self.cleanup_client_on_proxy_thread(client_observer);
        }
        removed.signal();
    }

    /// `RemoveClientObservers`.
    fn remove_client_observers(&self, client_observers: Vec<Arc<dyn CameraClientObserver>>) {
        if client_observers.is_empty() {
            return;
        }
        debug_assert!(self.is_started());
        let removed = Arc::new(Signal::default());
        let removed_signal = Arc::clone(&removed);
        if !self.post_to_proxy(move |core| {
            core.remove_client_observers_on_proxy_thread(client_observers, removed_signal);
        }) {
            return;
        }
        removed.wait();
    }

    /// `StopOnProxyThread`.
    fn stop_on_proxy_thread(&self) {
        {
            let mut guard = lock(&self.state);
            let state: &mut ProxyState = &mut guard;
            state.mojo_client_observers.clear();
            state.client_observers.clear();
            state.camera_service_observer = None;
            state.camera_service = None;
        }
        self.receiver_generation.fetch_add(1, Ordering::SeqCst);
        lock(&self.device_id_to_hw_privacy_switch_state).clear();
    }

    /// `AddActiveClientObserver`.
    fn add_active_client_observer(&self, observer: Arc<dyn CameraActiveClientObserver>) {
        // The observer is added under the lock, so that no change is missed. It
        // is told the active clients after the lock is released, so that it can
        // call back into the dispatcher.
        let active_clients: Vec<(CameraClientType, BTreeSet<String>)> = {
            let opened_camera_id_map = lock(&self.opened_camera_id_map);
            let active_clients = opened_camera_id_map
                .iter()
                .filter(|(_, camera_ids)| !camera_ids.is_empty())
                .map(|(client_type, camera_ids)| {
                    (
                        *client_type,
                        self.get_device_ids_from_camera_ids(camera_ids),
                    )
                })
                .collect();
            self.active_client_observers
                .add_observer(Arc::clone(&observer));
            active_clients
        };
        for (client_type, device_ids) in active_clients {
            observer.on_active_client_change(client_type, true, &device_ids);
        }
    }

    /// `GetCameraSWPrivacySwitchState`.
    fn get_camera_sw_privacy_switch_state(
        &self,
        callback: Box<dyn FnOnce(CameraPrivacySwitchState) + Send>,
    ) {
        if !self.is_started() {
            callback(CameraPrivacySwitchState::Unknown);
            return;
        }
        let _ = self.post_to_proxy(move |core| {
            core.get_camera_sw_privacy_switch_state_on_proxy_thread(callback);
        });
    }

    /// `GetCameraSWPrivacySwitchStateOnProxyThread`.
    fn get_camera_sw_privacy_switch_state_on_proxy_thread(
        &self,
        callback: Box<dyn FnOnce(CameraPrivacySwitchState) + Send>,
    ) {
        let mut guard = lock(&self.state);
        if let Some(service) = guard.camera_service.as_mut() {
            service.get_camera_sw_privacy_switch_state(callback);
            return;
        }
        drop(guard);
        callback(CameraPrivacySwitchState::Unknown);
    }

    /// `SetCameraSWPrivacySwitchState`.
    fn set_camera_sw_privacy_switch_state(&self, state: CameraPrivacySwitchState) {
        if !self.is_started() {
            return;
        }
        let _ = self.post_to_proxy(move |core| {
            core.set_camera_sw_privacy_switch_state_on_proxy_thread(state);
        });
    }

    /// `SetCameraSWPrivacySwitchStateOnProxyThread`.
    fn set_camera_sw_privacy_switch_state_on_proxy_thread(&self, state: CameraPrivacySwitchState) {
        if let Some(service) = lock(&self.state).camera_service.as_mut() {
            service.set_camera_sw_privacy_switch_state(state);
        }
    }

    /// `AddCameraIdToDeviceIdEntry`.
    fn add_camera_id_to_device_id_entry(&self, camera_id: i32, device_id: &str) {
        lock(&self.camera_id_to_device_id).insert(camera_id, device_id.to_owned());
    }

    /// `RegisterClientWithToken`.
    fn register_client_with_token(
        &self,
        client: Box<dyn CameraHalClient>,
        client_type: CameraClientType,
        auth_token: Option<UnguessableToken>,
        reply_to: Option<RemotePoster>,
        callback: RegisterClientWithTokenCallback,
    ) {
        let callback = reply_on(reply_to, callback);
        let _ = self.post_to_proxy(move |core| {
            core.register_client_with_token_on_proxy_thread(
                client,
                client_type,
                auth_token,
                callback,
            );
        });
    }

    /// `RegisterClientWithTokenOnProxyThread`.
    fn register_client_with_token_on_proxy_thread(
        &self,
        client: Box<dyn CameraHalClient>,
        client_type: CameraClientType,
        auth_token: Option<UnguessableToken>,
        callback: RegisterClientWithTokenCallback,
    ) {
        let client_observer = Arc::new(MojoCameraClientObserver::new(
            client,
            client_type,
            auth_token,
        ));
        let weak_observer = Arc::downgrade(&client_observer);
        let weak_core = self.weak.clone();
        client_observer.set_client_disconnect_handler(Box::new(move || {
            if let (Some(core), Some(observer)) = (weak_core.upgrade(), weak_observer.upgrade()) {
                core.on_camera_hal_client_connection_error(observer);
            }
        }));
        let observer: Arc<dyn CameraClientObserver> = client_observer;
        self.add_client_observer_on_proxy_thread(Arc::clone(&observer), callback, None);
        lock(&self.state)
            .mojo_client_observers
            .insert(observer_key(&observer), observer);
    }

    /// `CameraDeviceActivityChange`.
    fn camera_device_activity_change(
        &self,
        camera_id: i32,
        opened: bool,
        client_type: CameraClientType,
    ) {
        let (is_new_active_client, device_ids) = {
            let mut opened_camera_id_map = lock(&self.opened_camera_id_map);
            let camera_id_set = opened_camera_id_map.entry(client_type).or_default();
            if opened {
                if !camera_id_set.insert(camera_id) {
                    // A duplicated open notification.
                    return;
                }
            } else if !camera_id_set.remove(&camera_id) {
                // The camera was not open: the client lost both connections.
                return;
            }
            let is_new_active_client = camera_id_set.len() == 1 && opened;
            let device_ids = self.get_device_ids_from_camera_ids(camera_id_set);
            (is_new_active_client, device_ids)
        };
        // The observers are called without the lock, so that they can call back.
        self.active_client_observers.notify(|observer| {
            observer.on_active_client_change(client_type, is_new_active_client, &device_ids);
        });
    }

    /// `CameraPrivacySwitchStateChange`.
    fn camera_privacy_switch_state_change(&self, state: CameraPrivacySwitchState, camera_id: i32) {
        let device_id = self.get_device_id_from_camera_id(camera_id);
        lock(&self.device_id_to_hw_privacy_switch_state).insert(device_id.clone(), state);
        self.privacy_switch_observers.notify(|observer| {
            observer.on_camera_hw_privacy_switch_state_changed(&device_id, state);
        });
    }

    /// `CameraSWPrivacySwitchStateChange`.
    fn camera_sw_privacy_switch_state_change(&self, state: CameraPrivacySwitchState) {
        self.privacy_switch_observers.notify(|observer| {
            observer.on_camera_sw_privacy_switch_state_changed(state);
        });
    }

    /// `CameraEffectChange`: does nothing.
    fn camera_effect_change(&self, _config: Option<EffectsConfig>) {}

    /// `AutoFramingStateChange`: does nothing.
    fn auto_framing_state_change(&self, _state: CameraAutoFramingState) {}

    /// `SetAutoFramingState`.
    fn set_auto_framing_state(&self, state: CameraAutoFramingState) {
        if !self.is_started() {
            // The dispatcher is not running, so the request is ignored.
            return;
        }
        let _ = self.post_to_proxy(move |core| {
            core.set_auto_framing_state_on_proxy_thread(state);
        });
    }

    /// `SetAutoFramingStateOnProxyThread`.
    fn set_auto_framing_state_on_proxy_thread(&self, state: CameraAutoFramingState) {
        let mut guard = lock(&self.state);
        guard.current_auto_framing_state = state;
        if let Some(service) = guard.camera_service.as_mut() {
            service.set_auto_framing_state(state);
        }
    }

    /// `GetAutoFramingSupported`.
    fn get_auto_framing_supported(
        &self,
        reply_to: Option<RemotePoster>,
        callback: Box<dyn FnOnce(bool) + Send>,
    ) {
        if !self.is_started() {
            callback(false);
            return;
        }
        let callback = reply_on(reply_to, callback);
        let _ = self.post_to_proxy(move |core| {
            core.get_auto_framing_supported_on_proxy_thread(callback);
        });
    }

    /// `GetAutoFramingSupportedOnProxyThread`.
    fn get_auto_framing_supported_on_proxy_thread(&self, callback: Box<dyn FnOnce(bool) + Send>) {
        let mut guard = lock(&self.state);
        if let Some(service) = guard.camera_service.as_mut() {
            service.get_auto_framing_supported(callback);
            return;
        }
        // Only AutozoomControllerImpl asks, so one callback is kept.
        debug_assert!(guard.auto_framing_supported_callback.is_none());
        guard.auto_framing_supported_callback = Some(callback);
    }

    /// `SetCameraEffects`.
    fn set_camera_effects(&self, config: Option<EffectsConfig>) {
        if !self.is_started() {
            // Notify with no effects, as the proxy thread is not running.
            self.camera_effect_observers
                .notify(|observer| observer.on_camera_effect_changed(None));
            return;
        }
        let _ = self.post_to_proxy(move |core| {
            core.set_camera_effects_on_proxy_thread_locked(config, false);
        });
    }

    /// `SetCameraEffectsOnProxyThread`, for callers that hold no lock.
    fn set_camera_effects_on_proxy_thread_locked(
        &self,
        config: Option<EffectsConfig>,
        is_from_register: bool,
    ) {
        let mut guard = lock(&self.state);
        if self.set_camera_effects_on_proxy_thread(&mut guard, config, is_from_register) {
            drop(guard);
            self.camera_effect_observers
                .notify(|observer| observer.on_camera_effect_changed(None));
        }
    }

    /// `SetCameraEffectsOnProxyThread`. Returns true when no camera server is
    /// registered, so that the caller notifies the observers without the state
    /// lock held.
    fn set_camera_effects_on_proxy_thread(
        &self,
        state: &mut ProxyState,
        config: Option<EffectsConfig>,
        is_from_register: bool,
    ) -> bool {
        if let Some(service) = state.camera_service.as_mut() {
            let reply_config = config.clone();
            let weak = self.weak.clone();
            service.set_camera_effect(
                config,
                Box::new(move |result| {
                    if let Some(core) = weak.upgrade() {
                        let _ = core.post_to_proxy(move |core| {
                            core.on_set_camera_effects_complete_on_proxy_thread(
                                reply_config,
                                is_from_register,
                                result,
                            );
                        });
                    }
                }),
            );
            return false;
        }
        // Keep the config, so that it is applied when the server is ready.
        state.initial_effects = config;
        true
    }

    /// `OnSetCameraEffectsCompleteOnProxyThread`.
    fn on_set_camera_effects_complete_on_proxy_thread(
        &self,
        config: Option<EffectsConfig>,
        is_from_register: bool,
        result: SetEffectResult,
    ) {
        let new_effects = {
            let mut guard = lock(&self.state);
            // The new config is applied when setting the effects succeeded. When
            // it failed, a register keeps the default effects, and any other
            // call keeps the current ones.
            let new_effects = match result {
                SetEffectResult::Ok => config,
                SetEffectResult::Error => {
                    if is_from_register {
                        Some(EffectsConfig::new())
                    } else {
                        guard.current_effects.clone()
                    }
                }
            };
            // Record the up-to-date effects, and drop the initial ones.
            guard.current_effects = new_effects.clone();
            if guard.current_effects.is_some() {
                guard.initial_effects = None;
            }
            new_effects
        };
        self.camera_effect_observers
            .notify(|observer| observer.on_camera_effect_changed(new_effects.as_ref()));
    }

    /// `GetDeviceIdFromCameraId`. Returns an empty string for an unknown camera.
    fn get_device_id_from_camera_id(&self, camera_id: i32) -> String {
        lock(&self.camera_id_to_device_id)
            .get(&camera_id)
            .cloned()
            .unwrap_or_default()
    }

    /// `GetDeviceIdsFromCameraIds`.
    fn get_device_ids_from_camera_ids(&self, camera_ids: &BTreeSet<i32>) -> BTreeSet<String> {
        camera_ids
            .iter()
            .map(|camera_id| self.get_device_id_from_camera_id(*camera_id))
            .collect()
    }

    /// `ServiceProvider::Request` and `OnPeerConnected`: takes the pipe of the
    /// CameraHalDispatcher service from the handle table of this thread, and
    /// serves its calls. The pipe is bound on the calling thread, as the handle
    /// table is per thread.
    fn request(&self, _identity: ProcessIdentity, receiver: Handle) {
        let Some(pending) = ScopedMessagePipeHandle::from_handle(receiver)
            .into_receiver::<dyn CameraHalDispatcher>()
        else {
            return;
        };
        let target: Rc<dyn CameraHalDispatcher> = Rc::new(CameraHalDispatcherTarget {
            core: self.weak.clone(),
            generation: self.receiver_generation.load(Ordering::SeqCst),
        });
        CAMERA_HAL_DISPATCHER_RECEIVERS.with(|receivers| {
            let _ = receivers.add(target, pending);
        });
    }
}

/// Forwards the calls of the cros-camera service to the dispatcher. The service
/// holds a weak handle, so that it does not keep the dispatcher alive.
struct CrosCameraServiceObserverTarget(Weak<Core>);

impl CrosCameraServiceObserver for CrosCameraServiceObserverTarget {
    fn camera_device_activity_change(
        &self,
        camera_id: i32,
        opened: bool,
        client_type: CameraClientType,
    ) {
        if let Some(core) = self.0.upgrade() {
            core.camera_device_activity_change(camera_id, opened, client_type);
        }
    }

    fn camera_privacy_switch_state_change(&self, state: CameraPrivacySwitchState, camera_id: i32) {
        if let Some(core) = self.0.upgrade() {
            core.camera_privacy_switch_state_change(state, camera_id);
        }
    }

    fn camera_sw_privacy_switch_state_change(&self, state: CameraPrivacySwitchState) {
        if let Some(core) = self.0.upgrade() {
            core.camera_sw_privacy_switch_state_change(state);
        }
    }

    fn camera_effect_change(&self, config: Option<EffectsConfig>) {
        if let Some(core) = self.0.upgrade() {
            core.camera_effect_change(config);
        }
    }

    fn auto_framing_state_change(&self, state: CameraAutoFramingState) {
        if let Some(core) = self.0.upgrade() {
            core.auto_framing_state_change(state);
        }
    }
}

/// The `ServiceProvider` that the dispatcher registers with the service manager.
struct ServiceProviderTarget(Weak<Core>);

impl ServiceProvider for ServiceProviderTarget {
    fn request(&self, client_identity: ProcessIdentity, receiver: Handle) {
        if let Some(core) = self.0.upgrade() {
            core.request(client_identity, receiver);
        }
    }
}

/// The callback of [`VcdInfoObserverImpl`] for a camera id and its device id.
type DeviceIdCallback = Box<dyn Fn(i32, &str) + Send + Sync>;

/// The slot of the service manager observer of the dispatcher and of a
/// [`VcdInfoObserverImpl`].
type MojoObserverSlot = Mutex<Option<Box<MojoServiceManagerObserver>>>;

/// `CameraHalDispatcherImpl::VCDInfoObserverImpl`: follows the devices that the
/// video capture device info monitor reports.
struct VcdInfoObserverImpl {
    weak: Weak<VcdInfoObserverImpl>,
    service_manager: Arc<dyn ServiceManagerProxy>,
    on_get_camera_id_to_device_id_callback: DeviceIdCallback,
    mojo_service_manager_observer: MojoObserverSlot,
    vcd_info_monitor: Mutex<Option<Box<dyn VideoCaptureDeviceInfoMonitor>>>,
    /// The receiver of the monitor's observer calls.
    observer_receiver: Mutex<Option<Arc<dyn VideoCaptureDeviceInfoObserver>>>,
}

impl VcdInfoObserverImpl {
    /// The constructor. It observes `service_name` with the service manager.
    fn new(
        service_manager: Arc<dyn ServiceManagerProxy>,
        service_name: &str,
        on_get_camera_id_to_device_id_callback: DeviceIdCallback,
    ) -> Arc<Self> {
        let this = Arc::new_cyclic(|weak| Self {
            weak: weak.clone(),
            service_manager: Arc::clone(&service_manager),
            on_get_camera_id_to_device_id_callback,
            mojo_service_manager_observer: Mutex::new(None),
            vcd_info_monitor: Mutex::new(None),
            observer_receiver: Mutex::new(None),
        });
        let weak = Arc::downgrade(&this);
        let observer = MojoServiceManagerObserver::create(
            service_manager.as_ref(),
            service_name,
            Box::new(move || {
                if let Some(this) = weak.upgrade() {
                    this.connect_to_vcd_info_monitor_service();
                }
            }),
            Box::new(|| {}),
        );
        *lock(&this.mojo_service_manager_observer) = observer;
        this
    }

    /// `ConnectToVCDInfoMonitorService`.
    fn connect_to_vcd_info_monitor_service(&self) {
        let mut monitor = self
            .service_manager
            .request_video_capture_device_info_monitor();
        let target: Arc<dyn VideoCaptureDeviceInfoObserver> =
            Arc::new(VcdInfoObserverTarget(self.weak.clone()));
        let observer = Arc::downgrade(&target);
        monitor.add_video_capture_device_info_observer(observer);
        let weak = self.weak.clone();
        monitor.set_disconnect_handler(Box::new(move || {
            if let Some(this) = weak.upgrade() {
                this.reset_mojo_interface();
            }
        }));
        *lock(&self.observer_receiver) = Some(target);
        *lock(&self.vcd_info_monitor) = Some(monitor);
    }

    /// `ResetMojoInterface`.
    fn reset_mojo_interface(&self) {
        *lock(&self.vcd_info_monitor) = None;
        *lock(&self.observer_receiver) = None;
    }
}

/// The receiver of the monitor's calls for a [`VcdInfoObserverImpl`].
struct VcdInfoObserverTarget(Weak<VcdInfoObserverImpl>);

impl VideoCaptureDeviceInfoObserver for VcdInfoObserverTarget {
    fn on_get_camera_id_to_device_id_mapping(&self, camera_id: i32, device_id: &str) {
        if let Some(this) = self.0.upgrade() {
            (this.on_get_camera_id_to_device_id_callback)(camera_id, device_id);
        }
    }
}

#[cfg(test)]
mod tests;
