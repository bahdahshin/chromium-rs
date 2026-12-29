// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/model_broker_client.{h,cc}`.
//!
//! The mojo pipes are the ones of `chromium_mojom::bindings`: calls are posted
//! to a [`TaskQueue`] and arrive in order. The C++ `ModelClient`, `Lease`,
//! `ModelSubscriberImpl`, `ModelSubscriber` and `ModelBrokerClient` are here,
//! with the same states and transitions.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, PendingReceiver, PendingRemote, Receiver, Remote};
use chromium_mojom::components::optimization_guide::public::mojom::model_broker as mojom;
use chromium_mojom::components::optimization_guide::public::mojom::model_broker::ModelSubscriber as _;
use chromium_mojom::services::on_device_model::public::mojom::download_observer::DownloadObserver;
use chromium_mojom::services::on_device_model::public::mojom::on_device_model::{
    Capabilities as MojomCapabilities, Session, SessionParams,
};
use chromium_proto::components::optimization_guide::proto::model_quality_metadata::OnDeviceModelVersions;
use chromium_proto::components::optimization_guide::proto::on_device_model_execution_config::OnDeviceModelExecutionFeatureConfig;
use chromium_proto::wire::Message;
use components_optimization_guide_s1::on_device_model_names::{
    convert_component_key_to_enum, OnDeviceBaseModel,
};
use components_optimization_guide_s1::optimization_guide_logger::OptimizationGuideLogger;
use components_optimization_guide_s12::on_device_context::{
    BitmapToMojom, OnDeviceOptions, OnDeviceOptionsClient,
};
use components_optimization_guide_s2::on_device_features::{
    to_on_device_feature, to_use_case_name,
};
use components_optimization_guide_s3::on_device_capability::{
    OnDeviceSession, SessionConfigParams, TokenLimits,
};
use components_optimization_guide_s6::optimization_guide_features::is_on_device_execution_enabled;
use components_optimization_guide_s9::on_device_model_feature_adapter::{
    OnDeviceModelFeatureAdapter, ResponseParserFactory,
};
use services_webnn_s1::on_device_model_capabilities::{Capabilities, CapabilityFlags};

/// `base::WeakPtr<OptimizationGuideLogger>`.
pub type LoggerWeak = Weak<OptimizationGuideLogger>;

/// `ModelClient::CreateSessionResult` and `ModelSubscriber::CreateSessionResult`:
/// `std::unique_ptr<OnDeviceSession>`, where `None` is a null pointer.
pub type CreateSessionResult = Option<Box<dyn OnDeviceSession>>;

/// `ModelSubscriber::CreateSessionCallback`.
pub type CreateSessionCallback = Box<dyn FnOnce(CreateSessionResult)>;

/// `ModelSubscriber::ClientCallback`: gets a weak pointer to the client, which
/// is null when the client is not available.
pub type ClientCallback = Box<dyn FnOnce(Weak<ModelClient>)>;

/// `ModelBrokerClient::CheckAvailabilityCallback`. `None` means that the model
/// is available.
pub type CheckAvailabilityCallback = Box<dyn FnOnce(Option<mojom::ModelUnavailableInfo>)>;

/// `ModelBrokerClient::GetConfigCallback`.
pub type GetConfigCallback =
    Box<dyn FnOnce(Option<chromium_mojom::mojo::public::mojom::base::proto_wrapper::ProtoWrapper>)>;

/// The objects that a session needs from the process, which are globals in
/// C++: the factory of the sessions (`SessionImpl`), the queue that the mojo
/// pipes run on, the histograms, the conversion of bitmaps and the parser of
/// responses. Each object of the broker gets the same `Rc` of this.
pub struct SessionEnv {
    /// Makes the sessions. C++ constructs `SessionImpl` directly.
    pub factory: Rc<dyn SessionFactory>,
    /// The queue that the mojo pipes run on.
    pub task_queue: TaskQueue,
    /// Where the token counts are recorded.
    pub histograms: Histograms,
    /// Makes the mojom form of the bitmaps of a request.
    pub bitmap_to_mojom: BitmapToMojom,
    /// Makes the response parsers of the feature adapters.
    pub response_parser_factory: Rc<dyn ResponseParserFactory>,
}

/// `SessionImpl(feature, opts)`, which the port of `session_impl.cc` gives.
pub trait SessionFactory {
    /// Creates a session of `feature` with `options`.
    fn create_session(
        &self,
        feature: mojom::OnDeviceFeature,
        options: OnDeviceOptions,
    ) -> Box<dyn OnDeviceSession>;
}

/// Converts the mojom capabilities of a solution to the set of flags. The
/// typemap of C++ maps the three fields to their flags.
pub fn capabilities_from_mojom(capabilities: &MojomCapabilities) -> Capabilities {
    let mut result = Capabilities::new();
    if capabilities.image_input {
        result.insert(CapabilityFlags::ImageInput);
    }
    if capabilities.audio_input {
        result.insert(CapabilityFlags::AudioInput);
    }
    if capabilities.thinking {
        result.insert(CapabilityFlags::Thinking);
    }
    result
}

/// Converts a set of flags to the mojom capabilities. Tool use has no field in
/// the mojom form.
pub fn capabilities_to_mojom(capabilities: &Capabilities) -> MojomCapabilities {
    MojomCapabilities {
        image_input: capabilities.contains(&CapabilityFlags::ImageInput),
        audio_input: capabilities.contains(&CapabilityFlags::AudioInput),
        thinking: capabilities.contains(&CapabilityFlags::Thinking),
    }
}

/// `ProtoWrapper::As<T>()`: decodes the bytes of a wrapper. C++ returns
/// `std::nullopt` when the bytes are not a `T`.
fn proto_from_wrapper<T: Message>(
    wrapper: &chromium_mojom::mojo::public::mojom::base::proto_wrapper::ProtoWrapper,
) -> Option<T> {
    T::decode(&wrapper.smuggled).ok()
}

/// `GetBaseModelFromVersions()`.
fn get_base_model_from_versions(versions: &OnDeviceModelVersions) -> OnDeviceBaseModel {
    convert_component_key_to_enum(
        versions
            .on_device_model_service_version
            .as_ref()
            .and_then(|version| version.on_device_base_model_metadata.as_ref())
            .and_then(|metadata| metadata.base_model_name.as_ref())
            .map(|name| name.as_bytes())
            .unwrap_or_default(),
    )
}

/// `CreateSessionWithParams()`.
fn create_session_with_params(
    config_params: &SessionConfigParams,
    logger: &LoggerWeak,
    client: Weak<ModelClient>,
) -> CreateSessionResult {
    client
        .upgrade()?
        .create_session(config_params.clone(), logger.clone())
}

/// Runs the closures in order, after the caller has ended its borrows.
fn run_all(closures: Vec<Box<dyn FnOnce()>>) {
    for closure in closures {
        closure();
    }
}

/// Makes `WrapCallbackWithDefaultInvokeIfNotRun`: the callback runs with `None`
/// if the reply is dropped without running.
fn wrap_with_default_invoke(
    callback: GetConfigCallback,
) -> Box<dyn FnOnce(Option<chromium_mojom::mojo::public::mojom::base::proto_wrapper::ProtoWrapper>)>
{
    struct DefaultInvoke(Rc<RefCell<Option<GetConfigCallback>>>);
    impl Drop for DefaultInvoke {
        fn drop(&mut self) {
            let callback = self.0.borrow_mut().take();
            if let Some(callback) = callback {
                callback(None);
            }
        }
    }
    let slot = Rc::new(RefCell::new(Some(callback)));
    let guard = DefaultInvoke(slot);
    Box::new(move |value| {
        let callback = guard.0.borrow_mut().take();
        if let Some(callback) = callback {
            callback(value);
        }
    })
}

/// `ModelClient::Lease`: keeps a draining `ModelClient` alive while sessions
/// use it. The lease holds a weak pointer, so it is empty when the client is
/// gone.
#[derive(Default)]
pub struct Lease {
    client: Weak<ModelClient>,
    /// Whether this lease counted itself on the client. C++ counts only when the
    /// weak pointer is valid, and releases the same count.
    counted: bool,
}

impl Lease {
    /// `Lease(WeakPtr<ModelClient>)`: adds a lease if the client is alive.
    fn new(client: Weak<ModelClient>) -> Self {
        let counted = match client.upgrade() {
            Some(client) => {
                client.add_lease();
                true
            }
            None => false,
        };
        Self { client, counted }
    }

    /// `client()`: the client, or `None` when the lease is empty.
    pub fn client(&self) -> Option<Rc<ModelClient>> {
        self.client.upgrade()
    }

    /// `Clone()`: another lease on the same client.
    pub fn clone_lease(&self) -> Self {
        Self::new(self.client.clone())
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        if self.counted {
            if let Some(client) = self.client.upgrade() {
                client.release_lease();
            }
        }
    }
}

/// `ModelClient::OnDeviceOptionsClient`: holds a lease for the options of a
/// session.
struct OnDeviceOptionsClientImpl {
    lease: Lease,
}

