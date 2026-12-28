// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/model_broker_impl.{h,cc}`.
//!
//! [`ModelBrokerImpl`] serves the solutions that are fed to it to the
//! subscribers. [`SolutionProvider`] keeps one use case up to date: the current
//! solution, the solutions that drain while sessions use them, and the
//! subscribers.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{pipe, PendingReceiver, PendingRemote, ReceiverSet, Remote};
use chromium_mojom::components::optimization_guide::public::mojom::model_broker as mojom;
use chromium_mojom::components::optimization_guide::public::mojom::model_broker::ModelSubscriber as _;
use chromium_mojom::components::optimization_guide::public::mojom::model_broker_debug::BrokerUseCaseInfo;
use chromium_mojom::mojo::public::mojom::base::proto_wrapper::ProtoWrapper;
use chromium_mojom::services::on_device_model::public::mojom::download_observer::DownloadObserver;
use chromium_proto::components::optimization_guide::proto::common_types::Any as ProtoAny;
use chromium_proto::wire::Message;
use components_optimization_guide_s2::on_device_features::get_feature_for_use_case;
use components_optimization_guide_s2::on_device_features::to_use_case_name;
use components_optimization_guide_s3::on_device_capability::{
    availability_from_eligibility_reason, not_supported_detailed_reason_from_eligibility_reason,
    AddDownloadProgressObserverCallback, OnDeviceModelEligibilityReason,
};
use components_optimization_guide_s4::broker_init::TaskCallback;
use services_webnn_s1::on_device_model_capabilities::{Capabilities, CapabilityFlags};

use crate::model_broker_client::{
    capabilities_from_mojom, CheckAvailabilityCallback, GetConfigCallback, ModelSubscriberImpl,
    SessionEnv,
};

/// `UsageTracker::Priority`, from `components_omnibox_s2::usage_tracker`. Its
/// values are in the order of the C++ enum, which the comparisons depend on.
pub use components_omnibox_s2::usage_tracker::Priority as UsagePriority;

/// The part of `UsageTracker` that the broker calls. The tracker itself keeps
/// the use cases and their priorities. `components_omnibox_s2::usage_tracker::UsageTracker`
/// implements it.
pub trait UsageTracker {
    /// `RaisePriority()`.
    fn raise_priority(&self, use_case_name: &str, priority: UsagePriority);
    /// `GetPriority()`.
    fn get_priority(&self, use_case_name: &str) -> UsagePriority;
}

impl UsageTracker for components_omnibox_s2::usage_tracker::UsageTracker<'_> {
    fn raise_priority(&self, use_case_name: &str, priority: UsagePriority) {
        components_omnibox_s2::usage_tracker::UsageTracker::raise_priority(
            self,
            use_case_name,
            priority,
        );
    }

    fn get_priority(&self, use_case_name: &str) -> UsagePriority {
        components_omnibox_s2::usage_tracker::UsageTracker::get_priority(self, use_case_name)
    }
}

/// `EnsureInitCallback`: calls the task once some init has been completed.
pub type EnsureInitCallback = Rc<dyn Fn(TaskCallback)>;

/// `RefreshCallback`: refreshes the cached availability state if it is stale,
/// and runs the closure once it is updated.
pub type RefreshCallback = Rc<dyn Fn(Box<dyn FnOnce()>)>;

/// `mojo::ReportBadMessageCallback`: reports a message that the broker cannot
/// accept. The caller decides what that does to the connection.
pub type ReportBadMessageCallback = Rc<dyn Fn(&str)>;

/// `ModelBrokerImpl::Solution::Id`: a non-null id is unique to a solution, and
/// the default id (0) is the null id.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SolutionId(u64);

impl SolutionId {
    /// The value of the id.
    pub fn value(self) -> u64 {
        self.0
    }
}

/// `ModelBrokerImpl::Solution::Id::Generator`. It hands out ids from 1 on.
#[derive(Debug)]
pub struct SolutionIdGenerator {
    next: Cell<u64>,
}

impl Default for SolutionIdGenerator {
    fn default() -> Self {
        Self { next: Cell::new(1) }
    }
}

impl SolutionIdGenerator {
    /// `GenerateNextId()`.
    pub fn generate_next_id(&self) -> SolutionId {
        let id = self.next.get();
        self.next.set(id + 1);
        SolutionId(id)
    }
}

/// `ModelBrokerImpl::Solution`: a set of compatible dependencies that
/// implement an on-device feature. The mojo interface is `ModelSolution`.
pub trait Solution:
    chromium_mojom::components::optimization_guide::public::mojom::model_broker::ModelSolution
{
    /// The identity of the solution. Redundant updates with the same identity
    /// do not replace a valid current solution.
    fn id(&self) -> SolutionId;

    /// Whether all of the dependencies are still available.
    fn is_valid(&self) -> bool;

    /// Creates the config that describes this solution.
    fn make_config(&self) -> mojom::ModelSolutionConfig;

    /// The model capabilities that this solution supports.
    fn get_capabilities(&self) -> Capabilities;
}

