// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/proximity_auth/proximity_monitor_impl.{h,cc}`.
//!
//! The C++ weak pointers of the polling are replaced by a generation number:
//! invalidating the polling bumps it, and a scheduled poll that finds another
//! generation does nothing. The C++ `device::BluetoothAdapter` is needed only
//! as "there is an adapter", so the adapter is reported as a flag.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromeos_ash_s1::pa_log;
use chromeos_ash_s16::client_channel::ClientChannel;
use chromeos_ash_s4::remote_device_ref::RemoteDeviceRef;
use chromeos_ash_s8::proximity_auth::metrics::{
    record_auth_proximity_rolling_rssi, UNKNOWN_PROXIMITY_VALUE,
};
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel::ConnectionMetadata;

use crate::proximity_monitor::{ProximityMonitor, ProximityMonitorBase};

/// `kPollingTimeoutMs`.
const POLLING_TIMEOUT_MS: i64 = 250;
/// `kRssiSampleWeight`.
const RSSI_SAMPLE_WEIGHT: f64 = 0.3;
/// `kRssiThreshold`: an RSSI above it is in proximity.
const RSSI_THRESHOLD: f64 = -70.0;

/// The Bluetooth adapter that the monitor polls. The monitor needs only whether
/// there is one.
pub trait BluetoothAdapterProvider {
    /// `BluetoothAdapterFactory::IsBluetoothSupported()`.
    fn is_bluetooth_supported(&self) -> bool;

    /// `BluetoothAdapterFactory::Get()->GetAdapter(callback)`. The callback gets
    /// `true` when an adapter was obtained.
    fn get_adapter(&self, callback: Box<dyn FnOnce(bool)>);
}

/// The state that changes as the monitor polls.
struct State {
    /// Whether an adapter was obtained (`bluetooth_adapter_` is not null).
    has_bluetooth_adapter: bool,
    /// `remote_device_is_in_proximity_`.
    remote_device_is_in_proximity: bool,
    /// `is_active_`.
    is_active: bool,
    /// `rssi_rolling_average_`: `None` when there is no average.
    rssi_rolling_average: Option<f64>,
    /// Bumped when the polling is invalidated, which cancels the scheduled
    /// poll.
    polling_generation: u64,
    /// Whether a poll is scheduled (`polling_weak_ptr_factory_.HasWeakPtrs()`).
    polling_scheduled: bool,
}

/// What the monitor and its callbacks share.
struct Inner {
    base: ProximityMonitorBase,
    remote_device: RemoteDeviceRef,
    /// `channel_`, which is not owned.
    channel: Rc<dyn ClientChannel>,
    task_runner: TaskQueue,
    state: RefCell<State>,
}

/// `proximity_auth::ProximityMonitorImpl`: watches the RSSI of the remote
/// device over the channel, and says whether it is close enough to unlock.
pub struct ProximityMonitorImpl {
    inner: Rc<Inner>,
}

impl ProximityMonitorImpl {
    /// The constructor. `channel` must outlive the monitor. The adapter is
    /// requested from `bluetooth` when Bluetooth is supported.
    pub fn new(
        remote_device: RemoteDeviceRef,
        channel: Rc<dyn ClientChannel>,
        bluetooth: Rc<dyn BluetoothAdapterProvider>,
        task_runner: TaskQueue,
    ) -> Self {
        let inner = Rc::new(Inner {
            base: ProximityMonitorBase::default(),
            remote_device,
            channel,
            task_runner,
            state: RefCell::new(State {
                has_bluetooth_adapter: false,
                remote_device_is_in_proximity: false,
                is_active: false,
                rssi_rolling_average: None,
                polling_generation: 0,
                polling_scheduled: false,
            }),
        });
        if bluetooth.is_bluetooth_supported() {
            let weak: Weak<Inner> = Rc::downgrade(&inner);
            bluetooth.get_adapter(Box::new(move |has_adapter| {
                if let Some(inner) = weak.upgrade() {
                    on_adapter_initialized(&inner, has_adapter);
                }
            }));
        } else {
            pa_log!(
                Error,
                "[Proximity] Proximity monitoring unavailable: Bluetooth is unsupported on this platform."
            );
        }
        Self { inner }
    }