impl OnDeviceOptionsClient for OnDeviceOptionsClientImpl {
    fn clone_client(&self) -> Box<dyn OnDeviceOptionsClient> {
        Box::new(OnDeviceOptionsClientImpl {
            lease: self.lease.clone_lease(),
        })
    }

    fn should_use(&self) -> bool {
        self.lease.client().is_some()
    }

    fn start_session(&self, pending: PendingReceiver<dyn Session>, params: SessionParams) {
        // Callers check `should_use()` first. Without a client the pending
        // receiver is dropped, which closes the pipe.
        if let Some(client) = self.lease.client() {
            client.remote.call(move |solution| {
                solution.create_session(pending, params);
            });
        }
    }

    fn on_response_completed(&self) {
        // An execution can finish after the client is destroyed. Only report
        // completion while the client is alive.
        if let Some(client) = self.lease.client() {
            client
                .remote
                .call(|solution| solution.report_healthy_completion());
        }
    }
}

/// `ModelClient`: a connection to a single solution, with its feature adapter
/// and metadata. Owned by a [`ModelSubscriberImpl`]. Moved to a draining set
/// when the solution is replaced.
pub struct ModelClient {
    weak_self: Weak<ModelClient>,
    remote: Remote<dyn chromium_mojom::components::optimization_guide::public::mojom::model_broker::ModelSolution>,
    feature_adapter: Rc<OnDeviceModelFeatureAdapter>,
    model_versions: OnDeviceModelVersions,
    base_model: OnDeviceBaseModel,
    capabilities: Capabilities,
    supports_decision_sessions: bool,
    feature: mojom::OnDeviceFeature,
    lease_count: Cell<usize>,
    draining: Cell<bool>,
    on_disconnect: RefCell<Option<Box<dyn FnOnce()>>>,
    env: Rc<SessionEnv>,
}

impl ModelClient {
    /// Constructs a client that binds `remote`. `on_disconnect` runs when the
    /// remote pipe disconnects, or when all draining leases are released.
    ///
    /// # Panics
    ///
    /// Panics if the feature configuration or the model versions of `config`
    /// cannot be read as their proto messages.
    pub fn new(
        remote: PendingRemote<dyn mojom::ModelSolution>,
        config: mojom::ModelSolutionConfig,
        device_capabilities: Capabilities,
        on_disconnect: Option<Box<dyn FnOnce()>>,
        env: Rc<SessionEnv>,
    ) -> Rc<Self> {
        let feature_config: OnDeviceModelExecutionFeatureConfig =
            proto_from_wrapper(&config.feature_config)
                .unwrap_or_else(|| panic!("ModelClient: the feature config cannot be read"));
        let model_versions: OnDeviceModelVersions = proto_from_wrapper(&config.model_versions)
            .unwrap_or_else(|| panic!("ModelClient: the model versions cannot be read"));
        let feature_adapter = Rc::new(OnDeviceModelFeatureAdapter::new(
            feature_config,
            env.response_parser_factory.as_ref(),
        ));
        let base_model = get_base_model_from_versions(&model_versions);
        // Tool use is assumed supported since it is gated by RuntimeEnabledFeatures
        // in Blink. Tracked in crbug.com/422803232: expose actual model tool use
        // capability from model metadata instead of assuming support.
        let mut capabilities = capabilities_from_mojom(&config.model_capabilities);
        capabilities.retain(|flag| device_capabilities.contains(flag));
        capabilities.insert(CapabilityFlags::ToolUse);
        let feature = to_on_device_feature(feature_adapter.config().feature.unwrap_or_default())
            .unwrap_or(mojom::OnDeviceFeature::kTest);
        let client = Rc::new_cyclic(|weak| ModelClient {
            weak_self: weak.clone(),
            remote: remote.bind(),
            feature_adapter,
            model_versions,
            base_model,
            capabilities,
            supports_decision_sessions: config.supports_decision_sessions,
            feature,
            lease_count: Cell::new(0),
            draining: Cell::new(false),
            on_disconnect: RefCell::new(on_disconnect),
            env,
        });
        // The remote is destroyed with the client, which cancels the disconnect
        // notification before the client is freed.
        let weak = Rc::downgrade(&client);
        client.remote.set_disconnect_handler(move || {
            if let Some(client) = weak.upgrade() {
                client.on_disconnect();
            }
        });
        client
    }

    /// `AcquireLease()`.
    pub fn acquire_lease(&self) -> Lease {
        Lease::new(self.weak_self.clone())
    }

    /// `HasLeases()`.
    pub fn has_leases(&self) -> bool {
        self.lease_count.get() > 0
    }

    /// `Drain()`: transitions to draining mode and replaces the disconnect
    /// callback with `on_drained`, which runs when all leases are released or
    /// the remote disconnects.
    ///
    /// # Panics
    ///
    /// Panics unless there are leases and the client is not draining yet.
    pub fn drain(&self, on_drained: Box<dyn FnOnce()>) {
        assert!(self.has_leases(), "ModelClient::Drain requires leases");
        assert!(!self.draining.get(), "ModelClient::Drain called twice");
        self.draining.set(true);
        let previous = self.on_disconnect.replace(Some(on_drained));
        drop(previous);
    }

    /// `GetWeakPtr()`.
    pub fn get_weak_ptr(&self) -> Weak<ModelClient> {
        self.weak_self.clone()
    }

    /// `solution()`: the remote of the solution.
    pub fn solution(
        &self,
    ) -> &Remote<dyn chromium_mojom::components::optimization_guide::public::mojom::model_broker::ModelSolution>{
        &self.remote
    }

    /// `feature_adapter()`.
    pub fn feature_adapter(&self) -> &OnDeviceModelFeatureAdapter {
        &self.feature_adapter
    }

    /// `capabilities()`: the intersection of the model and device capabilities.
    pub fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    /// `token_limits()`.
    pub fn token_limits(&self) -> &TokenLimits {
        self.feature_adapter.get_token_limits()
    }

    /// `GetSamplingParamsConfig()`.
    pub fn sampling_params_config(
        &self,
    ) -> components_optimization_guide_s3::on_device_capability::SamplingParamsConfig {
        self.feature_adapter.get_sampling_params_config()
    }

    /// `GetFeatureMetadata()`.
    pub fn feature_metadata(
        &self,
    ) -> &chromium_proto::components::optimization_guide::proto::common_types::Any {
        self.feature_adapter.get_feature_metadata()
    }

    /// `base_model()`.
    pub fn base_model(&self) -> OnDeviceBaseModel {
        self.base_model
    }

    /// `supports_decision_sessions()`: whether the solution supports
    /// `CreateDecisionSession()`.
    pub fn supports_decision_sessions(&self) -> bool {
        self.supports_decision_sessions
    }

    /// `CreateSession()`: creates a session that holds a lease on this client.
    pub fn create_session(
        &self,
        config_params: SessionConfigParams,
        logger: LoggerWeak,
    ) -> CreateSessionResult {
        let mut session_params = config_params;
        if session_params.sampling_params.is_none() {
            session_params.sampling_params =
                Some(self.feature_adapter.get_default_sampling_params());
        }
        let mut options = OnDeviceOptions::new(
            Box::new(OnDeviceOptionsClientImpl {
                lease: self.acquire_lease(),
            }),
            self.env.task_queue.clone(),
            self.env.histograms.clone(),
            self.env.bitmap_to_mojom.clone(),
        );
        options.model_versions = self.model_versions.clone();
        options.base_model = self.base_model;
        options.adapter = Some(self.feature_adapter.clone());
        options.token_limits = *self.feature_adapter.get_token_limits();
        options.logger = Some(logger);
        options.session_params = session_params;
        Some(self.env.factory.create_session(self.feature, options))
    }

    /// `OnDisconnect()`.
    ///
    /// # Panics
    ///
    /// Panics if there is no callback to run, as the C++ `CHECK` does.
    fn on_disconnect(&self) {
        let callback = self.on_disconnect.borrow_mut().take();
        match callback {
            Some(callback) => callback(),
            None => panic!("ModelClient::OnDisconnect without a callback"),
        }
    }

    /// `AddLease()`.
    fn add_lease(&self) {
        self.lease_count.set(self.lease_count.get() + 1);
    }

    /// `ReleaseLease()`.
    ///
    /// # Panics
    ///
    /// Panics if there is no lease to release.
    fn release_lease(&self) {
        let count = self.lease_count.get();
        assert!(count > 0, "ModelClient::ReleaseLease without a lease");
        self.lease_count.set(count - 1);
        if count - 1 == 0 && self.draining.get() {
            self.on_disconnect();
        }
    }
}

/// The state of a [`ModelSubscriberImpl`]. Shared with the callbacks of the
/// client, which hold it weakly.
#[derive(Default)]
struct SubscriberState {
    callbacks: RefCell<Vec<(ClientCallback, WaitPolicy)>>,
    unavailable_info: RefCell<Option<mojom::ModelUnavailableInfo>>,
    capabilities: RefCell<Capabilities>,
    client: RefCell<Option<Rc<ModelClient>>>,
    draining_clients: RefCell<Vec<Rc<ModelClient>>>,
    env: RefCell<Option<Rc<SessionEnv>>>,
}