/// `ModelBrokerImpl::MaybeSolution`.
pub type MaybeSolution = Result<Box<dyn Solution>, OnDeviceModelEligibilityReason>;

/// `ModelBrokerImpl::SolutionProvider::SolutionEntry`. The receivers come first,
/// so that they are closed before the solution is dropped.
struct SolutionEntry {
    receivers: ReceiverSet<dyn chromium_mojom::components::optimization_guide::public::mojom::model_broker::ModelSolution>,
    solution: Rc<dyn Solution>,
}

impl SolutionEntry {
    fn new(solution: Box<dyn Solution>, on_disconnect: impl Fn() + 'static) -> Rc<Self> {
        let receivers = ReceiverSet::default();
        receivers.set_disconnect_handler(move |_| on_disconnect());
        Rc::new(Self {
            receivers,
            solution: Rc::from(solution),
        })
    }
}

/// The subscribers that a provider sends its updates to, which are remote
/// pipes. Calls are posted to the queue, so no subscriber runs while the set
/// is borrowed.
#[derive(Default)]
struct RemoteSubscribers {
    remotes: RefCell<BTreeMap<u64, Remote<dyn mojom::ModelSubscriber>>>,
    next_id: Cell<u64>,
}

/// Where an update of a provider goes: a pipe, or the local subscriber that is
/// updated synchronously.
enum SubscriberTarget<'a> {
    Remote(&'a Remote<dyn mojom::ModelSubscriber>),
    Local(&'a ModelSubscriberImpl),
}

impl SubscriberTarget<'_> {
    fn unavailable(&self, info: mojom::ModelUnavailableInfo) {
        match self {
            SubscriberTarget::Remote(remote) => remote.call(move |subscriber| {
                subscriber.unavailable(info);
            }),
            SubscriberTarget::Local(local) => local.unavailable(info),
        }
    }

    fn available(
        &self,
        config: mojom::ModelSolutionConfig,
        solution: PendingRemote<dyn mojom::ModelSolution>,
    ) {
        match self {
            SubscriberTarget::Remote(remote) => remote.call(move |subscriber| {
                subscriber.available(config, solution);
            }),
            SubscriberTarget::Local(local) => local.available(config, solution),
        }
    }

    fn capabilities_updated(&self, capabilities: Capabilities) {
        let mojom_capabilities = crate::model_broker_client::capabilities_to_mojom(&capabilities);
        match self {
            SubscriberTarget::Remote(remote) => remote.call(move |subscriber| {
                subscriber.capabilities_updated(mojom_capabilities);
            }),
            SubscriberTarget::Local(local) => local.capabilities_updated(mojom_capabilities),
        }
    }
}

/// `UsageTracker::Priority` for an asset request. The priority of the request
/// does not change what the tracker keeps for use cases of other kinds.
fn to_usage_priority(priority: mojom::AssetRequestPriority) -> UsagePriority {
    match priority {
        mojom::AssetRequestPriority::kBestEffort => UsagePriority::BestEffort,
        mojom::AssetRequestPriority::kUserBlocking => UsagePriority::UserBlocking,
    }
}

/// `ModelBrokerImpl::SolutionProvider`: keeps the subscribers updated with the
/// current solution of a use case.
pub struct SolutionProvider {
    weak_self: Weak<SolutionProvider>,
    use_case: String,
    env: Rc<SessionEnv>,
    subscribers: Rc<RemoteSubscribers>,
    local_subscriber: ModelSubscriberImpl,
    current: RefCell<Result<Rc<SolutionEntry>, OnDeviceModelEligibilityReason>>,
    draining_solutions: RefCell<Vec<Rc<SolutionEntry>>>,
}

impl SolutionProvider {
    /// Constructs a provider for `use_case`. Its pipes run on the queue of
    /// `env`, and its clients get the session environment `env`.
    pub fn new(use_case: &str, env: Rc<SessionEnv>) -> Rc<Self> {
        let local_subscriber = ModelSubscriberImpl::new();
        local_subscriber.set_env(env.clone());
        Rc::new_cyclic(|weak| SolutionProvider {
            weak_self: weak.clone(),
            use_case: use_case.to_string(),
            env,
            subscribers: Rc::new(RemoteSubscribers::default()),
            local_subscriber,
            current: RefCell::new(Err(OnDeviceModelEligibilityReason::Unknown)),
            draining_solutions: RefCell::new(Vec::new()),
        })
    }