    /// The remote device that the monitor watches.
    pub fn remote_device(&self) -> &RemoteDeviceRef {
        &self.inner.remote_device
    }
}

impl ProximityMonitor for ProximityMonitorImpl {
    fn base(&self) -> &ProximityMonitorBase {
        &self.inner.base
    }

    /// `Start`.
    fn start(&self) {
        self.inner.state.borrow_mut().is_active = true;
        update_polling_state(&self.inner);
    }

    /// `Stop`.
    fn stop(&self) {
        self.inner.state.borrow_mut().is_active = false;
        clear_proximity_state(&self.inner);
        update_polling_state(&self.inner);
    }

    /// `IsUnlockAllowed`.
    fn is_unlock_allowed(&self) -> bool {
        self.inner.state.borrow().remote_device_is_in_proximity
    }

    /// `RecordProximityMetricsOnAuthSuccess`: the rolling average, rounded, or
    /// the unknown value when there is none.
    fn record_proximity_metrics_on_auth_success(&self) {
        let rssi_rolling_average = self
            .inner
            .state
            .borrow()
            .rssi_rolling_average
            .unwrap_or(f64::from(UNKNOWN_PROXIMITY_VALUE));
        record_auth_proximity_rolling_rssi(rssi_rolling_average.round() as i32);
    }
}

/// `OnAdapterInitialized`.
fn on_adapter_initialized(inner: &Rc<Inner>, has_adapter: bool) {
    inner.state.borrow_mut().has_bluetooth_adapter = has_adapter;
    update_polling_state(inner);
}

/// `UpdatePollingState`: starts a poll when the monitor should poll, else
/// stops the polling.
fn update_polling_state(inner: &Rc<Inner>) {
    if should_poll(inner) {
        // If there is a polling iteration already scheduled, wait for it.
        let generation = {
            let mut state = inner.state.borrow_mut();
            if state.polling_scheduled {
                return;
            }
            state.polling_scheduled = true;
            state.polling_generation
        };
        // Polling can re-entrantly call back into this method, so make sure to
        // schedule the next polling iteration prior to executing the current one.
        let weak = Rc::downgrade(inner);
        inner
            .task_runner
            .post_delayed(TimeDelta::from_millis(POLLING_TIMEOUT_MS), move || {
                if let Some(inner) = weak.upgrade() {
                    let current = inner.state.borrow().polling_generation;
                    if current == generation {
                        perform_scheduled_update_polling_state(&inner);
                    }
                }
            });
        poll(inner);
    } else {
        invalidate_polling(inner);
        inner.state.borrow_mut().remote_device_is_in_proximity = false;
    }
}

/// Cancels the scheduled poll: a later scheduled poll finds another generation.
fn invalidate_polling(inner: &Rc<Inner>) {
    let mut state = inner.state.borrow_mut();
    state.polling_generation += 1;
    state.polling_scheduled = false;
}

/// `PerformScheduledUpdatePollingState`: the scheduled poll has run.
fn perform_scheduled_update_polling_state(inner: &Rc<Inner>) {
    invalidate_polling(inner);
    update_polling_state(inner);
}

/// `ShouldPoll`: whether the monitor is active and there is an adapter.
fn should_poll(inner: &Rc<Inner>) -> bool {
    let state = inner.state.borrow();
    state.is_active && state.has_bluetooth_adapter
}

/// `Poll`: asks the channel for the connection metadata.
fn poll(inner: &Rc<Inner>) {
    debug_assert!(should_poll(inner));
    if inner.channel.is_disconnected() {
        pa_log!(Error, "Channel is disconnected.");
        clear_proximity_state(inner);
        return;
    }
    let weak = Rc::downgrade(inner);
    inner
        .channel
        .get_connection_metadata(Box::new(move |connection_metadata| {
            if let Some(inner) = weak.upgrade() {
                on_get_connection_metadata(&inner, connection_metadata);
            }
        }));
}