/// How long a waiter waits when the model is unavailable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WaitPolicy {
    /// Waits through a transient error, and fails on `kNotSupported`.
    WaitThroughTransientError,
    /// Fails on `kNotSupported` and `kTransientError`.
    FailOnTransientError,
    /// Fails on any unavailable state.
    FailOnAnyUnavailable,
}

/// `ModelSubscriberImpl`: a `ModelSubscriber` that the broker updates. Clones
/// share the same state, which the mojo receiver of [`ModelSubscriber`] uses.
#[derive(Clone)]
pub struct ModelSubscriberImpl {
    state: Rc<SubscriberState>,
}

impl Default for ModelSubscriberImpl {
    fn default() -> Self {
        Self::new()
    }
}

impl ModelSubscriberImpl {
    /// `ModelSubscriberImpl()`. The client that it creates gets no session
    /// environment until [`ModelSubscriberImpl::set_env`] is called.
    pub fn new() -> Self {
        Self {
            state: Rc::new(SubscriberState::default()),
        }
    }

    /// Gives the session environment that the clients of this subscriber use.
    pub fn set_env(&self, env: Rc<SessionEnv>) {
        self.state.env.replace(Some(env));
    }

    /// `unavailable_info()`: the info of the last `Unavailable()`, or `None` when
    /// a solution is available or availability has not been reported yet.
    pub fn unavailable_info(&self) -> Option<mojom::ModelUnavailableInfo> {
        self.state.unavailable_info.borrow().clone()
    }

    /// `unavailable_reason()`.
    pub fn unavailable_reason(&self) -> Option<mojom::ModelUnavailableReason> {
        self.state
            .unavailable_info
            .borrow()
            .as_ref()
            .map(|info| info.reason)
    }

    /// `client()`: the active client, if any.
    pub fn client(&self) -> Option<Rc<ModelClient>> {
        self.state.client.borrow().clone()
    }

    /// `CreateSession()`: creates a session as soon as a model is available.
    /// Calls `callback` with `None` if the state becomes `kNotSupported`.
    pub fn create_session(
        &self,
        config_params: SessionConfigParams,
        callback: CreateSessionCallback,
        logger: LoggerWeak,
    ) {
        self.wait_for_client(
            Box::new(move |client| {
                callback(create_session_with_params(&config_params, &logger, client));
            }),
            true,
        );
    }

    /// `WaitForClient()`: calls `callback` with the client once it is available.
    /// Calls it with a null weak pointer if the state becomes `kNotSupported`,
    /// or `kTransientError` when `fail_on_transient_error` is true.
    pub fn wait_for_client(&self, callback: ClientCallback, fail_on_transient_error: bool) {
        let policy = if fail_on_transient_error {
            WaitPolicy::FailOnTransientError
        } else {
            WaitPolicy::WaitThroughTransientError
        };
        self.state.callbacks.borrow_mut().push((callback, policy));
        run_all(self.flush_model_client_callbacks());
    }

    /// `GetClientIfAvailable()`: calls `callback` once the initial availability
    /// is known, with a null weak pointer if the model is unavailable for any
    /// reason.
    pub fn get_client_if_available(&self, callback: ClientCallback) {
        self.state
            .callbacks
            .borrow_mut()
            .push((callback, WaitPolicy::FailOnAnyUnavailable));
        run_all(self.flush_model_client_callbacks());
    }

    /// `FlushModelClientCallbacks()`: collects the callbacks that are ready.
    /// The caller runs them with [`run_all`] once it no longer borrows `self`.
    fn flush_model_client_callbacks(&self) -> Vec<Box<dyn FnOnce()>> {
        let mut closures: Vec<Box<dyn FnOnce()>> = Vec::new();
        let client = self.state.client.borrow().clone();
        if let Some(client) = client {
            let weak = Rc::downgrade(&client);
            let callbacks = std::mem::take(&mut *self.state.callbacks.borrow_mut());
            for (callback, _) in callbacks {
                let weak = weak.clone();
                closures.push(Box::new(move || callback(weak)));
            }
        } else if let Some(reason) = self.unavailable_reason() {
            let mut kept = Vec::new();
            let entries = std::mem::take(&mut *self.state.callbacks.borrow_mut());
            for (callback, policy) in entries {
                let should_fail = match policy {
                    WaitPolicy::WaitThroughTransientError => {
                        reason == mojom::ModelUnavailableReason::kNotSupported
                    }
                    WaitPolicy::FailOnTransientError => {
                        reason == mojom::ModelUnavailableReason::kNotSupported
                            || reason == mojom::ModelUnavailableReason::kTransientError
                    }
                    WaitPolicy::FailOnAnyUnavailable => true,
                };
                if should_fail {
                    closures.push(Box::new(move || callback(Weak::new())));
                } else {
                    kept.push((callback, policy));
                }
            }
            *self.state.callbacks.borrow_mut() = kept;
        }
        closures
    }

    /// `OnClientDisconnected()`: drops the active client.
    fn on_client_disconnected(&self) {
        let client = self.state.client.replace(None);
        drop(client);
    }

    /// `OnDrainingClientDone()`: forgets a draining client once it is drained.
    ///
    /// # Panics
    ///
    /// Panics unless exactly one draining client is removed, as the C++
    /// `CHECK_EQ` does.
    fn on_draining_client_done(&self, client: &Weak<ModelClient>) {
        // The removed clients are dropped after the borrow ends, since dropping
        // a client can run code that uses the draining set.
        let (removed, dropped) = {
            let mut draining = self.state.draining_clients.borrow_mut();
            let mut kept = Vec::with_capacity(draining.len());
            let mut dropped = Vec::new();
            for entry in draining.drain(..) {
                if std::ptr::eq(Rc::as_ptr(&entry), client.as_ptr()) {
                    dropped.push(entry);
                } else {
                    kept.push(entry);
                }
            }
            *draining = kept;
            (dropped.len(), dropped)
        };
        drop(dropped);
        assert_eq!(removed, 1, "a draining client was not found");
    }
}

impl chromium_mojom::components::optimization_guide::public::mojom::model_broker::ModelSubscriber
    for ModelSubscriberImpl
{
    /// `Unavailable()`: destroys the clients and fails the waiters that cannot
    /// wait any longer.
    fn unavailable(&self, info: mojom::ModelUnavailableInfo) {
        self.state.unavailable_info.replace(Some(info));
        let client = self.state.client.replace(None);
        let draining = std::mem::take(&mut *self.state.draining_clients.borrow_mut());
        drop(client);
        drop(draining);
        run_all(self.flush_model_client_callbacks());
    }

    /// `Available()`: replaces the client. The previous client drains while it
    /// has sessions.
    ///
    /// # Panics
    ///
    /// Panics if no session environment was set with [`ModelSubscriberImpl::set_env`].
    fn available(
        &self,
        config: mojom::ModelSolutionConfig,
        remote: PendingRemote<dyn mojom::ModelSolution>,
    ) {
        self.state.unavailable_info.replace(None);
        let previous = self.state.client.replace(None);
        if let Some(previous) = previous {
            if previous.has_leases() {
                let weak_previous = Rc::downgrade(&previous);
                let subscriber = Rc::downgrade(&self.state);
                previous.drain(Box::new(move || {
                    if let Some(state) = subscriber.upgrade() {
                        ModelSubscriberImpl { state }.on_draining_client_done(&weak_previous);
                    }
                }));
                self.state.draining_clients.borrow_mut().push(previous);
            } else {
                drop(previous);
            }
        }
        let env = self.state.env.borrow().clone();
        let Some(env) = env else {
            panic!("ModelSubscriberImpl::Available without a session environment");
        };
        let subscriber = Rc::downgrade(&self.state);
        let client = ModelClient::new(
            remote,
            config,
            self.state.capabilities.borrow().clone(),
            Some(Box::new(move || {
                if let Some(state) = subscriber.upgrade() {
                    ModelSubscriberImpl { state }.on_client_disconnected();
                }
            })),
            env,
        );
        self.state.client.replace(Some(client));
        run_all(self.flush_model_client_callbacks());
    }

    /// `CapabilitiesUpdated()`.
    fn capabilities_updated(&self, capabilities: MojomCapabilities) {
        self.state
            .capabilities
            .replace(capabilities_from_mojom(&capabilities));
    }
}

/// `ModelSubscriber`: a subscriber that is bound to a mojo receiver. It is
/// unavailable when the broker pipe closes before a solution is sent.
pub struct ModelSubscriber {
    subscriber: ModelSubscriberImpl,
    /// Keeps the pipe bound: dropping the receiver closes it.
    _receiver: Receiver<dyn mojom::ModelSubscriber>,
}

impl ModelSubscriber {
    /// Binds the subscriber to `pending`, which the broker sends its updates to.
    pub fn new(pending: PendingReceiver<dyn mojom::ModelSubscriber>, env: Rc<SessionEnv>) -> Self {
        let subscriber = ModelSubscriberImpl::new();
        subscriber.set_env(env);
        let receiver = pending.bind(Rc::new(subscriber.clone()));
        let on_disconnect = subscriber.clone();
        receiver.set_disconnect_handler(move || {
            // Disconnects occur if the broker rejected the connection, or if the
            // broker was destroyed.
            on_disconnect.unavailable(mojom::ModelUnavailableInfo {
                reason: mojom::ModelUnavailableReason::kNotSupported,
                detailed_reason: None,
            });
        });
        Self {
            subscriber,
            _receiver: receiver,
        }
    }