    /// `AddSubscriber()`: adds a remote subscriber, and sends it the current
    /// state.
    pub fn add_subscriber(
        &self,
        pending: PendingRemote<dyn mojom::ModelSubscriber>,
        capabilities: &Capabilities,
    ) {
        let remote = pending.bind();
        let id = self.subscribers.next_id.get();
        self.subscribers.next_id.set(id + 1);
        // Disconnects remove the subscriber from the set, as `RemoteSet` does.
        let subscribers = Rc::downgrade(&self.subscribers);
        remote.set_disconnect_handler(move || {
            if let Some(subscribers) = subscribers.upgrade() {
                let removed = subscribers.remotes.borrow_mut().remove(&id);
                drop(removed);
            }
        });
        self.subscribers.remotes.borrow_mut().insert(id, remote);
        let remotes = self.subscribers.remotes.borrow();
        if let Some(remote) = remotes.get(&id) {
            // `UpdatePossibleCapabilities()`, then `UpdateSubscriber()`.
            let target = SubscriberTarget::Remote(remote);
            target.capabilities_updated(capabilities.clone());
            self.update_subscriber(&target);
        }
    }

    /// `Update()`: replaces the current solution, and drains the previous one
    /// while it has receivers.
    pub fn update(&self, solution: MaybeSolution) {
        self.prune_draining_solutions();
        if self.is_redundant(&solution) {
            return;
        }
        match solution {
            Ok(solution) => {
                let previous = {
                    let weak = self.weak_self.clone();
                    let entry = SolutionEntry::new(solution, move || {
                        if let Some(provider) = weak.upgrade() {
                            provider.prune_draining_solutions();
                        }
                    });
                    self.current.replace(Ok(entry))
                };
                if let Ok(previous) = previous {
                    self.draining_solutions.borrow_mut().push(previous);
                }
            }
            Err(reason) => {
                let drained = std::mem::take(&mut *self.draining_solutions.borrow_mut());
                let previous = self.current.replace(Err(reason));
                drop(drained);
                drop(previous);
            }
        }
        self.prune_draining_solutions();
        self.update_subscribers();
    }

    /// `eligibility()`.
    pub fn eligibility(&self) -> OnDeviceModelEligibilityReason {
        match &*self.current.borrow() {
            Ok(_) => OnDeviceModelEligibilityReason::Success,
            Err(reason) => *reason,
        }
    }

    /// `HasValidSolution()`.
    pub fn has_valid_solution(&self) -> bool {
        match &*self.current.borrow() {
            Ok(entry) => entry.solution.is_valid(),
            Err(_) => false,
        }
    }

    /// `EvaluateAvailability()`: whether the current solution has the required
    /// capabilities.
    pub fn evaluate_availability(
        &self,
        required_capabilities: &Capabilities,
    ) -> OnDeviceModelEligibilityReason {
        let current = self.current.borrow().clone();
        match current {
            Err(reason) => reason,
            Ok(entry) => {
                if !entry.solution.is_valid() {
                    OnDeviceModelEligibilityReason::ModelToBeInstalled
                } else if !entry
                    .solution
                    .get_capabilities()
                    .is_superset(required_capabilities)
                {
                    OnDeviceModelEligibilityReason::ModelAdaptationNotAvailable
                } else {
                    OnDeviceModelEligibilityReason::Success
                }
            }
        }
    }

    /// `local_subscriber()`: the subscriber that is updated synchronously.
    pub fn local_subscriber(&self) -> &ModelSubscriberImpl {
        &self.local_subscriber
    }

    /// `IsRedundant()`.
    fn is_redundant(&self, solution: &MaybeSolution) -> bool {
        let current = self.current.borrow();
        match solution {
            Err(reason) => match &*current {
                Err(current_reason) => reason == current_reason,
                Ok(_) => false,
            },
            Ok(solution) => match &*current {
                Ok(entry) => entry.solution.is_valid() && entry.solution.id() == solution.id(),
                Err(_) => false,
            },
        }
    }

    /// `PruneDrainingSolutions()`: drops the drained solutions, which have no
    /// receivers or are no longer valid.
    fn prune_draining_solutions(&self) {
        let removed = {
            let mut draining = self.draining_solutions.borrow_mut();
            let mut kept = Vec::new();
            let mut removed = Vec::new();
            for entry in draining.drain(..) {
                if entry.receivers.is_empty() || !entry.solution.is_valid() {
                    removed.push(entry);
                } else {
                    kept.push(entry);
                }
            }
            *draining = kept;
            removed
        };
        drop(removed);
    }