/// `OnGetConnectionMetadata`: the RSSI of the Bluetooth connection, when there
/// is one.
fn on_get_connection_metadata(inner: &Rc<Inner>, connection_metadata: ConnectionMetadata) {
    let rssi = connection_metadata
        .bluetooth_connection_metadata
        .map(|bluetooth| bluetooth.current_rssi);
    on_get_rssi(inner, rssi);
}

/// `OnGetRssi`: adds the reading, or resets the average when it is invalid.
fn on_get_rssi(inner: &Rc<Inner>, rssi: Option<i32>) {
    if !inner.state.borrow().is_active {
        pa_log!(Verbose, "Received RSSI after stopping.");
        return;
    }
    match rssi {
        Some(rssi) => add_sample(inner, rssi),
        None => {
            pa_log!(Warning, "Received invalid RSSI value.");
            inner.state.borrow_mut().rssi_rolling_average = None;
            check_for_proximity_state_change(inner);
        }
    }
}

/// `ClearProximityState`: tells the observers first when the device was in
/// proximity, as C++ does, then clears the state.
fn clear_proximity_state(inner: &Rc<Inner>) {
    let notify = {
        let state = inner.state.borrow();
        state.is_active && state.remote_device_is_in_proximity
    };
    if notify {
        inner.base.notify_proximity_state_changed();
    }
    let mut state = inner.state.borrow_mut();
    state.remote_device_is_in_proximity = false;
    state.rssi_rolling_average = None;
}

/// `AddSample`: adds `rssi` to the exponentially weighted rolling average.
fn add_sample(inner: &Rc<Inner>, rssi: i32) {
    {
        let mut state = inner.state.borrow_mut();
        let weight = RSSI_SAMPLE_WEIGHT;
        state.rssi_rolling_average = Some(match state.rssi_rolling_average {
            None => f64::from(rssi),
            Some(average) => weight * f64::from(rssi) + (1.0 - weight) * average,
        });
    }
    check_for_proximity_state_change(inner);
}