    /// The subscriber that holds the state.
    pub fn subscriber(&self) -> &ModelSubscriberImpl {
        &self.subscriber
    }
}

impl std::ops::Deref for ModelSubscriber {
    type Target = ModelSubscriberImpl;

    fn deref(&self) -> &ModelSubscriberImpl {
        &self.subscriber
    }
}

/// `ModelBrokerClient`: the client of a `ModelBroker` in another process.
pub struct ModelBrokerClient {
    state: Rc<BrokerClientState>,
}

struct BrokerClientState {
    logger: LoggerWeak,
    env: Rc<SessionEnv>,
    feature_list: FeatureList,
    subscribers: RefCell<BTreeMap<String, Rc<ModelSubscriber>>>,
    next_availability_request_id: Cell<u64>,
    pending_availability_callbacks: RefCell<BTreeMap<u64, CheckAvailabilityCallback>>,
    remote: Remote<dyn mojom::ModelBroker>,
}

impl ModelBrokerClient {
    /// Constructs a client of `remote`. `feature_list` is read for the
    /// on-device execution feature, which C++ reads from the global list.
    ///
    /// Disconnects occur if the broker rejected the initial connection or if it
    /// was destroyed.
    pub fn new(
        remote: PendingRemote<dyn mojom::ModelBroker>,
        logger: LoggerWeak,
        env: Rc<SessionEnv>,
        feature_list: FeatureList,
    ) -> Self {
        let state = Rc::new(BrokerClientState {
            logger,
            env,
            feature_list,
            subscribers: RefCell::new(BTreeMap::new()),
            next_availability_request_id: Cell::new(0),
            pending_availability_callbacks: RefCell::new(BTreeMap::new()),
            remote: remote.bind(),
        });
        let weak = Rc::downgrade(&state);
        state.remote.set_disconnect_handler(move || {
            if let Some(state) = weak.upgrade() {
                state.on_disconnect();
            }
        });
        Self { state }
    }

    /// `GetSubscriber()`: gets or creates the subscriber of `use_case`.
    pub fn get_subscriber(&self, use_case: &str) -> Rc<ModelSubscriber> {
        if let Some(subscriber) = self.state.subscribers.borrow().get(use_case) {
            return subscriber.clone();
        }
        let (pending_remote, pending_receiver) =
            pipe::<dyn mojom::ModelSubscriber>(&self.state.env.task_queue);
        let subscriber = Rc::new(ModelSubscriber::new(
            pending_receiver,
            self.state.env.clone(),
        ));
        self.state
            .subscribers
            .borrow_mut()
            .insert(use_case.to_string(), subscriber.clone());
        let options = mojom::ModelSubscriptionOptions {
            use_case: use_case.to_string(),
        };
        self.state.remote.call(move |broker| {
            broker.subscribe(options, pending_remote);
        });
        subscriber
    }

    /// `GetSubscriber(feature)`.
    pub fn get_subscriber_for_feature(
        &self,
        feature: mojom::OnDeviceFeature,
    ) -> Rc<ModelSubscriber> {
        self.get_subscriber(to_use_case_name(feature))
    }

    /// `RequestAssetsFor()`: asks for the assets of `use_case` at `priority`.
    pub fn request_assets_for(&self, use_case: &str, priority: mojom::AssetRequestPriority) {
        let use_case = use_case.to_string();
        self.state.remote.call(move |broker| {
            broker.request_assets_for(use_case, priority);
        });
    }

    /// `RequestAssetsFor(feature)`.
    pub fn request_assets_for_feature(
        &self,
        feature: mojom::OnDeviceFeature,
        priority: mojom::AssetRequestPriority,
    ) {
        self.request_assets_for(to_use_case_name(feature), priority);
    }

    /// `HasSubscriber()`.
    pub fn has_subscriber(&self, use_case: &str) -> bool {
        self.state.subscribers.borrow().contains_key(use_case)
    }

    /// `HasSubscriber(feature)`.
    pub fn has_subscriber_for_feature(&self, feature: mojom::OnDeviceFeature) -> bool {
        self.has_subscriber(to_use_case_name(feature))
    }

    /// `CheckAvailability()`: checks whether a session can be created with
    /// `capabilities`, without triggering asset downloads.
    pub fn check_availability(
        &self,
        use_case: &str,
        capabilities: &Capabilities,
        callback: CheckAvailabilityCallback,
    ) {
        if !is_on_device_execution_enabled(&self.state.feature_list) {
            callback(Some(mojom::ModelUnavailableInfo {
                reason: mojom::ModelUnavailableReason::kNotSupported,
                detailed_reason: Some(mojom::ModelNotSupportedDetailedReason::kFeatureNotEnabled),
            }));
            return;
        }
        if !self.state.remote.is_connected() {
            callback(Some(mojom::ModelUnavailableInfo {
                reason: mojom::ModelUnavailableReason::kNotSupported,
                detailed_reason: None,
            }));
            return;
        }
        let request_id = self.state.next_availability_request_id.get();
        self.state.next_availability_request_id.set(request_id + 1);
        self.state
            .pending_availability_callbacks
            .borrow_mut()
            .insert(request_id, callback);
        let use_case = use_case.to_string();
        let capabilities = capabilities_to_mojom(capabilities);
        let weak = Rc::downgrade(&self.state);
        self.state.remote.call(move |broker| {
            broker.check_availability(
                use_case,
                capabilities,
                Box::new(move |info| {
                    if let Some(state) = weak.upgrade() {
                        state.on_check_availability_reply(request_id, info);
                    }
                }),
            );
        });
    }

    /// `CheckAvailability(feature)`.
    pub fn check_availability_for_feature(
        &self,
        feature: mojom::OnDeviceFeature,
        capabilities: &Capabilities,
        callback: CheckAvailabilityCallback,
    ) {
        self.check_availability(to_use_case_name(feature), capabilities, callback);
    }

    /// `CreateSession()`: requests the assets of `use_case`, then creates a
    /// session when the model is available.
    pub fn create_session(
        &self,
        use_case: &str,
        config_params: &SessionConfigParams,
        callback: CreateSessionCallback,
    ) {
        self.request_assets_for(use_case, mojom::AssetRequestPriority::kUserBlocking);
        self.get_subscriber(use_case).create_session(
            config_params.clone(),
            callback,
            self.state.logger.clone(),
        );
    }

    /// `CreateSession(feature)`.
    pub fn create_session_for_feature(
        &self,
        feature: mojom::OnDeviceFeature,
        config_params: &SessionConfigParams,
        callback: CreateSessionCallback,
    ) {
        self.create_session(to_use_case_name(feature), config_params, callback);
    }

    /// `GetConfig()`: gets the config of `feature`, or `None` if it is not set.
    pub fn get_config(&self, feature: mojom::OnDeviceFeature, callback: GetConfigCallback) {
        self.state.remote.call(move |broker| {
            broker.get_config(feature, wrap_with_default_invoke(callback));
        });
    }

    /// `AddModelDownloadProgressObserver()`.
    pub fn add_model_download_progress_observer(
        &self,
        use_case: &str,
        observer: PendingRemote<dyn DownloadObserver>,
    ) {
        let use_case = use_case.to_string();
        self.state.remote.call(move |broker| {
            broker.add_model_download_progress_observer(use_case, observer);
        });
    }

    /// `logger()`: the logger of this client.
    pub fn logger(&self) -> LoggerWeak {
        self.state.logger.clone()
    }
}

impl BrokerClientState {
    /// `OnDisconnect()`: every pending availability check gets `kNotSupported`.
    fn on_disconnect(&self) {
        let pending = std::mem::take(&mut *self.pending_availability_callbacks.borrow_mut());
        for (_, callback) in pending {
            callback(Some(mojom::ModelUnavailableInfo {
                reason: mojom::ModelUnavailableReason::kNotSupported,
                detailed_reason: None,
            }));
        }
    }