    /// `UpdateSubscribers()`.
    fn update_subscribers(&self) {
        {
            let remotes = self.subscribers.remotes.borrow();
            for remote in remotes.values() {
                self.update_subscriber(&SubscriberTarget::Remote(remote));
            }
        }
        self.update_subscriber(&SubscriberTarget::Local(&self.local_subscriber));
    }

    /// `UpdateSubscriber()`: sends the current state to one subscriber.
    ///
    /// # Panics
    ///
    /// Panics if the eligibility reason of the current state has no
    /// availability value.
    fn update_subscriber(&self, subscriber: &SubscriberTarget<'_>) {
        let current = self.current.borrow().clone();
        match current {
            Err(reason) => {
                let Some(reason_value) = availability_from_eligibility_reason(reason) else {
                    panic!("no availability for the eligibility reason");
                };
                subscriber.unavailable(mojom::ModelUnavailableInfo {
                    reason: reason_value,
                    detailed_reason: not_supported_detailed_reason_from_eligibility_reason(reason),
                });
            }
            Ok(entry) => {
                if !entry.solution.is_valid() {
                    subscriber.unavailable(mojom::ModelUnavailableInfo {
                        reason: mojom::ModelUnavailableReason::kPendingAssets,
                        detailed_reason: None,
                    });
                    return;
                }
                let config = entry.solution.make_config();
                let (pending_remote, pending_receiver) =
                    pipe::<dyn mojom::ModelSolution>(&self.env.task_queue);
                let target: Rc<dyn mojom::ModelSolution> = entry.solution.clone();
                entry.receivers.add(target, pending_receiver);
                subscriber.available(config, pending_remote);
            }
        }
    }

    /// Not used by the broker. The name of the use case, for logging.
    pub fn use_case(&self) -> &str {
        &self.use_case
    }
}

/// `ModelBrokerImpl`: serves the solutions that are fed to it.
pub struct ModelBrokerImpl {
    state: Rc<BrokerState>,
}

/// The state of [`ModelBrokerImpl`]. The receivers are closed before the
/// pending availability callbacks are dropped, as the C++ member order does.
struct BrokerState {
    receivers: ReceiverSet<dyn mojom::ModelBroker>,
    usage_tracker: Rc<dyn UsageTracker>,
    ensure_init_callback: EnsureInitCallback,
    add_download_progress_observer_callback: AddDownloadProgressObserverCallback,
    refresh_callback: Option<RefreshCallback>,
    report_bad_message: ReportBadMessageCallback,
    env: Rc<SessionEnv>,
    feature_configs: RefCell<BTreeMap<mojom::OnDeviceFeature, ProtoAny>>,
    solution_providers: RefCell<BTreeMap<String, Rc<SolutionProvider>>>,
    solution_id_generator: SolutionIdGenerator,
    next_availability_request_id: Cell<u64>,
    pending_availability_callbacks: RefCell<BTreeMap<u64, CheckAvailabilityCallback>>,
}

/// The mojo implementation of the broker. It holds the state only weakly, so
/// that the receivers, which the state owns, do not keep it alive.
struct BrokerEndpoint(Weak<BrokerState>);

impl chromium_mojom::components::optimization_guide::public::mojom::model_broker::ModelBroker
    for BrokerEndpoint
{
    fn subscribe(
        &self,
        options: mojom::ModelSubscriptionOptions,
        subscriber: PendingRemote<dyn mojom::ModelSubscriber>,
    ) {
        if let Some(state) = self.0.upgrade() {
            state.subscribe(options, subscriber);
        }
    }

    fn get_config(&self, feature: mojom::OnDeviceFeature, callback: GetConfigCallback) {
        if let Some(state) = self.0.upgrade() {
            state.get_config(feature, callback);
        }
    }

    fn check_availability(
        &self,
        use_case: String,
        capabilities: chromium_mojom::services::on_device_model::public::mojom::on_device_model::Capabilities,
        callback: CheckAvailabilityCallback,
    ) {
        if let Some(state) = self.0.upgrade() {
            state.check_availability(use_case, capabilities_from_mojom(&capabilities), callback);
        }
    }

    fn add_model_download_progress_observer(
        &self,
        use_case: String,
        observer: PendingRemote<dyn DownloadObserver>,
    ) {
        if let Some(state) = self.0.upgrade() {
            state.add_model_download_progress_observer(use_case, observer);
        }
    }

    fn request_assets_for(&self, use_case: String, priority: mojom::AssetRequestPriority) {
        if let Some(state) = self.0.upgrade() {
            state.request_assets_for(use_case, priority);
        }
    }
}

