// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/multidevice_setup/public/cpp/multidevice_setup_client_impl.{h,cc}`.
//!
//! The client keeps the host status and the feature states that the
//! MultiDeviceSetup service sends it, and it forwards the calls of
//! [`MultiDeviceSetupClient`] to the service over a Mojo pipe.
//!
//! Differences from the C++:
//!
//! - The host status and the feature states are returned by reference from
//!   [`MultiDeviceSetupClient::get_host_status`] and
//!   [`MultiDeviceSetupClient::get_feature_states`]. Updates arrive through a
//!   shared reference, so each update is added to the end of a chain of
//!   versions ([`Versioned`]). A reference returned before an update keeps
//!   showing the old value, and the versions live as long as the client. The
//!   C++ reference would show the new value.
//! - The observer of the service is a [`PendingRemote`] made by
//!   [`ClientState::generate_host_status_observer_remote`]. Its receiver holds
//!   only a `Weak` reference to the client, so the pipe does not keep the
//!   client alive.
//! - The timers are tasks of the [`TaskQueue`] that is passed to
//!   [`Factory::create`]. Stopping a timer cancels its task.
//! - The histogram samples are recorded into the [`Histograms`] that is passed
//!   to [`Factory::create`].
//! - Mojom `RemoteDevice` values are converted with
//!   `chromeos_ash_s26::multidevice_mojom_traits`.
//! - A device that the [`RemoteDeviceCache`] does not keep (a device without
//!   an Instance ID and without a legacy device ID) is left out of the list
//!   that `GetEligibleHostDevices` gives.
//! - Logging (`PA_LOG`) is not ported.

#[cfg(test)]
mod tests;