    /// `OnCheckAvailabilityReply()`.
    ///
    /// # Panics
    ///
    /// Panics if `request_id` has no pending callback, as the C++ `CHECK` does.
    fn on_check_availability_reply(
        &self,
        request_id: u64,
        info: Option<mojom::ModelUnavailableInfo>,
    ) {
        let callback = self
            .pending_availability_callbacks
            .borrow_mut()
            .remove(&request_id);
        let Some(callback) = callback else {
            panic!("no pending availability callback for the reply");
        };
        callback(info);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::pipe;
    use components_optimization_guide_s3::on_device_capability::OnDeviceModelEligibilityReason;
    use components_optimization_guide_s4::broker_init::TaskCallback;
    use components_optimization_guide_s6::optimization_guide_features::OPTIMIZATION_GUIDE_MODEL_EXECUTION;
    use components_optimization_guide_s9::byte_size::{gib, ByteSize};
    use components_optimization_guide_s9::disk_space_status::is_free_disk_space_too_low_for_on_device_model_caches_build;

    use super::*;
    use crate::model_broker_impl::{
        MaybeSolution, ModelBrokerImpl, RefreshCallback, SolutionId, SolutionIdGenerator,
        SolutionProvider, UsagePriority, UsageTracker,
    };
    use crate::test_support::{
        session_env, session_env_with, test_solution_config, ExampleRequest, FakeBrokerSolution,
        ResponseHolder, SessionImplFactory,
    };

    /// A feature list in which on-device execution is on.
    fn enabled_features() -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&OPTIMIZATION_GUIDE_MODEL_EXECUTION, true);
        features
    }

    /// A shared slot that a callback fills, as `TestFuture` does.
    fn slot<T>() -> Rc<RefCell<Option<T>>> {
        Rc::new(RefCell::new(None))
    }

    fn not_supported() -> mojom::ModelUnavailableInfo {
        mojom::ModelUnavailableInfo {
            reason: mojom::ModelUnavailableReason::kNotSupported,
            detailed_reason: None,
        }
    }

    /// Verifies that a ModelBrokerClient that is not connected fails callbacks.
    #[test]
    fn disconnected_client() {
        let queue = TaskQueue::default();
        let (remote, receiver) = pipe::<dyn mojom::ModelBroker>(&queue);
        let client =
            ModelBrokerClient::new(remote, Weak::new(), session_env(&queue), enabled_features());
        drop(receiver);
        let result = slot();
        let sink = result.clone();
        client.create_session_for_feature(
            mojom::OnDeviceFeature::kTest,
            &SessionConfigParams::default(),
            Box::new(move |session| *sink.borrow_mut() = Some(session.is_some())),
        );
        queue.run_until_idle();
        // A broker that is never connected fails all CreateSession requests.
        assert_eq!(*result.borrow(), Some(false));
    }

    #[test]
    fn disconnected_client_check_availability() {
        let queue = TaskQueue::default();
        let (remote, receiver) = pipe::<dyn mojom::ModelBroker>(&queue);
        let client =
            ModelBrokerClient::new(remote, Weak::new(), session_env(&queue), enabled_features());
        let result = slot();
        let sink = result.clone();
        client.check_availability_for_feature(
            mojom::OnDeviceFeature::kTest,
            &Capabilities::new(),
            Box::new(move |info| *sink.borrow_mut() = Some(info)),
        );
        drop(receiver);
        queue.run_until_idle();
        assert_eq!(result.borrow().clone(), Some(Some(not_supported())));
    }

    #[test]
    fn check_availability_after_disconnect() {
        let queue = TaskQueue::default();
        let (remote, receiver) = pipe::<dyn mojom::ModelBroker>(&queue);
        let client =
            ModelBrokerClient::new(remote, Weak::new(), session_env(&queue), enabled_features());
        // Wait for the disconnect handler to fire before issuing a follow-up check.
        let initial = slot();
        let sink = initial.clone();
        client.check_availability_for_feature(
            mojom::OnDeviceFeature::kTest,
            &Capabilities::new(),
            Box::new(move |info| *sink.borrow_mut() = Some(info)),
        );
        drop(receiver);
        queue.run_until_idle();
        assert_eq!(initial.borrow().clone(), Some(Some(not_supported())));

        // Subsequent checks after disconnect resolve immediately.
        let followup = slot();
        let sink = followup.clone();
        client.check_availability_for_feature(
            mojom::OnDeviceFeature::kTest,
            &Capabilities::new(),
            Box::new(move |info| *sink.borrow_mut() = Some(info)),
        );
        assert_eq!(followup.borrow().clone(), Some(Some(not_supported())));
    }

    #[test]
    fn client_destruction_drops_pending_check_availability() {
        let queue = TaskQueue::default();
        let (remote, receiver) = pipe::<dyn mojom::ModelBroker>(&queue);
        let client =
            ModelBrokerClient::new(remote, Weak::new(), session_env(&queue), enabled_features());
        let called = Rc::new(std::cell::Cell::new(false));
        let sink = called.clone();
        client.check_availability_for_feature(
            mojom::OnDeviceFeature::kTest,
            &Capabilities::new(),
            Box::new(move |_| sink.set(true)),
        );
        drop(receiver);
        drop(client);
        assert!(!called.get());
        queue.run_until_idle();
        // The dropped callback never runs.
        assert!(!called.get());
    }

    #[test]
    fn reentrant_destruction_in_check_availability_on_disconnect() {
        let queue = TaskQueue::default();
        let (remote, receiver) = pipe::<dyn mojom::ModelBroker>(&queue);
        let client = Rc::new(RefCell::new(Some(ModelBrokerClient::new(
            remote,
            Weak::new(),
            session_env(&queue),
            enabled_features(),
        ))));
        let first = slot();
        let second = slot();
        {
            let owner = client.clone();
            let sink = first.clone();
            let check = client.borrow();
            check
                .as_ref()
                .expect("client")
                .check_availability_for_feature(
                    mojom::OnDeviceFeature::kTest,
                    &Capabilities::new(),
                    Box::new(move |info| {
                        // Destroys the client from inside its own callback.
                        let dropped = owner.borrow_mut().take();
                        drop(dropped);
                        *sink.borrow_mut() = Some(info);
                    }),
                );
            let sink = second.clone();
            check
                .as_ref()
                .expect("client")
                .check_availability_for_feature(
                    mojom::OnDeviceFeature::kTest,
                    &Capabilities::new(),
                    Box::new(move |info| *sink.borrow_mut() = Some(info)),
                );
        }
        drop(receiver);
        queue.run_until_idle();
        assert_eq!(first.borrow().clone(), Some(Some(not_supported())));
        assert_eq!(second.borrow().clone(), Some(Some(not_supported())));
        assert!(client.borrow().is_none());
    }

    /// The part of `ManifestBrokerState` that the availability tests need, with
    /// its eligibility rule. It is the usage tracker of the broker and the
    /// refresh that the broker calls.
    ///
    /// A use case that was not requested has no assets, so its eligibility is
    /// `NoOnDeviceFeatureUsed`. A requested use case needs enough free disk space
    /// to build the caches of its base model, which these tests give none, so
    /// the check of `ManifestSolutionFactory` applies with `ByteSize` of free
    /// space. Asset downloads and the 10 second freshness of the disk space are
    /// not modelled: the free space is read at every refresh.
    struct FakeManifestState {
        priorities: RefCell<BTreeMap<String, UsagePriority>>,
        free_disk_space: Cell<ByteSize>,
        features: FeatureList,
        ids: SolutionIdGenerator,
        /// The providers of the use cases of the manifest.
        providers: RefCell<Vec<(String, Rc<SolutionProvider>)>>,
    }

    impl FakeManifestState {
        /// The state with 30 GiB free, as the component fake of C++ starts with.
        fn new() -> Rc<Self> {
            Rc::new(Self {
                priorities: RefCell::new(BTreeMap::new()),
                free_disk_space: Cell::new(gib(30)),
                features: enabled_features(),
                ids: SolutionIdGenerator::default(),
                providers: RefCell::new(Vec::new()),
            })
        }

        /// The solution or the reason for `use_case`, in the order of
        /// `ManifestSolutionFactory`.
        fn solution_for(&self, use_case: &str) -> MaybeSolution {
            let priority = self
                .priorities
                .borrow()
                .get(use_case)
                .copied()
                .unwrap_or(UsagePriority::Evictable);
            if priority < UsagePriority::BestEffort {
                return Err(OnDeviceModelEligibilityReason::NoOnDeviceFeatureUsed);
            }
            if is_free_disk_space_too_low_for_on_device_model_caches_build(
                &self.features,
                self.free_disk_space.get(),
            ) {
                return Err(OnDeviceModelEligibilityReason::InsufficientDiskSpaceForCaches);
            }
            Ok(Box::new(FakeBrokerSolution::new(
                self.ids.generate_next_id(),
            )))
        }

        /// The `RefreshCallback` of the broker: updates every provider, then
        /// runs the closure.
        fn refresh(self: &Rc<Self>) -> RefreshCallback {
            let state = self.clone();
            Rc::new(move |done: Box<dyn FnOnce()>| {
                let providers = state.providers.borrow().clone();
                for (use_case, provider) in providers {
                    provider.update(state.solution_for(&use_case));
                }
                done();
            })
        }
    }

    impl UsageTracker for FakeManifestState {
        fn raise_priority(&self, use_case_name: &str, priority: UsagePriority) {
            let mut priorities = self.priorities.borrow_mut();
            let current = priorities
                .entry(use_case_name.to_string())
                .or_insert(priority);
            if *current < priority {
                *current = priority;
            }
        }

        fn get_priority(&self, use_case_name: &str) -> UsagePriority {
            self.priorities
                .borrow()
                .get(use_case_name)
                .copied()
                .unwrap_or(UsagePriority::Evictable)
        }
    }

    /// A broker that is served by a [`FakeManifestState`], which has the
    /// providers of `test` and `compose`.
    fn manifest_broker(queue: &TaskQueue) -> (ModelBrokerImpl, Rc<FakeManifestState>) {
        let state = FakeManifestState::new();
        let broker = ModelBrokerImpl::new(
            state.clone(),
            Rc::new(|task: TaskCallback| task(&Capabilities::new())),
            Rc::new(|_: &str, _| {}),
            Some(state.refresh()),
            Rc::new(|message: &str| panic!("unexpected bad message: {message}")),
            session_env(queue),
        );
        for use_case in ["test", "compose"] {
            let provider = broker.get_solution_provider(use_case);
            state
                .providers
                .borrow_mut()
                .push((use_case.to_string(), provider));
        }
        (broker, state)
    }

    fn pending_usage() -> mojom::ModelUnavailableInfo {
        mojom::ModelUnavailableInfo {
            reason: mojom::ModelUnavailableReason::kPendingUsage,
            detailed_reason: None,
        }
    }

    #[test]
    fn reentrant_destruction_in_check_availability_callback() {
        let queue = TaskQueue::default();
        let (broker, _state) = manifest_broker(&queue);
        let client = Rc::new(RefCell::new(Some(client_of(&queue, &broker))));
        let first = slot();
        {
            let owner = client.clone();
            let sink = first.clone();
            let check = client.borrow();
            check
                .as_ref()
                .expect("client")
                .check_availability_for_feature(
                    mojom::OnDeviceFeature::kTest,
                    &Capabilities::new(),
                    Box::new(move |info| {
                        // Destroys the client from inside its own callback.
                        let dropped = owner.borrow_mut().take();
                        drop(dropped);
                        *sink.borrow_mut() = Some(info);
                    }),
                );
        }
        queue.run_until_idle();
        assert_eq!(first.borrow().clone(), Some(Some(pending_usage())));
        assert!(client.borrow().is_none());
    }

    #[test]
    fn check_availability_does_not_create_subscriber() {
        let queue = TaskQueue::default();
        let (broker, _state) = manifest_broker(&queue);
        let client = client_of(&queue, &broker);
        assert!(!client.has_subscriber_for_feature(mojom::OnDeviceFeature::kTest));

        let result = slot();
        let sink = result.clone();
        client.check_availability_for_feature(
            mojom::OnDeviceFeature::kTest,
            &Capabilities::new(),
            Box::new(move |info| *sink.borrow_mut() = Some(info)),
        );
        queue.run_until_idle();
        assert_eq!(result.borrow().clone(), Some(Some(pending_usage())));
        assert!(!client.has_subscriber_for_feature(mojom::OnDeviceFeature::kTest));
    }

    #[test]
    fn check_availability_reports_transient_error_detailed_reason() {
        let queue = TaskQueue::default();
        let (broker, state) = manifest_broker(&queue);
        let client = client_of(&queue, &broker);
        client.request_assets_for_feature(
            mojom::OnDeviceFeature::kTest,
            mojom::AssetRequestPriority::kUserBlocking,
        );
        queue.run_until_idle();
        assert_eq!(
            broker.get_solution_provider("test").eligibility(),
            OnDeviceModelEligibilityReason::Success
        );

        // Drop free space below the cache-build threshold, then trigger a fresh
        // evaluation by requesting another use case.
        state.free_disk_space.set(gib(8));
        client.request_assets_for("compose", mojom::AssetRequestPriority::kUserBlocking);
        queue.run_until_idle();
        assert_eq!(
            broker.get_solution_provider("test").eligibility(),
            OnDeviceModelEligibilityReason::InsufficientDiskSpaceForCaches
        );

        let result = slot();
        let sink = result.clone();
        client.check_availability_for_feature(
            mojom::OnDeviceFeature::kTest,
            &Capabilities::new(),
            Box::new(move |info| *sink.borrow_mut() = Some(info)),
        );
        queue.run_until_idle();
        assert_eq!(
            result.borrow().clone(),
            Some(Some(mojom::ModelUnavailableInfo {
                reason: mojom::ModelUnavailableReason::kTransientError,
                detailed_reason: Some(
                    mojom::ModelNotSupportedDetailedReason::kInsufficientDiskSpaceForCaches,
                ),
            }))
        );
    }

    #[test]
    fn check_availability_disabled_feature() {
        let queue = TaskQueue::default();
        let (remote, _receiver) = pipe::<dyn mojom::ModelBroker>(&queue);
        let mut features = FeatureList::default();
        features.set_enabled(&OPTIMIZATION_GUIDE_MODEL_EXECUTION, false);
        let client = ModelBrokerClient::new(remote, Weak::new(), session_env(&queue), features);
        let result = slot();
        let sink = result.clone();
        client.check_availability_for_feature(
            mojom::OnDeviceFeature::kTest,
            &Capabilities::new(),
            Box::new(move |info| *sink.borrow_mut() = Some(info)),
        );
        assert_eq!(
            result.borrow().clone(),
            Some(Some(mojom::ModelUnavailableInfo {
                reason: mojom::ModelUnavailableReason::kNotSupported,
                detailed_reason: Some(mojom::ModelNotSupportedDetailedReason::kFeatureNotEnabled),
            }))
        );
    }

    /// The `ModelSubscriber` that a test drives through its pipe.
    fn subscriber_with_remote(
        queue: &TaskQueue,
    ) -> (ModelSubscriber, Remote<dyn mojom::ModelSubscriber>) {
        subscriber_with_remote_env(queue, session_env(queue))
    }

    /// The same, with the sessions of `env`.
    fn subscriber_with_remote_env(
        queue: &TaskQueue,
        env: Rc<SessionEnv>,
    ) -> (ModelSubscriber, Remote<dyn mojom::ModelSubscriber>) {
        let (pending, receiver) = pipe::<dyn mojom::ModelSubscriber>(queue);
        let subscriber = ModelSubscriber::new(receiver, env);
        (subscriber, pending.bind())
    }

    /// The real sessions, as `SessionImpl` makes them, in an environment.
    fn real_session_env(queue: &TaskQueue) -> Rc<SessionEnv> {
        session_env_with(queue, Rc::new(SessionImplFactory))
    }

    #[test]
    fn wait_for_client_on_transient_error() {
        let queue = TaskQueue::default();
        let (subscriber, remote) = subscriber_with_remote(&queue);
        let default_wait = slot();
        let persistent_wait = slot();
        let sink = default_wait.clone();
        subscriber.wait_for_client(
            Box::new(move |client| *sink.borrow_mut() = Some(client.upgrade().is_some())),
            true,
        );
        let sink = persistent_wait.clone();
        subscriber.wait_for_client(
            Box::new(move |client| *sink.borrow_mut() = Some(client.upgrade().is_some())),
            false,
        );
        remote.call(|subscriber| {
            subscriber.capabilities_updated(Default::default());
        });
        remote.call(|subscriber| {
            subscriber.unavailable(mojom::ModelUnavailableInfo {
                reason: mojom::ModelUnavailableReason::kTransientError,
                detailed_reason: Some(
                    mojom::ModelNotSupportedDetailedReason::kInsufficientDiskSpaceForCaches,
                ),
            });
        });
        queue.run_until_idle();
        assert_eq!(
            subscriber.unavailable_info(),
            Some(mojom::ModelUnavailableInfo {
                reason: mojom::ModelUnavailableReason::kTransientError,
                detailed_reason: Some(
                    mojom::ModelNotSupportedDetailedReason::kInsufficientDiskSpaceForCaches,
                ),
            })
        );
        // The default wait fails on a transient error, with a null client.
        assert_eq!(*default_wait.borrow(), Some(false));
        // The persistent wait waits through it.
        assert_eq!(*persistent_wait.borrow(), None);

        remote.call(|subscriber| {
            subscriber.unavailable(mojom::ModelUnavailableInfo {
                reason: mojom::ModelUnavailableReason::kNotSupported,
                detailed_reason: Some(mojom::ModelNotSupportedDetailedReason::kGpuBlocked),
            });
        });
        queue.run_until_idle();
        assert_eq!(
            subscriber.unavailable_info(),
            Some(mojom::ModelUnavailableInfo {
                reason: mojom::ModelUnavailableReason::kNotSupported,
                detailed_reason: Some(mojom::ModelNotSupportedDetailedReason::kGpuBlocked),
            })
        );
        assert_eq!(*persistent_wait.borrow(), Some(false));
    }

    #[test]
    fn get_client_if_available_resolves_null_on_pending_assets() {
        let queue = TaskQueue::default();
        let (subscriber, remote) = subscriber_with_remote(&queue);
        let pending = slot();
        let sink = pending.clone();
        subscriber.get_client_if_available(Box::new(move |client| {
            *sink.borrow_mut() = Some(client.upgrade().is_some())
        }));
        assert_eq!(*pending.borrow(), None);
        remote.call(|subscriber| {
            subscriber.unavailable(mojom::ModelUnavailableInfo {
                reason: mojom::ModelUnavailableReason::kPendingAssets,
                detailed_reason: None,
            });
        });
        queue.run_until_idle();
        assert_eq!(*pending.borrow(), Some(false));

        // Calls while unavailable resolve immediately with a null client.
        let immediate = slot();
        let sink = immediate.clone();
        subscriber.get_client_if_available(Box::new(move |client| {
            *sink.borrow_mut() = Some(client.upgrade().is_some())
        }));
        assert_eq!(*immediate.borrow(), Some(false));
    }

    /// Makes a subscriber with one solution, and returns the pipe of that
    /// solution's receiver, which the test keeps alive.
    fn subscriber_with_solution(
        queue: &TaskQueue,
    ) -> (
        ModelSubscriber,
        Remote<dyn mojom::ModelSubscriber>,
        PendingReceiver<dyn mojom::ModelSolution>,
    ) {
        subscriber_with_solution_env(queue, session_env(queue))
    }

    /// The same, with the sessions of `env`.
    fn subscriber_with_solution_env(
        queue: &TaskQueue,
        env: Rc<SessionEnv>,
    ) -> (
        ModelSubscriber,
        Remote<dyn mojom::ModelSubscriber>,
        PendingReceiver<dyn mojom::ModelSolution>,
    ) {
        let (subscriber, remote) = subscriber_with_remote_env(queue, env);
        let (solution_remote, solution_receiver) = pipe::<dyn mojom::ModelSolution>(queue);
        remote.call(|subscriber| {
            subscriber.capabilities_updated(Default::default());
        });
        remote.call(move |subscriber| {
            subscriber.available(test_solution_config(), solution_remote);
        });
        queue.run_until_idle();
        (subscriber, remote, solution_receiver)
    }

    /// Sends `Available` with a new solution, and keeps its receiver.
    fn send_available(
        queue: &TaskQueue,
        remote: &Remote<dyn mojom::ModelSubscriber>,
    ) -> PendingReceiver<dyn mojom::ModelSolution> {
        let (solution_remote, solution_receiver) = pipe::<dyn mojom::ModelSolution>(queue);
        remote.call(move |subscriber| {
            subscriber.available(test_solution_config(), solution_remote);
        });
        queue.run_until_idle();
        solution_receiver
    }

    fn create_session(subscriber: &ModelSubscriber) -> Box<dyn OnDeviceSession> {
        let client = subscriber.client().expect("a client");
        client
            .create_session(SessionConfigParams::default(), Weak::new())
            .expect("a session")
    }

    #[test]
    fn available_replaces_client_while_sessions_drain() {
        let queue = TaskQueue::default();
        let (subscriber, remote, _receiver_1) = subscriber_with_solution(&queue);
        let weak_client_1 = Rc::downgrade(&subscriber.client().expect("a client"));
        let session_1 = create_session(&subscriber);

        // Replacing the subscriber client routes new requests to client 2, and
        // keeps client 1 alive for the draining session.
        let _receiver_2 = send_available(&queue, &remote);
        let client_2 = subscriber.client().expect("a client");
        assert!(!std::ptr::eq(Rc::as_ptr(&client_2), weak_client_1.as_ptr()));
        assert!(weak_client_1.upgrade().is_some());

        let cloned_session_1 = session_1.clone_session();
        // Dropping one session leaves client 1 alive for the clone.
        drop(session_1);
        assert!(weak_client_1.upgrade().is_some());
        // Closing the last draining session drops the final lease on client 1.
        drop(cloned_session_1);
        assert!(weak_client_1.upgrade().is_none());
    }

    #[test]
    fn draining_client_disconnect_invalidates_sessions() {
        let queue = TaskQueue::default();
        let (subscriber, remote, receiver_1) =
            subscriber_with_solution_env(&queue, real_session_env(&queue));
        let weak_client_1 = Rc::downgrade(&subscriber.client().expect("a client"));
        let session_1 = create_session(&subscriber);
        let _receiver_2 = send_available(&queue, &remote);
        assert!(weak_client_1.upgrade().is_some());

        // Disconnecting the draining solution pipe destroys the draining client even
        // while its session remains open, failing execution immediately.
        drop(receiver_1);
        queue.run_until_idle();
        assert!(weak_client_1.upgrade().is_none());
        assert!(subscriber.client().is_some());

        let request = ExampleRequest {
            string_value: "after_disconnect".to_string(),
            ..Default::default()
        };
        let response = ResponseHolder::default();
        session_1.execute_model(&request, response.callback());
        assert_eq!(response.final_status(), Some(false));
    }

    #[test]
    fn active_disconnect_keeps_waiters_pending_until_available() {
        let queue = TaskQueue::default();
        let (subscriber, remote, receiver_1) = subscriber_with_solution(&queue);
        let weak_client_1 = Rc::downgrade(&subscriber.client().expect("a client"));

        // Disconnecting the active solution resets the client without marking the
        // subscriber unavailable, so new callers stay pending until the next
        // `Available()`.
        drop(receiver_1);
        queue.run_until_idle();
        assert!(weak_client_1.upgrade().is_none());
        assert!(subscriber.client().is_none());

        let wait = slot();
        let session = slot();
        let sink = wait.clone();
        subscriber.wait_for_client(
            Box::new(move |client| *sink.borrow_mut() = Some(client)),
            true,
        );
        let sink = session.clone();
        subscriber.create_session(
            SessionConfigParams::default(),
            Box::new(move |s| *sink.borrow_mut() = Some(s)),
            Weak::new(),
        );
        queue.run_until_idle();
        assert!(wait.borrow().is_none());
        assert!(session.borrow().is_none());

        let _receiver_2 = send_available(&queue, &remote);
        assert!(wait.borrow().is_some());
        let waited = wait.borrow_mut().take().expect("a waiter result");
        let current = subscriber.client().expect("a client");
        assert!(std::ptr::eq(Rc::as_ptr(&current), waited.as_ptr()));
        let created = session.borrow_mut().take().expect("a session result");
        assert!(created.is_some());
    }

    #[test]
    fn unavailable_destroys_draining_clients_and_disconnects_sessions() {
        let queue = TaskQueue::default();
        let (subscriber, remote, _receiver_1) =
            subscriber_with_solution_env(&queue, real_session_env(&queue));
        let weak_client_1 = Rc::downgrade(&subscriber.client().expect("a client"));
        let session_1 = create_session(&subscriber);
        let _receiver_2 = send_available(&queue, &remote);
        assert!(weak_client_1.upgrade().is_some());

        // Unavailable destroys the draining clients alongside the active client,
        // and fails execution on their open sessions immediately.
        remote.call(|subscriber| {
            subscriber.unavailable(not_supported_info());
        });
        queue.run_until_idle();
        assert!(weak_client_1.upgrade().is_none());
        assert!(subscriber.client().is_none());

        let request = ExampleRequest {
            string_value: "after_unavailable".to_string(),
            ..Default::default()
        };
        let response = ResponseHolder::default();
        session_1.execute_model(&request, response.callback());
        assert_eq!(response.final_status(), Some(false));
    }

    fn not_supported_info() -> mojom::ModelUnavailableInfo {
        not_supported()
    }

    #[test]
    fn subscriber_destruction_while_leases_held_is_safe() {
        let queue = TaskQueue::default();
        let (subscriber, remote, _receiver_1) = subscriber_with_solution(&queue);
        let weak_client_1 = Rc::downgrade(&subscriber.client().expect("a client"));
        let session_1 = create_session(&subscriber);
        let _receiver_2 = send_available(&queue, &remote);
        let weak_client_2 = Rc::downgrade(&subscriber.client().expect("a client"));
        let session_2 = create_session(&subscriber);
        assert!(weak_client_1.upgrade().is_some());
        assert!(weak_client_2.upgrade().is_some());

        // Destroying the subscriber while draining and active sessions hold
        // leases invalidates the client weak pointers.
        drop(subscriber);
        assert!(weak_client_1.upgrade().is_none());
        assert!(weak_client_2.upgrade().is_none());

        // Clones of the sessions and their destruction are safe.
        let cloned_session_1 = session_1.clone_session();
        let cloned_session_2 = session_2.clone_session();
        drop(cloned_session_1);
        drop(cloned_session_2);
        drop(session_1);
        drop(session_2);
    }

    /// A usage tracker that keeps nothing.
    struct NoUsage;

    impl UsageTracker for NoUsage {
        fn raise_priority(&self, _use_case_name: &str, _priority: UsagePriority) {}

        fn get_priority(&self, _use_case_name: &str) -> UsagePriority {
            UsagePriority::Evictable
        }
    }

    /// A `ModelBrokerImpl` whose init has finished, so that its calls run at
    /// once. Bad messages are recorded in `bad_messages`.
    fn immediate_broker(
        queue: &TaskQueue,
        bad_messages: Rc<RefCell<Vec<String>>>,
    ) -> ModelBrokerImpl {
        ModelBrokerImpl::new(
            Rc::new(NoUsage),
            Rc::new(|task: TaskCallback| task(&Capabilities::new())),
            Rc::new(|_: &str, _| {}),
            None,
            Rc::new(move |message: &str| bad_messages.borrow_mut().push(message.to_string())),
            session_env(queue),
        )
    }

    /// A client that is connected to `broker` through a pipe.
    fn client_of(queue: &TaskQueue, broker: &ModelBrokerImpl) -> ModelBrokerClient {
        let (remote, receiver) = pipe::<dyn mojom::ModelBroker>(queue);
        broker.bind_broker(receiver);
        ModelBrokerClient::new(remote, Weak::new(), session_env(queue), enabled_features())
    }

    /// The result of a session request: whether a session was created.
    fn session_request_result(
        queue: &TaskQueue,
        request: impl FnOnce(CreateSessionCallback),
    ) -> Option<bool> {
        let result = slot();
        let sink = result.clone();
        request(Box::new(move |session| {
            *sink.borrow_mut() = Some(session.is_some())
        }));
        queue.run_until_idle();
        let value = *result.borrow();
        value
    }

    #[test]
    fn check_availability_rejects_unknown_use_case() {
        let queue = TaskQueue::default();
        let bad_messages = Rc::new(RefCell::new(Vec::new()));
        let broker = immediate_broker(&queue, bad_messages.clone());
        let (pending, receiver) = pipe::<dyn mojom::ModelBroker>(&queue);
        broker.bind_broker(receiver);
        let raw_remote = pending.bind();
        raw_remote.call(|model_broker| {
            model_broker.check_availability(
                "unknown_use_case".to_string(),
                Default::default(),
                Box::new(|_| {}),
            );
        });
        queue.run_until_idle();
        assert_eq!(*bad_messages.borrow(), ["Unsupported use case".to_string()]);
    }

    #[test]
    fn check_availability_tool_use_matches_model_client() {
        let queue = TaskQueue::default();
        let broker = immediate_broker(&queue, Rc::default());
        let client = client_of(&queue, &broker);
        broker
            .get_solution_provider("test")
            .update(Ok(Box::new(FakeBrokerSolution::new(SolutionId::default()))));
        let mut capabilities = Capabilities::new();
        capabilities.insert(CapabilityFlags::ToolUse);
        let result = slot();
        let sink = result.clone();
        client.check_availability_for_feature(
            mojom::OnDeviceFeature::kTest,
            &capabilities,
            Box::new(move |info| *sink.borrow_mut() = Some(info.is_none())),
        );
        queue.run_until_idle();
        // Tool use is not checked against the solution, as in the model client.
        assert_eq!(*result.borrow(), Some(true));
    }

    #[test]
    fn broker_destruction_with_queued_check_availability() {
        let queue = TaskQueue::default();
        // The init of the broker does not finish, so its calls wait in `queued`.
        let queued: Rc<RefCell<Vec<TaskCallback>>> = Rc::default();
        let sink = queued.clone();
        let broker = ModelBrokerImpl::new(
            Rc::new(NoUsage),
            Rc::new(move |task: TaskCallback| sink.borrow_mut().push(task)),
            Rc::new(|_: &str, _| {}),
            None,
            Rc::new(|_: &str| {}),
            session_env(&queue),
        );
        let (pending, receiver) = pipe::<dyn mojom::ModelBroker>(&queue);
        broker.bind_broker(receiver);
        let raw_remote = pending.bind();
        let result = slot();
        let sink = result.clone();
        raw_remote.call(move |model_broker| {
            model_broker.check_availability(
                "test".to_string(),
                Default::default(),
                Box::new(move |info| *sink.borrow_mut() = Some(info)),
            );
        });
        queue.run_until_idle();
        assert!(result.borrow().is_none());
        assert_eq!(queued.borrow().len(), 1);

        drop(broker);
        queue.run_until_idle();
        assert!(!raw_remote.is_connected());
        assert!(result.borrow().is_none());
    }

    #[test]
    fn get_config_nullopt_when_not_set() {
        let queue = TaskQueue::default();
        let broker = immediate_broker(&queue, Rc::default());
        let client = client_of(&queue, &broker);
        let result = slot();
        let sink = result.clone();
        client.get_config(
            mojom::OnDeviceFeature::kTest,
            Box::new(move |config| *sink.borrow_mut() = Some(config.is_none())),
        );
        queue.run_until_idle();
        assert_eq!(*result.borrow(), Some(true));
    }

    /// Sometimes a feature is not supported for a base model: a session request
    /// then resolves as unavailable.
    #[test]
    fn unavailable_adaptation_rejects_session() {
        let queue = TaskQueue::default();
        let broker = immediate_broker(&queue, Rc::default());
        let client = client_of(&queue, &broker);
        broker.get_solution_provider("test").update(Err(
            OnDeviceModelEligibilityReason::ModelAdaptationNotAvailable,
        ));
        let created = session_request_result(&queue, |callback| {
            client.create_session_for_feature(
                mojom::OnDeviceFeature::kTest,
                &SessionConfigParams::default(),
                callback,
            );
        });
        assert_eq!(created, Some(false));
    }

    #[test]
    fn pending_client() {
        let queue = TaskQueue::default();
        let broker = immediate_broker(&queue, Rc::default());
        let client = client_of(&queue, &broker);
        let provider = broker.get_solution_provider("test");
        // The assets of the solution are still pending.
        let pending_solution = FakeBrokerSolution::new(SolutionId::default());
        let pending_state = pending_solution.0.clone();
        pending_state.valid.set(false);
        provider.update(Ok(Box::new(pending_solution)));

        assert!(!client.has_subscriber_for_feature(mojom::OnDeviceFeature::kTest));
        let result = slot();
        let sink = result.clone();
        client.create_session_for_feature(
            mojom::OnDeviceFeature::kTest,
            &SessionConfigParams::default(),
            Box::new(move |session| *sink.borrow_mut() = Some(session.is_some())),
        );
        queue.run_until_idle();
        assert_eq!(*result.borrow(), None);
        assert!(client.has_subscriber_for_feature(mojom::OnDeviceFeature::kTest));
        assert_eq!(
            client
                .get_subscriber_for_feature(mojom::OnDeviceFeature::kTest)
                .unavailable_reason(),
            Some(mojom::ModelUnavailableReason::kPendingAssets)
        );

        // The assets are ready: the solution becomes valid as a new one.
        provider.update(Ok(Box::new(FakeBrokerSolution::new(
            broker.generate_solution_id(),
        ))));
        queue.run_until_idle();
        assert_eq!(*result.borrow(), Some(true));
    }

    /// Verify that CreateSession works when all the assets are provided.
    #[test]
    fn ready_with_setup_client() {
        let queue = TaskQueue::default();
        let broker = immediate_broker(&queue, Rc::default());
        let client = client_of(&queue, &broker);
        broker
            .get_solution_provider("test")
            .update(Ok(Box::new(FakeBrokerSolution::new(SolutionId::default()))));
        let created = session_request_result(&queue, |callback| {
            client.create_session_for_feature(
                mojom::OnDeviceFeature::kTest,
                &SessionConfigParams::default(),
                callback,
            );
        });
        assert_eq!(created, Some(true));
    }

    /// Verify that CreateSession works when all the assets are provided, using
    /// the use case name of the feature.
    #[test]
    fn ready_with_use_case_client() {
        let queue = TaskQueue::default();
        let broker = immediate_broker(&queue, Rc::default());
        let client = client_of(&queue, &broker);
        broker
            .get_solution_provider("test")
            .update(Ok(Box::new(FakeBrokerSolution::new(SolutionId::default()))));
        let created = session_request_result(&queue, |callback| {
            client.create_session("test", &SessionConfigParams::default(), callback);
        });
        assert_eq!(created, Some(true));
    }
}