impl ModelBrokerImpl {
    /// Constructs the broker. `refresh_callback` may be `None`, in which case
    /// nothing is refreshed.
    pub fn new(
        usage_tracker: Rc<dyn UsageTracker>,
        ensure_init_callback: EnsureInitCallback,
        add_download_progress_observer_callback: AddDownloadProgressObserverCallback,
        refresh_callback: Option<RefreshCallback>,
        report_bad_message: ReportBadMessageCallback,
        env: Rc<SessionEnv>,
    ) -> Self {
        let state = Rc::new(BrokerState {
            receivers: ReceiverSet::default(),
            usage_tracker,
            ensure_init_callback,
            add_download_progress_observer_callback,
            refresh_callback,
            report_bad_message,
            env: env.clone(),
            feature_configs: RefCell::new(BTreeMap::new()),
            solution_providers: RefCell::new(BTreeMap::new()),
            solution_id_generator: SolutionIdGenerator::default(),
            next_availability_request_id: Cell::new(0),
            pending_availability_callbacks: RefCell::new(BTreeMap::new()),
        });
        Self { state }
    }

    /// `BindBroker()`: serves the calls that come to `receiver`.
    pub fn bind_broker(&self, receiver: PendingReceiver<dyn mojom::ModelBroker>) {
        let endpoint: Rc<dyn mojom::ModelBroker> =
            Rc::new(BrokerEndpoint(Rc::downgrade(&self.state)));
        self.state.receivers.add(endpoint, receiver);
    }

    /// `GetSolutionProvider()`: gets or creates the provider of `use_case`.
    pub fn get_solution_provider(&self, use_case: &str) -> Rc<SolutionProvider> {
        self.state.get_solution_provider(use_case)
    }

    /// `GetSolutionProvider(feature)`.
    pub fn get_solution_provider_for_feature(
        &self,
        feature: mojom::OnDeviceFeature,
    ) -> Rc<SolutionProvider> {
        self.state.get_solution_provider(to_use_case_name(feature))
    }

    /// `GenerateSolutionId()`.
    pub fn generate_solution_id(&self) -> SolutionId {
        self.state.solution_id_generator.generate_next_id()
    }

    /// `SetFeatureConfigs()`: sets the feature configs of the current manifest.
    pub fn set_feature_configs(&self, feature_configs: BTreeMap<mojom::OnDeviceFeature, ProtoAny>) {
        *self.state.feature_configs.borrow_mut() = feature_configs;
    }

    /// `GetBrokerUseCaseInfo()`.
    pub fn get_broker_use_case_info(&self) -> Vec<BrokerUseCaseInfo> {
        let providers: Vec<(String, Rc<SolutionProvider>)> = self
            .state
            .solution_providers
            .borrow()
            .iter()
            .map(|(name, provider)| (name.clone(), provider.clone()))
            .collect();
        providers
            .into_iter()
            .map(|(name, provider)| BrokerUseCaseInfo {
                assets_requested: self.state.usage_tracker.get_priority(&name)
                    >= UsagePriority::BestEffort,
                unavailable_reason: availability_from_eligibility_reason(provider.eligibility()),
                name,
            })
            .collect()
    }
}

impl BrokerState {
    /// Whether `use_case` is known to the broker, as a provider or as a feature.
    fn is_known_use_case(&self, use_case: &str) -> bool {
        self.solution_providers.borrow().contains_key(use_case)
            || get_feature_for_use_case(use_case).is_some()
    }

    /// `GetSolutionProvider()`.
    fn get_solution_provider(&self, use_case: &str) -> Rc<SolutionProvider> {
        if let Some(provider) = self.solution_providers.borrow().get(use_case) {
            return provider.clone();
        }
        // Tracked in crbug.com/500382778: avoid unbounded map growth by not adding
        // entries for unsupported use-cases.
        let provider = SolutionProvider::new(use_case, self.env.clone());
        self.solution_providers
            .borrow_mut()
            .insert(use_case.to_string(), provider.clone());
        provider
    }

    /// `Subscribe()`.
    fn subscribe(
        self: &Rc<Self>,
        options: mojom::ModelSubscriptionOptions,
        subscriber: PendingRemote<dyn mojom::ModelSubscriber>,
    ) {
        let weak = Rc::downgrade(self);
        let bad_message = self.report_bad_message.clone();
        (self.ensure_init_callback)(Box::new(move |capabilities: &Capabilities| {
            if let Some(state) = weak.upgrade() {
                state.subscribe_internal(options, subscriber, bad_message, capabilities);
            }
        }));
    }