use std::cell::{OnceCell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromeos_ash_s16::multidevice_setup_client::{
    generate_default_feature_states_map, generate_default_host_status_with_device,
    FeatureStatesMap, HostStatusWithDevice, MultiDeviceSetupClient, MultiDeviceSetupClientBase,
};
use chromeos_ash_s26::multidevice_mojom_traits::remote_device_read;
use chromeos_ash_s32::remote_device_cache::{Factory as RemoteDeviceCacheFactory, RemoteDeviceCache};
use chromeos_ash_s4::remote_device::RemoteDeviceList;
use chromeos_ash_s4::remote_device_ref::RemoteDeviceRefList;
use chromium_base::metrics::Histograms;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use chromium_mojom::bindings::{pipe, PendingRemote, Receiver, Remote};
use chromium_mojom::chromeos::ash::components::multidevice::mojom::multidevice_types::RemoteDevice as MojomRemoteDevice;
use chromium_mojom::chromeos::ash::services::multidevice_setup::public::mojom::multidevice_setup::{
    EventTypeForDebugging, Feature, FeatureState, HostStatus, HostStatusObserver,
    FeatureStateObserver, MultiDeviceSetup,
};

/// The delay of the first log of the feature states. It is shorter when the
/// feature states arrive first.
const INITIAL_FEATURE_STATE_LOGGING_DELAY: TimeDelta = TimeDelta::from_secs(15);
/// The period of the repeated log of the feature states.
const REPEATING_FEATURE_STATE_LOGGING_PERIOD: TimeDelta = TimeDelta::from_minutes(30);
/// The histogram of the BetterTogether feature state, as seen by the client.
const BETTER_TOGETHER_METRIC: &str =
    "MultiDevice.BetterTogetherSuite.MultiDeviceFeatureState.MojoClient";

/// `LogFeatureStates`: records the state of the BetterTogether suite.
fn log_feature_states(histograms: &Histograms, feature_states_map: &FeatureStatesMap) {
    // Nothing is recorded when the BetterTogether feature is not in the map.
    if let Some(state) = feature_states_map.get(&Feature::kBetterTogetherSuite) {
        histograms.record(BETTER_TOGETHER_METRIC, *state as i64);
    }
}

/// A value that can change through a shared reference. Each change is added
/// to the end of a chain of versions, and [`Versioned::latest`] gives the last
/// one, so that the readers can hold plain references.
struct Versioned<T> {
    first: Box<Version<T>>,
}

struct Version<T> {
    value: T,
    next: OnceCell<Box<Version<T>>>,
}

impl<T> Drop for Version<T> {
    /// Frees the versions one after the other, not recursively.
    fn drop(&mut self) {
        let mut next = self.next.take();
        while let Some(mut version) = next {
            next = version.next.take();
        }
    }
}

impl<T> Versioned<T> {
    fn new(value: T) -> Self {
        Self {
            first: Box::new(Version {
                value,
                next: OnceCell::new(),
            }),
        }
    }

    fn last(&self) -> &Version<T> {
        let mut current = self.first.as_ref();
        while let Some(next) = current.next.get() {
            current = next.as_ref();
        }
        current
    }

    /// The value as it is now.
    fn latest(&self) -> &T {
        &self.last().value
    }

    /// Makes `value` the latest value.
    fn update(&self, value: T) {
        let last = self.last();
        // Nothing else can append between `last` and the `set`, so it succeeds.
        let _ = last.next.set(Box::new(Version {
            value,
            next: OnceCell::new(),
        }));
    }
}

/// A one-shot timer. It posts its task on a queue after a delay, and stopping
/// it cancels the task.
struct Timer {
    queue: TaskQueue,
    pending: RefCell<Option<TaskId>>,
}

impl Timer {
    fn new(queue: TaskQueue) -> Self {
        Self {
            queue,
            pending: RefCell::new(None),
        }
    }

    /// Starts the timer. A running timer is restarted.
    fn start(&self, delay: TimeDelta, task: impl FnOnce() + 'static) {
        self.stop();
        let id = self.queue.post_delayed(delay, task);
        *self.pending.borrow_mut() = Some(id);
    }

    /// Stops the timer, so that its task does not run.
    fn stop(&self) {
        let pending = self.pending.borrow_mut().take();
        if let Some(id) = pending {
            self.queue.cancel(id);
        }
    }
}

impl Drop for Timer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The receiver of the host status. It passes the calls on, and holds only a
/// `Weak` reference, so the pipe does not keep the client alive.
struct HostStatusObserverTarget {
    state: Weak<ClientState>,
}

impl HostStatusObserver for HostStatusObserverTarget {
    fn on_host_status_changed(
        &self,
        host_status: HostStatus,
        host_device: Option<MojomRemoteDevice>,
    ) {
        if let Some(state) = self.state.upgrade() {
            state.on_host_status_changed(host_status, host_device);
        }
    }
}

/// The receiver of the feature states. See [`HostStatusObserverTarget`].
struct FeatureStateObserverTarget {
    state: Weak<ClientState>,
}

impl FeatureStateObserver for FeatureStateObserverTarget {
    fn on_feature_states_changed(&self, feature_states_map: BTreeMap<Feature, FeatureState>) {
        if let Some(state) = self.state.upgrade() {
            state.on_feature_states_changed(feature_states_map);
        }
    }
}

/// The data of one client. The timers and the receivers are owned here, and
/// the callbacks of the pipes hold a `Weak` reference to it.
struct ClientState {
    base: MultiDeviceSetupClientBase,
    queue: TaskQueue,
    histograms: Histograms,
    multidevice_setup_remote: Remote<dyn MultiDeviceSetup>,
    host_status_observer_receiver: RefCell<Option<Receiver<dyn HostStatusObserver>>>,
    feature_state_observer_receiver: RefCell<Option<Receiver<dyn FeatureStateObserver>>>,
    remote_device_cache: RefCell<RemoteDeviceCache>,
    // The delay of the first log of the feature states. Stopped when the
    // feature states arrive.
    initial_feature_state_metric_logging_timer: Timer,
    // The repeated log of the feature states.
    feature_state_metric_timer: Timer,
    host_status_with_device: Versioned<HostStatusWithDevice>,
    feature_states_map: Versioned<FeatureStatesMap>,
}

impl ClientState {
    /// `GenerateHostStatusObserverRemote`: binds a new pipe to the receiver and
    /// returns its remote end.
    fn generate_host_status_observer_remote(
        self: &Rc<Self>,
    ) -> PendingRemote<dyn HostStatusObserver> {
        let (remote, pending_receiver) = pipe::<dyn HostStatusObserver>(&self.queue);
        let target = Rc::new(HostStatusObserverTarget {
            state: Rc::downgrade(self),
        });
        *self.host_status_observer_receiver.borrow_mut() = Some(pending_receiver.bind(target));
        remote
    }

    /// `GenerateFeatureStatesObserverRemote`: binds a new pipe to the receiver
    /// and returns its remote end.
    fn generate_feature_states_observer_remote(
        self: &Rc<Self>,
    ) -> PendingRemote<dyn FeatureStateObserver> {
        let (remote, pending_receiver) = pipe::<dyn FeatureStateObserver>(&self.queue);
        let target = Rc::new(FeatureStateObserverTarget {
            state: Rc::downgrade(self),
        });
        *self.feature_state_observer_receiver.borrow_mut() = Some(pending_receiver.bind(target));
        remote
    }

    /// The client that shares this state. The base class notifies the
    /// observers through it.
    fn client(self: &Rc<Self>) -> MultiDeviceSetupClientImpl {
        MultiDeviceSetupClientImpl {
            state: Rc::clone(self),
        }
    }

    /// `OnFeatureStateMetricTimerFired`.
    fn on_feature_state_metric_timer_fired(&self) {
        log_feature_states(&self.histograms, self.feature_states_map.latest());
    }

    /// `OnGetEligibleHostDevicesCompleted`.
    fn on_get_eligible_host_devices_completed(
        self: &Rc<Self>,
        callback: Box<dyn FnOnce(&RemoteDeviceRefList)>,
        eligible_host_devices: RemoteDeviceList,
    ) {
        let eligible_host_device_refs: RemoteDeviceRefList = {
            let mut cache = self.remote_device_cache.borrow_mut();
            cache.set_remote_devices(&eligible_host_devices);
            eligible_host_devices
                .iter()
                .filter_map(|device| {
                    cache.get_remote_device(
                        Some(device.instance_id.as_str()),
                        Some(device.get_device_id().as_str()),
                    )
                })
                .collect()
        };
        callback(&eligible_host_device_refs);
    }

    /// `OnHostStatusChanged`, as an observer of the service.
    fn on_host_status_changed(
        self: &Rc<Self>,
        host_status: HostStatus,
        host_device: Option<MojomRemoteDevice>,
    ) {
        let host_status_with_device: HostStatusWithDevice = match host_device {
            Some(host_device) => {
                let host_device = remote_device_read(host_device);
                let instance_id = host_device.instance_id.clone();
                let device_id = host_device.get_device_id();
                let mut cache = self.remote_device_cache.borrow_mut();
                cache.set_remote_devices(&vec![host_device]);
                let device = cache.get_remote_device(Some(&instance_id), Some(&device_id));
                (host_status, device)
            }
            None => (host_status, None),
        };
        self.host_status_with_device
            .update(host_status_with_device.clone());
        MultiDeviceSetupClient::notify_host_status_changed(
            &self.client(),
            &host_status_with_device,
        );
    }

    /// `OnFeatureStatesChanged`, as an observer of the service.
    fn on_feature_states_changed(self: &Rc<Self>, feature_states_map: FeatureStatesMap) {
        self.initial_feature_state_metric_logging_timer.stop();
        self.feature_states_map.update(feature_states_map);
        let current = self.feature_states_map.latest();
        MultiDeviceSetupClient::notify_feature_state_changed(&self.client(), current);
        log_feature_states(&self.histograms, current);
    }
}

/// `MultiDeviceSetupClientImpl`: the client that talks to the MultiDeviceSetup
/// service. Made by [`Factory::create`].
pub struct MultiDeviceSetupClientImpl {
    state: Rc<ClientState>,
}

/// `MultiDeviceSetupClientImpl::Factory`. The static functions of the C++
/// class are the associated functions here.
pub trait CreateInstance {
    /// Makes the client that [`Factory::create`] returns.
    fn create_instance(
        &self,
        remote_setup: PendingRemote<dyn MultiDeviceSetup>,
        queue: TaskQueue,
        histograms: Histograms,
    ) -> Box<dyn MultiDeviceSetupClient>;
}

thread_local! {
    /// `Factory::test_factory_`. It is per thread, so that tests on several
    /// threads do not share it.
    static TEST_FACTORY: RefCell<Option<Rc<dyn CreateInstance>>> = const { RefCell::new(None) };
}

/// `MultiDeviceSetupClientImpl::Factory`.
pub struct Factory;

impl Factory {
    /// `Create`: the client from the test factory when one is set, else a new
    /// client. `queue` runs the timers and the pipes of the client, and
    /// `histograms` records its samples.
    pub fn create(
        remote_setup: PendingRemote<dyn MultiDeviceSetup>,
        queue: TaskQueue,
        histograms: Histograms,
    ) -> Box<dyn MultiDeviceSetupClient> {
        let test_factory = TEST_FACTORY.with(|factory| factory.borrow().clone());
        match test_factory {
            Some(factory) => factory.create_instance(remote_setup, queue, histograms),
            None => Box::new(MultiDeviceSetupClientImpl::new(
                remote_setup,
                queue,
                histograms,
            )),
        }
    }

    /// `SetFactoryForTesting`. `None` removes the test factory.
    pub fn set_factory_for_testing(test_factory: Option<Rc<dyn CreateInstance>>) {
        TEST_FACTORY.with(|factory| *factory.borrow_mut() = test_factory);
    }
}

impl MultiDeviceSetupClientImpl {
    /// The constructor of the C++ class, which is private: [`Factory::create`]
    /// makes the clients.
    fn new(
        remote_setup: PendingRemote<dyn MultiDeviceSetup>,
        queue: TaskQueue,
        histograms: Histograms,
    ) -> Self {
        let state = Rc::new(ClientState {
            base: MultiDeviceSetupClientBase::default(),
            queue: queue.clone(),
            histograms,
            multidevice_setup_remote: remote_setup.bind(),
            host_status_observer_receiver: RefCell::new(None),
            feature_state_observer_receiver: RefCell::new(None),
            remote_device_cache: RefCell::new(RemoteDeviceCacheFactory::create()),
            initial_feature_state_metric_logging_timer: Timer::new(queue.clone()),
            feature_state_metric_timer: Timer::new(queue),
            host_status_with_device: Versioned::new(generate_default_host_status_with_device()),
            feature_states_map: Versioned::new(generate_default_feature_states_map(
                FeatureState::kUnavailableNoVerifiedHost_ClientNotReady,
            )),
        });
        let client = Self { state };
        client.state.multidevice_setup_remote.call({
            let host_status_remote = client.state.generate_host_status_observer_remote();
            move |setup| setup.add_host_status_observer(host_status_remote)
        });
        client.state.multidevice_setup_remote.call({
            let feature_state_remote = client.state.generate_feature_states_observer_remote();
            move |setup| setup.add_feature_state_observer(feature_state_remote)
        });

        let weak = Rc::downgrade(&client.state);
        client.state.multidevice_setup_remote.call(move |setup| {
            setup.get_host_status(Box::new(move |host_status, host_device| {
                if let Some(state) = weak.upgrade() {
                    state.on_host_status_changed(host_status, host_device);
                }
            }))
        });
        let weak = Rc::downgrade(&client.state);
        client.state.multidevice_setup_remote.call(move |setup| {
            setup.get_feature_states(Box::new(move |feature_states_map| {
                if let Some(state) = weak.upgrade() {
                    state.on_feature_states_changed(feature_states_map);
                }
            }))
        });

        // The first log waits, so that the client can become ready before it
        // logs. It ends sooner when the feature states arrive.
        let weak = Rc::downgrade(&client.state);
        client
            .state
            .initial_feature_state_metric_logging_timer
            .start(INITIAL_FEATURE_STATE_LOGGING_DELAY, move || {
                if let Some(state) = weak.upgrade() {
                    state.on_feature_state_metric_timer_fired();
                }
            });
        client.start_repeating_feature_state_metric_timer();
        client
    }

    /// Starts the repeated log. Each firing logs and starts the next period.
    fn start_repeating_feature_state_metric_timer(&self) {
        let weak = Rc::downgrade(&self.state);
        self.state.feature_state_metric_timer.start(
            REPEATING_FEATURE_STATE_LOGGING_PERIOD,
            move || {
                if let Some(state) = weak.upgrade() {
                    state.on_feature_state_metric_timer_fired();
                    MultiDeviceSetupClientImpl { state }
                        .start_repeating_feature_state_metric_timer();
                }
            },
        );
    }

    /// `FlushForTesting`: runs the tasks that are due, which delivers the
    /// pending Mojo messages.
    pub fn flush_for_testing(&self) {
        self.state.queue.run_until_idle();
    }
}

impl MultiDeviceSetupClient for MultiDeviceSetupClientImpl {
    fn base(&self) -> &MultiDeviceSetupClientBase {
        &self.state.base
    }

    fn get_eligible_host_devices(&self, callback: Box<dyn FnOnce(&RemoteDeviceRefList)>) {
        let weak = Rc::downgrade(&self.state);
        self.state.multidevice_setup_remote.call(move |setup| {
            setup.get_eligible_host_devices(Box::new(move |eligible_host_devices| {
                if let Some(state) = weak.upgrade() {
                    let devices: RemoteDeviceList = eligible_host_devices
                        .into_iter()
                        .map(remote_device_read)
                        .collect();
                    state.on_get_eligible_host_devices_completed(callback, devices);
                }
            }))
        });
    }

    fn set_host_device(
        &self,
        host_instance_id_or_legacy_device_id: &str,
        auth_token: &str,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        let id = host_instance_id_or_legacy_device_id.to_owned();
        let token = auth_token.to_owned();
        self.state.multidevice_setup_remote.call(move |setup| {
            setup.set_host_device(id, token, callback);
        });
    }

    fn remove_host_device(&self) {
        self.state
            .multidevice_setup_remote
            .call(|setup| setup.remove_host_device());
    }

    fn get_host_status(&self) -> &HostStatusWithDevice {
        self.state.host_status_with_device.latest()
    }

    fn set_feature_enabled_state(
        &self,
        feature: Feature,
        enabled: bool,
        auth_token: Option<&str>,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        let auth_token = auth_token.map(str::to_owned);
        self.state.multidevice_setup_remote.call(move |setup| {
            setup.set_feature_enabled_state(feature, enabled, auth_token, callback);
        });
    }

    fn get_feature_states(&self) -> &FeatureStatesMap {
        self.state.feature_states_map.latest()
    }

    fn retry_set_host_now(&self, callback: Box<dyn FnOnce(bool)>) {
        self.state
            .multidevice_setup_remote
            .call(move |setup| setup.retry_set_host_now(callback));
    }

    fn trigger_event_for_debugging(
        &self,
        event_type: EventTypeForDebugging,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        self.state
            .multidevice_setup_remote
            .call(move |setup| setup.trigger_event_for_debugging(event_type, callback));
    }

    fn set_quick_start_phone_instance_id(&self, qs_phone_instance_id: &str) {
        let id = qs_phone_instance_id.to_owned();
        self.state
            .multidevice_setup_remote
            .call(move |setup| setup.set_quick_start_phone_instance_id(id));
    }
}