#[cfg(test)]
mod unavailable_tests {
    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::pipe;

    use super::*;
    use crate::test_support::{
        session_env_with, ExampleRequest, ResponseHolder, SessionImplFactory,
    };

    /// Sending `Unavailable` must immediately sever existing sessions and
    /// invalidate the client weak pointers. The session that was created before
    /// then fails `ExecuteModel()`.
    #[test]
    fn unavailable_disconnects_open_sessions_immediately() {
        let queue = TaskQueue::default();
        let (pending, receiver) = pipe::<dyn mojom::ModelSubscriber>(&queue);
        let env = session_env_with(&queue, Rc::new(SessionImplFactory));
        let subscriber = ModelSubscriber::new(receiver, env);
        let remote = pending.bind();
        let (solution_remote, _solution_receiver) = pipe::<dyn mojom::ModelSolution>(&queue);
        remote.call(|subscriber| {
            subscriber.capabilities_updated(Default::default());
        });
        remote.call(move |subscriber| {
            subscriber.available(crate::test_support::test_solution_config(), solution_remote);
        });
        queue.run_until_idle();

        let weak_client = Rc::downgrade(&subscriber.client().expect("a client"));
        let session = subscriber
            .client()
            .expect("a client")
            .create_session(SessionConfigParams::default(), Weak::new())
            .expect("a session");

        remote.call(|subscriber| {
            subscriber.unavailable(mojom::ModelUnavailableInfo {
                reason: mojom::ModelUnavailableReason::kNotSupported,
                detailed_reason: None,
            });
        });
        queue.run_until_idle();
        assert!(weak_client.upgrade().is_none());
        assert!(subscriber.client().is_none());

        let request = ExampleRequest {
            string_value: "after_unavailable".to_string(),
            ..Default::default()
        };
        let response = ResponseHolder::default();
        session.execute_model(&request, response.callback());
        assert_eq!(response.final_status(), Some(false));
    }
}