    /// `SubscribeInternal()`.
    fn subscribe_internal(
        self: &Rc<Self>,
        options: mojom::ModelSubscriptionOptions,
        subscriber: PendingRemote<dyn mojom::ModelSubscriber>,
        bad_message: ReportBadMessageCallback,
        capabilities: &Capabilities,
    ) {
        let use_case = options.use_case;
        if !self.is_known_use_case(&use_case) {
            bad_message("Unsupported use case");
            return;
        }
        let provider = self.get_solution_provider(&use_case);
        let refresh = match &self.refresh_callback {
            Some(refresh) if !provider.has_valid_solution() => refresh.clone(),
            _ => {
                provider.add_subscriber(subscriber, capabilities);
                return;
            }
        };
        let weak = Rc::downgrade(self);
        let capabilities = capabilities.clone();
        refresh(Box::new(move || {
            if let Some(state) = weak.upgrade() {
                state
                    .get_solution_provider(&use_case)
                    .add_subscriber(subscriber, &capabilities);
            }
        }));
    }

    /// `GetConfig()`.
    fn get_config(self: &Rc<Self>, feature: mojom::OnDeviceFeature, callback: GetConfigCallback) {
        let weak = Rc::downgrade(self);
        (self.ensure_init_callback)(Box::new(move |_capabilities: &Capabilities| {
            if let Some(state) = weak.upgrade() {
                state.get_config_internal(feature, callback);
            }
        }));
    }

    /// `GetConfigInternal()`.
    fn get_config_internal(&self, feature: mojom::OnDeviceFeature, callback: GetConfigCallback) {
        // The borrow ends before the callback runs, so the callback may use the broker.
        let config = self
            .feature_configs
            .borrow()
            .get(&feature)
            .map(proto_to_wrapper);
        callback(config);
    }

    /// `CheckAvailability()`.
    fn check_availability(
        self: &Rc<Self>,
        use_case: String,
        required_capabilities: Capabilities,
        callback: CheckAvailabilityCallback,
    ) {
        let weak = Rc::downgrade(self);
        let bad_message = self.report_bad_message.clone();
        (self.ensure_init_callback)(Box::new(move |possible_capabilities: &Capabilities| {
            if let Some(state) = weak.upgrade() {
                state.check_availability_internal(
                    use_case,
                    required_capabilities,
                    callback,
                    bad_message,
                    possible_capabilities,
                );
            }
        }));
    }

    /// `CheckAvailabilityInternal()`.
    fn check_availability_internal(
        self: &Rc<Self>,
        use_case: String,
        required_capabilities: Capabilities,
        callback: CheckAvailabilityCallback,
        bad_message: ReportBadMessageCallback,
        possible_capabilities: &Capabilities,
    ) {
        if !self.is_known_use_case(&use_case) {
            bad_message("Unsupported use case");
            return;
        }
        let has_valid_solution = self
            .solution_providers
            .borrow()
            .get(&use_case)
            .is_some_and(|provider| provider.has_valid_solution());
        let refresh = match &self.refresh_callback {
            Some(refresh) if !has_valid_solution => refresh.clone(),
            _ => {
                self.finish_check_availability(
                    &use_case,
                    &required_capabilities,
                    callback,
                    possible_capabilities,
                );
                return;
            }
        };
        let request_id = self.next_availability_request_id.get();
        self.next_availability_request_id.set(request_id + 1);
        self.pending_availability_callbacks
            .borrow_mut()
            .insert(request_id, callback);
        let weak = Rc::downgrade(self);
        let possible_capabilities = possible_capabilities.clone();
        refresh(Box::new(move || {
            if let Some(state) = weak.upgrade() {
                state.on_check_availability_refreshed(
                    request_id,
                    &use_case,
                    &required_capabilities,
                    &possible_capabilities,
                );
            }
        }));
    }

    /// `OnCheckAvailabilityRefreshed()`.
    ///
    /// # Panics
    ///
    /// Panics if `request_id` has no pending callback, as the C++ `CHECK` does.
    fn on_check_availability_refreshed(
        &self,
        request_id: u64,
        use_case: &str,
        required_capabilities: &Capabilities,
        possible_capabilities: &Capabilities,
    ) {
        let callback = self
            .pending_availability_callbacks
            .borrow_mut()
            .remove(&request_id);
        let Some(callback) = callback else {
            panic!("no pending availability check for the refresh");
        };
        self.finish_check_availability(
            use_case,
            required_capabilities,
            callback,
            possible_capabilities,
        );
    }

    /// `FinishCheckAvailability()`.
    fn finish_check_availability(
        &self,
        use_case: &str,
        required_capabilities: &Capabilities,
        callback: CheckAvailabilityCallback,
        possible_capabilities: &Capabilities,
    ) {
        let reason =
            self.evaluate_availability(use_case, required_capabilities, possible_capabilities);
        match availability_from_eligibility_reason(reason) {
            None => callback(None),
            Some(unavailable_reason) => callback(Some(mojom::ModelUnavailableInfo {
                reason: unavailable_reason,
                detailed_reason: not_supported_detailed_reason_from_eligibility_reason(reason),
            })),
        }
    }