/// `CheckForProximityStateChange`: updates the proximity state from the average,
/// and notifies the observers on a change.
fn check_for_proximity_state_change(inner: &Rc<Inner>) {
    let changed = {
        let mut state = inner.state.borrow_mut();
        let is_now_in_proximity = state
            .rssi_rolling_average
            .is_some_and(|average| average > RSSI_THRESHOLD);
        if let Some(average) = state.rssi_rolling_average {
            if !is_now_in_proximity {
                pa_log!(Verbose, "Not in proximity. Rolling RSSI average: {average}");
            }
        }
        if state.remote_device_is_in_proximity == is_now_in_proximity {
            false
        } else {
            pa_log!(
                Verbose,
                "[Proximity] Updated proximity state: {}",
                if is_now_in_proximity {
                    "proximate"
                } else {
                    "distant"
                }
            );
            state.remote_device_is_in_proximity = is_now_in_proximity;
            true
        }
    };
    if changed {
        inner.base.notify_proximity_state_changed();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;
    use std::rc::Rc;
    use std::sync::Arc;

    use chromeos_ash_s16::client_channel::{ClientChannel, ClientChannelBase};
    use chromeos_ash_s4::remote_device::RemoteDevice;
    use chromeos_ash_s8::proximity_auth::proximity_monitor_observer::ProximityMonitorObserver;
    use chromeos_ash_s8::uma::set_histograms;
    use chromium_base::metrics::Histograms;
    use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel::{
        BluetoothConnectionMetadata, ConnectionCreationDetail, ConnectionMetadata,
    };

    use super::*;

    const REMOTE_DEVICE_USER_EMAIL: &str = "example@gmail.com";
    const REMOTE_DEVICE_NAME: &str = "LGE Nexus 5";
    const RSSI_THRESHOLD: i32 = -70;
    const ROLLING_RSSI: &str = "EasyUnlock.AuthProximity.RollingRssi";

    /// `MockProximityMonitorObserver`: counts the state changes.
    #[derive(Default)]
    struct CountingObserver {
        changes: Cell<usize>,
    }

    impl ProximityMonitorObserver for CountingObserver {
        fn on_proximity_state_changed(&self) {
            self.changes.set(self.changes.get() + 1);
        }
    }

    /// `FakeClientChannel`: keeps the metadata requests in a queue, and answers
    /// them in order with [`FakeClientChannel::invoke_pending_get_connection_metadata_callback`].
    /// A pending `GetConnectionMetadata` request.
    type MetadataCallback = Box<dyn FnOnce(ConnectionMetadata)>;

    #[derive(Default)]
    struct FakeClientChannel {
        base: ClientChannelBase,
        pending: RefCell<VecDeque<MetadataCallback>>,
    }

    impl FakeClientChannel {
        fn invoke_pending_get_connection_metadata_callback(&self, metadata: ConnectionMetadata) {
            let callback = self
                .pending
                .borrow_mut()
                .pop_front()
                .expect("no pending GetConnectionMetadata request");
            callback(metadata);
        }
    }

    impl ClientChannel for FakeClientChannel {
        fn base(&self) -> &ClientChannelBase {
            &self.base
        }

        fn perform_send_message(&self, _payload: &[u8], _on_sent_callback: Box<dyn FnOnce()>) {
            panic!("the proximity monitor never sends messages");
        }

        fn perform_register_payload_file(
            &self,
            _payload_id: i64,
            _payload_files: chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel_types::PayloadFiles,
            _file_transfer_update_callback: Box<
                dyn FnMut(
                    chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel_types::FileTransferUpdate,
                ),
            >,
            _registration_result_callback: Box<dyn FnOnce(bool)>,
        ) {
            panic!("the proximity monitor never registers payload files");
        }

        fn perform_get_connection_metadata(&self, callback: Box<dyn FnOnce(ConnectionMetadata)>) {
            self.pending.borrow_mut().push_back(callback);
        }
    }

    /// The Bluetooth adapter that is always there.
    struct FakeBluetoothAdapterProvider;

    impl BluetoothAdapterProvider for FakeBluetoothAdapterProvider {
        fn is_bluetooth_supported(&self) -> bool {
            true
        }

        fn get_adapter(&self, callback: Box<dyn FnOnce(bool)>) {
            callback(true);
        }
    }

    /// The fixture of `ProximityAuthProximityMonitorImplTest`.
    struct Fixture {
        queue: TaskQueue,
        channel: Rc<FakeClientChannel>,
        observer: Rc<CountingObserver>,
        monitor: ProximityMonitorImpl,
    }

    impl Fixture {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let channel = Rc::new(FakeClientChannel::default());
            let monitor = new_monitor(&queue, &channel, REMOTE_DEVICE_NAME);
            let observer = Rc::new(CountingObserver::default());
            let observer_dyn: Rc<dyn ProximityMonitorObserver> = observer.clone();
            monitor.add_observer(&observer_dyn);
            Self {
                queue,
                channel,
                observer,
                monitor,
            }
        }

        /// `RunPendingTasks`: runs the polling iteration that is scheduled.
        fn run_pending_tasks(&self) {
            self.queue
                .fast_forward_by(TimeDelta::from_millis(POLLING_TIMEOUT_MS));
        }

        /// Answers the pending metadata request with `rssi`, after the scheduled
        /// poll has run. `None` means the connection has no Bluetooth metadata.
        fn provide_rssi(&self, rssi: Option<i32>) {
            self.run_pending_tasks();
            let bluetooth_connection_metadata =
                rssi.map(|current_rssi| BluetoothConnectionMetadata { current_rssi });
            self.channel
                .invoke_pending_get_connection_metadata_callback(ConnectionMetadata {
                    creation_details: vec![
                        ConnectionCreationDetail::REMOTE_DEVICE_USED_BACKGROUND_BLE_ADVERTISING,
                    ],
                    bluetooth_connection_metadata,
                    channel_binding_data: "channel_binding_data".to_owned(),
                });
        }
    }

    fn remote_device(name: &str) -> RemoteDeviceRef {
        RemoteDeviceRef::new(Arc::new(RemoteDevice {
            user_email: REMOTE_DEVICE_USER_EMAIL.to_owned(),
            name: name.to_owned(),
            ..Default::default()
        }))
    }

    fn new_monitor(
        queue: &TaskQueue,
        channel: &Rc<FakeClientChannel>,
        name: &str,
    ) -> ProximityMonitorImpl {
        let channel_dyn: Rc<dyn ClientChannel> = channel.clone();
        ProximityMonitorImpl::new(
            remote_device(name),
            channel_dyn,
            Rc::new(FakeBluetoothAdapterProvider),
            queue.clone(),
        )
    }

    #[test]
    fn is_unlock_allowed_never_started() {
        let fixture = Fixture::new();
        assert!(!fixture.monitor.is_unlock_allowed());
    }

    #[test]
    fn is_unlock_allowed_started_no_rssi_received_yet() {
        let fixture = Fixture::new();
        fixture.monitor.start();
        assert!(!fixture.monitor.is_unlock_allowed());
    }

    #[test]
    fn is_unlock_allowed_rssi_in_range() {
        let fixture = Fixture::new();
        fixture.monitor.start();
        fixture.provide_rssi(Some(4));
        assert!(fixture.monitor.is_unlock_allowed());
    }

    #[test]
    fn is_unlock_allowed_unknown_rssi() {
        let fixture = Fixture::new();
        fixture.monitor.start();
        fixture.provide_rssi(Some(0));
        fixture.provide_rssi(None);
        assert!(!fixture.monitor.is_unlock_allowed());
    }

    #[test]
    fn is_unlock_allowed_informs_observer_of_changes() {
        let fixture = Fixture::new();

        // Initially, the device is not in proximity.
        fixture.monitor.start();
        assert!(!fixture.monitor.is_unlock_allowed());
        assert_eq!(fixture.observer.changes.get(), 0);

        // Simulate receiving an RSSI reading in proximity.
        fixture.provide_rssi(Some(RSSI_THRESHOLD / 2));
        assert!(fixture.monitor.is_unlock_allowed());
        assert_eq!(fixture.observer.changes.get(), 1);

        // Simulate a reading indicating non-proximity.
        fixture.provide_rssi(Some(RSSI_THRESHOLD * 2));
        fixture.provide_rssi(Some(RSSI_THRESHOLD * 2));
        assert!(!fixture.monitor.is_unlock_allowed());
        assert_eq!(fixture.observer.changes.get(), 2);
    }

    #[test]
    fn is_unlock_allowed_start_then_stop() {
        let fixture = Fixture::new();
        fixture.monitor.start();
        fixture.provide_rssi(Some(0));
        assert!(fixture.monitor.is_unlock_allowed());

        fixture.monitor.stop();
        assert!(!fixture.monitor.is_unlock_allowed());
    }

    #[test]
    fn is_unlock_allowed_start_then_stop_then_start_again() {
        let fixture = Fixture::new();
        fixture.monitor.start();
        for _ in 0..5 {
            fixture.provide_rssi(Some(RSSI_THRESHOLD / 2));
        }
        assert!(fixture.monitor.is_unlock_allowed());
        fixture.monitor.stop();

        // Restarting the monitor should immediately reset the proximity state,
        // rather than building on the previous rolling average.
        fixture.monitor.start();
        fixture.provide_rssi(Some(RSSI_THRESHOLD - 1));
        assert!(!fixture.monitor.is_unlock_allowed());
    }

    #[test]
    fn is_unlock_allowed_remote_device_remains_in_proximity() {
        let fixture = Fixture::new();
        fixture.monitor.start();
        fixture.provide_rssi(Some(RSSI_THRESHOLD / 2 + 1));
        fixture.provide_rssi(Some(RSSI_THRESHOLD / 2 - 1));
        fixture.provide_rssi(Some(RSSI_THRESHOLD / 2 + 2));
        fixture.provide_rssi(Some(RSSI_THRESHOLD / 2 - 3));
        assert!(fixture.monitor.is_unlock_allowed());

        // Brief drops in RSSI should be handled by weighted averaging.
        fixture.provide_rssi(Some(RSSI_THRESHOLD - 5));
        assert!(fixture.monitor.is_unlock_allowed());
    }

    #[test]
    fn is_unlock_allowed_remote_device_leaves_proximity() {
        let fixture = Fixture::new();
        fixture.monitor.start();

        // Start with a device in proximity.
        fixture.provide_rssi(Some(0));
        assert!(fixture.monitor.is_unlock_allowed());

        // Simulate readings for the remote device leaving proximity.
        for rssi in [
            -1,
            -4,
            0,
            -10,
            -15,
            -20,
            RSSI_THRESHOLD,
            RSSI_THRESHOLD - 10,
            RSSI_THRESHOLD - 20,
            RSSI_THRESHOLD - 20,
            RSSI_THRESHOLD - 20,
            RSSI_THRESHOLD - 20,
        ] {
            fixture.provide_rssi(Some(rssi));
        }
        assert!(!fixture.monitor.is_unlock_allowed());
    }

    #[test]
    fn is_unlock_allowed_remote_device_enters_proximity() {
        let fixture = Fixture::new();
        fixture.monitor.start();

        // Start with a device out of proximity.
        fixture.provide_rssi(Some(RSSI_THRESHOLD * 2));
        assert!(!fixture.monitor.is_unlock_allowed());

        // Simulate readings for the remote device entering proximity.
        for rssi in [-15, -8, -12, -18, -7, -3, -2, 0, 0] {
            fixture.provide_rssi(Some(rssi));
        }
        assert!(fixture.monitor.is_unlock_allowed());
    }

    #[test]
    fn is_unlock_allowed_device_not_connected() {
        let fixture = Fixture::new();
        fixture.monitor.start();

        // Start with the device connected and in proximity.
        fixture.provide_rssi(Some(0));
        assert!(fixture.monitor.is_unlock_allowed());

        // Simulate it disconnecting.
        fixture.channel.notify_disconnected();
        fixture.run_pending_tasks();
        // One change for entering proximity, one for the disconnection.
        assert_eq!(fixture.observer.changes.get(), 2);
        assert!(!fixture.monitor.is_unlock_allowed());
    }

    #[test]
    fn is_unlock_allowed_connection_info_received_after_stopping() {
        let fixture = Fixture::new();
        fixture.monitor.start();
        fixture.monitor.stop();
        fixture.provide_rssi(Some(0));
        assert!(!fixture.monitor.is_unlock_allowed());
    }

    #[test]
    fn record_proximity_metrics_on_auth_success_normal_values() {
        let fixture = Fixture::new();
        fixture.monitor.start();
        fixture.provide_rssi(Some(0));
        fixture.provide_rssi(Some(-20));

        let recorded = Histograms::default();
        set_histograms(recorded.clone());
        fixture.monitor.record_proximity_metrics_on_auth_success();
        assert_eq!(recorded.samples(ROLLING_RSSI), vec![-6]);
        set_histograms(Histograms::default());
    }

    #[test]
    fn record_proximity_metrics_on_auth_success_clamped_values() {
        let fixture = Fixture::new();
        fixture.monitor.start();
        fixture.provide_rssi(Some(-99999));

        let recorded = Histograms::default();
        set_histograms(recorded.clone());
        fixture.monitor.record_proximity_metrics_on_auth_success();
        assert_eq!(recorded.samples(ROLLING_RSSI), vec![-100]);
        set_histograms(Histograms::default());
    }

    #[test]
    fn record_proximity_metrics_on_auth_success_unknown_values() {
        let fixture = Fixture::new();
        // A device without a recorded name has an empty name.
        let monitor = new_monitor(&fixture.queue, &fixture.channel, "");
        monitor.start();
        // Only the monitor under test is polled, so the one request is answered.
        fixture.run_pending_tasks();
        fixture
            .channel
            .invoke_pending_get_connection_metadata_callback(ConnectionMetadata {
                creation_details: vec![
                    ConnectionCreationDetail::REMOTE_DEVICE_USED_BACKGROUND_BLE_ADVERTISING,
                ],
                bluetooth_connection_metadata: Some(BluetoothConnectionMetadata {
                    current_rssi: 127,
                }),
                channel_binding_data: "channel_binding_data".to_owned(),
            });

        let recorded = Histograms::default();
        set_histograms(recorded.clone());
        monitor.record_proximity_metrics_on_auth_success();
        assert_eq!(recorded.samples(ROLLING_RSSI), vec![127]);
        set_histograms(Histograms::default());
    }
}