    /// `EvaluateAvailability()`.
    fn evaluate_availability(
        &self,
        use_case: &str,
        required_capabilities: &Capabilities,
        possible_capabilities: &Capabilities,
    ) -> OnDeviceModelEligibilityReason {
        // Tool use is assumed supported since it is gated by RuntimeEnabledFeatures
        // in Blink, matching `ModelClient`. Tracked in crbug.com/422803232: expose actual
        // model tool use capability from model metadata instead of assuming support.
        let mut checked_capabilities = required_capabilities.clone();
        checked_capabilities.remove(&CapabilityFlags::ToolUse);
        if !possible_capabilities.is_superset(&checked_capabilities) {
            return OnDeviceModelEligibilityReason::ModelAdaptationNotAvailable;
        }
        let provider = self.solution_providers.borrow().get(use_case).cloned();
        match provider {
            None => OnDeviceModelEligibilityReason::Unknown,
            Some(provider) => provider.evaluate_availability(&checked_capabilities),
        }
    }

    /// `RequestAssetsFor()`.
    fn request_assets_for(
        self: &Rc<Self>,
        use_case: String,
        priority: mojom::AssetRequestPriority,
    ) {
        let weak = Rc::downgrade(self);
        let bad_message = self.report_bad_message.clone();
        (self.ensure_init_callback)(Box::new(move |_capabilities: &Capabilities| {
            if let Some(state) = weak.upgrade() {
                state.request_assets_for_internal(&use_case, priority, &bad_message);
            }
        }));
    }

    /// `RequestAssetsForInternal()`.
    fn request_assets_for_internal(
        &self,
        use_case: &str,
        priority: mojom::AssetRequestPriority,
        bad_message: &ReportBadMessageCallback,
    ) {
        if !self.is_known_use_case(use_case) {
            bad_message("Unsupported use case");
            return;
        }
        self.usage_tracker
            .raise_priority(use_case, to_usage_priority(priority));
        if let Some(refresh) = &self.refresh_callback {
            refresh(Box::new(|| {}));
        }
    }

    /// `AddModelDownloadProgressObserver()`.
    fn add_model_download_progress_observer(
        self: &Rc<Self>,
        use_case: String,
        observer: PendingRemote<dyn DownloadObserver>,
    ) {
        let weak = Rc::downgrade(self);
        let bad_message = self.report_bad_message.clone();
        (self.ensure_init_callback)(Box::new(move |_capabilities: &Capabilities| {
            if let Some(state) = weak.upgrade() {
                if !state.is_known_use_case(&use_case) {
                    bad_message("Unsupported use case");
                    return;
                }
                (state.add_download_progress_observer_callback)(&use_case, observer);
            }
        }));
    }
}

/// `ProtoWrapper(message)`: serializes a proto message with its type name.
fn proto_to_wrapper(message: &ProtoAny) -> ProtoWrapper {
    ProtoWrapper {
        proto_name: "optimization_guide.proto.Any".to_string(),
        smuggled: message.encode(),
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::pipe;

    use components_optimization_guide_s3::on_device_capability::{
        OnDeviceSession, SessionConfigParams,
    };

    use super::*;
    use crate::model_broker_client::ModelSubscriber;
    use crate::test_support::{session_env, FakeBrokerSolution, SolutionState};

    struct Fixture {
        queue: TaskQueue,
        ids: SolutionIdGenerator,
        provider: Rc<SolutionProvider>,
        // Keeps the subscriber bound, as the C++ fixture does.
        _subscriber: ModelSubscriber,
    }

    fn fixture() -> Fixture {
        let queue = TaskQueue::default();
        let env = session_env(&queue);
        let provider = SolutionProvider::new("test", env.clone());
        let (pending_remote, pending_receiver) = pipe::<dyn mojom::ModelSubscriber>(&queue);
        let subscriber = ModelSubscriber::new(pending_receiver, env);
        provider.add_subscriber(pending_remote, &Capabilities::new());
        Fixture {
            queue,
            ids: SolutionIdGenerator::default(),
            provider,
            _subscriber: subscriber,
        }
    }

    /// Updates the provider with a valid solution of `id`, and returns a weak
    /// pointer to its state.
    fn update_solution(fixture: &Fixture, id: SolutionId) -> std::rc::Weak<SolutionState> {
        let solution = FakeBrokerSolution::new(id);
        let weak = Rc::downgrade(&solution.0);
        fixture.provider.update(Ok(Box::new(solution)));
        weak
    }

    fn create_session(fixture: &Fixture) -> Box<dyn OnDeviceSession> {
        let client = fixture._subscriber.client().expect("a client");
        client
            .create_session(SessionConfigParams::default(), std::rc::Weak::new())
            .expect("a session")
    }

    #[test]
    fn default_solution_id_replaces_only_when_invalid() {
        let f = fixture();
        let v1 = update_solution(&f, SolutionId::default());
        f.queue.run_until_idle();
        // A redundant update is dropped, and the returned solution is gone.
        let redundant = update_solution(&f, SolutionId::default());
        assert!(redundant.upgrade().is_none());
        assert!(v1.upgrade().is_some());

        v1.upgrade().expect("v1 is alive").valid.set(false);
        let v2 = update_solution(&f, SolutionId::default());
        assert!(v1.upgrade().is_none());
        assert!(v2.upgrade().is_some());
    }

    #[test]
    fn redundant_update_with_matching_id_keeps_current_solution() {
        let f = fixture();
        let id = f.ids.generate_next_id();
        let v1 = update_solution(&f, id);
        f.queue.run_until_idle();
        let redundant = update_solution(&f, id);
        assert!(redundant.upgrade().is_none());
        assert!(v1.upgrade().is_some());
    }

    #[test]
    fn replaced_solution_drains_across_session_clones() {
        let f = fixture();
        let v1 = update_solution(&f, f.ids.generate_next_id());
        f.queue.run_until_idle();
        let session = create_session(&f);
        let cloned = session.clone_session();

        // Switching to a new solution keeps the previous one draining while
        // sessions remain open.
        let v2 = update_solution(&f, f.ids.generate_next_id());
        f.queue.run_until_idle();
        assert!(v1.upgrade().is_some());

        // Closing one session keeps the draining solution alive for its clone.
        drop(session);
        f.queue.run_until_idle();
        assert!(v1.upgrade().is_some());

        // Closing the final session drains and destroys the replaced solution.
        drop(cloned);
        f.queue.run_until_idle();
        assert!(v1.upgrade().is_none());
        assert!(v2.upgrade().is_some());
    }

    #[test]
    fn invalid_draining_solution_is_pruned_on_redundant_update() {
        let f = fixture();
        let v2_id = f.ids.generate_next_id();
        let v1 = update_solution(&f, f.ids.generate_next_id());
        f.queue.run_until_idle();
        let session = create_session(&f);

        let v2 = update_solution(&f, v2_id);
        f.queue.run_until_idle();
        assert!(v1.upgrade().is_some());
        v1.upgrade().expect("v1 is alive").valid.set(false);

        let redundant = update_solution(&f, v2_id);
        assert!(redundant.upgrade().is_none());
        assert!(v1.upgrade().is_none());
        assert!(v2.upgrade().is_some());
        drop(session);
    }

    #[test]
    fn unavailable_error_destroys_current_and_draining() {
        let f = fixture();
        let v1 = update_solution(&f, f.ids.generate_next_id());
        f.queue.run_until_idle();
        let session = create_session(&f);
        let v2 = update_solution(&f, f.ids.generate_next_id());
        f.queue.run_until_idle();
        assert!(v1.upgrade().is_some());

        f.provider.update(Err(
            OnDeviceModelEligibilityReason::FeatureExecutionNotEnabled,
        ));
        assert!(v1.upgrade().is_none());
        assert!(v2.upgrade().is_none());
        drop(session);
    }

    /// A usage tracker that keeps nothing.
    struct NoUsage;

    impl UsageTracker for NoUsage {
        fn raise_priority(&self, _use_case_name: &str, _priority: UsagePriority) {}

        fn get_priority(&self, _use_case_name: &str) -> UsagePriority {
            UsagePriority::Evictable
        }
    }

    /// The callback of `GetConfig` runs without a borrow of the feature configs,
    /// so it may change them through the broker.
    #[test]
    fn get_config_callback_may_use_the_broker() {
        let queue = TaskQueue::default();
        let broker = Rc::new(ModelBrokerImpl::new(
            Rc::new(NoUsage),
            Rc::new(|task: TaskCallback| task(&Capabilities::new())),
            Rc::new(|_: &str, _| {}),
            None,
            Rc::new(|_: &str| {}),
            session_env(&queue),
        ));
        let (pending, receiver) = pipe::<dyn mojom::ModelBroker>(&queue);
        broker.bind_broker(receiver);
        let remote = pending.bind();

        let ran = Rc::new(std::cell::Cell::new(false));
        let sink = ran.clone();
        let inner = broker.clone();
        remote.call(move |model_broker| {
            model_broker.get_config(
                mojom::OnDeviceFeature::kTest,
                Box::new(move |config| {
                    assert!(config.is_none());
                    inner.set_feature_configs(BTreeMap::new());
                    sink.set(true);
                }),
            );
        });
        queue.run_until_idle();
        assert!(ran.get());
    }
}
