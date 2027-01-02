// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/secure_channel/nearby_connection_broker_impl.{h,cc}`.
//!
//! `NearbyConnectionBrokerImpl` finds an endpoint with a
//! [`NearbyEndpointFinder`], requests a Nearby Connections connection to it,
//! accepts the connection, and then exchanges messages and files over it.
//!
//! Differences from the C++:
//! - The C++ factory returns a `unique_ptr`. Here the object is an `Rc`: its Mojo
//!   pipes refer to it through a `Weak`, so the caller keeps it alive.
//! - The Nearby Connections service is the generated `NearbyConnections` trait
//!   behind a `Remote`. It is shared, as the C++ `SharedRemote` is.
//! - The C++ `base::OneShotTimer` is the [`OneShotTimer`] trait. The production
//!   timer is [`TaskQueueOneShotTimer`], which posts to a `TaskQueue`.
//! - `base::Time::Now()` is the [`Now`] trait, and `base::RandUint64()` is a
//!   [`Random`]. The histograms are recorded into the [`Histograms`] given.
//! - Logging (`PA_LOG`) is not ported. It writes nothing that the code reads.
//! - The C++ closes a received file on a sequenced task runner, because closing
//!   a file may block. Here [`delete_soon`] closes each file on a background
//!   thread of its own, so the closes are not ordered. No state depends on that
//!   order.
//! - The generated `ConnectionLifecycleListener` takes its `ConnectionInfo` by
//!   value, so the null `ConnectionInfo` that the C++ checks cannot occur.
//! - A received bytes payload that is not UTF-8 is not passed to the message
//!   receiver. The generated `NearbyMessageReceiver` takes a `String`, and Mojo
//!   rejects a string that is not UTF-8 on the receiving side. The connection
//!   is not disconnected.
//! - An endpoint that the finder reports without its info fails the discovery
//!   with `kEndpointUnknown`. The finder always gives the info in the C++ too.
//! - The Mojo pipes of the broker are made with [`pipe`] on the queue given.
//!
//! # Panics
//!
//! The `CHECK`s of the C++ are `assert!`s, and the `NOTREACHED`s are
//! `unreachable!`s. Each is named in the function where it is.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::fmt;
use std::rc::{Rc, Weak};

use chrome_browser_s14::nearby_connection_broker::{
    NearbyConnectionBroker, NearbyConnectionBrokerImpl as BrokerHooks,
    NearbyConnectionBrokerPipes,
};
use chrome_browser_s23::nearby_endpoint_finder::NearbyEndpointFinder;
use chromeos_ash_s41::util_histogram_util::{
    log_file_action, log_file_transfer_result, log_message_action, record_accept_connection_result,
    record_disconnect_from_endpoint_result, record_nearby_disconnection,
    record_register_payload_files_result, record_request_connection_result,
    record_send_payload_result, FileAction, FileTransferResult, MessageAction,
    NearbyDisconnectionReason,
};
use chromium_base::metrics::Histograms;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Time, TimeDelta};
use chromium_base::token::Random;
use chromium_mojom::bindings::{pipe, PendingRemote, Receiver, Remote};
use chromium_mojom::chromeos::ash::services::nearby::public::mojom::nearby_connections::{
    ConnectionLifecycleListener, NearbyConnections, PayloadListener,
};
use chromium_mojom::chromeos::ash::services::nearby::public::mojom::nearby_connections_types::{
    BytesPayload, ConnectionInfo, ConnectionOptions, DiscoveredEndpointInfo, Medium,
    MediumSelection, Payload, PayloadContent, PayloadStatus, PayloadTransferUpdate, Status,
};
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::nearby_connector::{
    kServiceId, NearbyConnectionStep, NearbyConnectionStepResult, NearbyFilePayloadHandler,
    NearbyMessageSender,
};
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel_types::{
    FilePayloadListener, FileTransferStatus, FileTransferUpdate, PayloadFiles,
};

use crate::in_memory_memory_bank::Now;

/// `kConnectionStatusChangeTimeout`.
const CONNECTION_STATUS_CHANGE_TIMEOUT: TimeDelta = TimeDelta::from_secs(10);

/// `kWebRtcUpgradeDelay`: the time within which a WebRTC upgrade is expected.
const WEBRTC_UPGRADE_DELAY: TimeDelta = TimeDelta::from_secs(30);

/// `kKeepAliveInterval`.
const KEEP_ALIVE_INTERVAL: TimeDelta = TimeDelta::from_secs(25);

/// `kKeepAliveTimeout`.
const KEEP_ALIVE_TIMEOUT: TimeDelta = TimeDelta::from_minutes(10);

/// `kMaxReceivedPayloadSize`: the upper bound on an incoming bytes payload.
const MAX_RECEIVED_PAYLOAD_SIZE: usize = 1024 * 1024;

/// `MultiDevice.SecureChannel.Nearby.ConnectionMedium`.
const CONNECTION_MEDIUM_HISTOGRAM: &str = "MultiDevice.SecureChannel.Nearby.ConnectionMedium";

/// `MultiDevice.SecureChannel.Nearby.WebRtcUpgradeDuration`.
const WEBRTC_UPGRADE_DURATION_HISTOGRAM: &str =
    "MultiDevice.SecureChannel.Nearby.WebRtcUpgradeDuration";

/// `MultiDevice.SecureChannel.Nearby.SendMessageResult`.
const SEND_MESSAGE_RESULT_HISTOGRAM: &str = "MultiDevice.SecureChannel.Nearby.SendMessageResult";

/// `ConnectionMedium`. The numbers are used by metrics and must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ConnectionMedium {
    /// `kConnectedViaBluetooth`.
    ConnectedViaBluetooth = 0,
    /// `kUpgradedToWebRtc`.
    UpgradedToWebRtc = 1,
    /// `kDisconnectedInUnder30Seconds`. Also `kMaxValue`.
    DisconnectedInUnder30Seconds = 2,
}

/// `RecordConnectionMediumMetric()`.
fn record_connection_medium_metric(histograms: &Histograms, medium: ConnectionMedium) {
    histograms.record(CONNECTION_MEDIUM_HISTOGRAM, medium as i64);
}

/// `RecordWebRtcUpgradeDuration()`: `base::UmaHistogramCustomTimes` records
/// milliseconds. The bounds and the bucket count of the C++ are not kept, since
/// a histogram's buckets are set by its definition.
fn record_web_rtc_upgrade_duration(histograms: &Histograms, duration: TimeDelta) {
    histograms.record(WEBRTC_UPGRADE_DURATION_HISTOGRAM, duration.in_millis());
}

/// `ConvertStatusToStepResult()`.
///
/// # Panics
///
/// Panics on `kNextValue`, which is `NOTREACHED()` in the C++.
fn convert_status_to_step_result(status: Status) -> NearbyConnectionStepResult {
    match status {
        Status::kError => NearbyConnectionStepResult::kError,
        Status::kOutOfOrderApiCall => NearbyConnectionStepResult::kOutOfOrderApiCall,
        Status::kAlreadyHaveActiveStrategy => {
            NearbyConnectionStepResult::kAlreadyHaveActiveStrategy
        }
        Status::kAlreadyAdvertising => NearbyConnectionStepResult::kAlreadyAdvertising,
        Status::kAlreadyDiscovering => NearbyConnectionStepResult::kAlreadyDiscovering,
        Status::kEndpointIOError => NearbyConnectionStepResult::kEndpointIOError,
        Status::kEndpointUnknown => NearbyConnectionStepResult::kEndpointUnknown,
        Status::kConnectionRejected => NearbyConnectionStepResult::kConnectionRejected,
        Status::kAlreadyConnectedToEndpoint => {
            NearbyConnectionStepResult::kAlreadyConnectedToEndpoint
        }
        Status::kNotConnectedToEndpoint => NearbyConnectionStepResult::kNotConnectedToEndpoint,
        Status::kBluetoothError => NearbyConnectionStepResult::kBluetoothError,
        Status::kBleError => NearbyConnectionStepResult::kBleError,
        Status::kWifiLanError => NearbyConnectionStepResult::kWifiLanError,
        Status::kPayloadUnknown => NearbyConnectionStepResult::kPayloadUnknown,
        Status::kAlreadyListening => NearbyConnectionStepResult::kAlreadyAdvertising,
        Status::kReset => NearbyConnectionStepResult::kReset,
        Status::kTimeout => NearbyConnectionStepResult::kTimeout,
        Status::kUnknown => NearbyConnectionStepResult::kUnknown,
        Status::kSuccess => NearbyConnectionStepResult::kSuccess,
        // NOTREACHED(): kNextValue is a marker, not a status.
        Status::kNextValue => unreachable!("kNextValue is not a status"),
    }
}

/// `task_runner_->DeleteSoon(FROM_HERE, file)`: closes a received file on a
/// background thread, because closing a file may block. A thread is started for
/// each file. If no thread can start, the file is dropped here.
fn delete_soon<T: Send + 'static>(file: T) {
    let _ = std::thread::Builder::new()
        .name("nearby-file-close".to_owned())
        .spawn(move || drop(file));
}

/// `ConvertFileTransferStatus()`.
fn convert_file_transfer_status(status: PayloadStatus) -> FileTransferStatus {
    match status {
        PayloadStatus::kSuccess => FileTransferStatus::kSuccess,
        PayloadStatus::kFailure => FileTransferStatus::kFailure,
        PayloadStatus::kInProgress => FileTransferStatus::kInProgress,
        PayloadStatus::kCanceled => FileTransferStatus::kCanceled,
    }
}

/// `NearbyConnectionBrokerImpl::ConnectionStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ConnectionStatus {
    Uninitialized,
    DiscoveringEndpoint,
    RequestingConnection,
    AcceptingConnection,
    WaitingForConnectionToBeAcceptedByRemoteDevice,
    Connected,
    Disconnecting,
    Disconnected,
}

/// `operator<<` of `ConnectionStatus`: the text the C++ writes to the log.
impl fmt::Display for ConnectionStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::Uninitialized => "[Uninitialized]",
            Self::DiscoveringEndpoint => "[Discovering endpoint]",
            Self::RequestingConnection => "[Requesting connection]",
            Self::AcceptingConnection => "[Accepting connection]",
            Self::WaitingForConnectionToBeAcceptedByRemoteDevice => {
                "[Waiting for connection to be accepted]"
            }
            Self::Connected => "[Connected]",
            Self::Disconnecting => "[Disconnecting]",
            Self::Disconnected => "[Disconnected]",
        };
        f.write_str(text)
    }
}

/// The one-shot timer of the C++ `base::OneShotTimer`.
pub trait OneShotTimer {
    /// `Start()`: runs `callback` once after `delay`. Replaces a running start.
    fn start(&self, delay: TimeDelta, callback: Box<dyn FnOnce()>);
    /// `Stop()`: the callback does not run. Does nothing if it is not running.
    fn stop(&self);
    /// `IsRunning()`.
    fn is_running(&self) -> bool;
}

/// A [`OneShotTimer`] that posts its callback to a [`TaskQueue`].
pub struct TaskQueueOneShotTimer {
    queue: TaskQueue,
    task: Cell<Option<TaskId>>,
}

impl TaskQueueOneShotTimer {
    /// Creates a timer that is not running.
    pub fn new(queue: TaskQueue) -> Self {
        Self {
            queue,
            task: Cell::new(None),
        }
    }
}

impl OneShotTimer for TaskQueueOneShotTimer {
    fn start(&self, delay: TimeDelta, callback: Box<dyn FnOnce()>) {
        self.stop();
        let id = self.queue.post_delayed(delay, callback);
        self.task.set(Some(id));
    }

    fn stop(&self) {
        if let Some(id) = self.task.take() {
            self.queue.cancel(id);
        }
    }

    fn is_running(&self) -> bool {
        self.task.get().is_some_and(|id| self.queue.is_pending(id))
    }
}

/// The arguments of [`NearbyConnectionBrokerImpl::new`] and of the factory.
pub struct NearbyConnectionBrokerArgs {
    /// The 6-byte Bluetooth address of the remote device.
    pub bluetooth_public_address: Vec<u8>,
    /// The EID that the endpoint finder uses.
    pub eid: Vec<u8>,
    /// The Mojo ends of the base class.
    pub pipes: NearbyConnectionBrokerPipes,
    /// The Nearby Connections service, which the broker shares.
    pub nearby_connections: Rc<Remote<dyn NearbyConnections>>,
    /// `on_connected_callback`.
    pub on_connected_callback: Box<dyn FnOnce()>,
    /// `on_disconnected_callback`.
    pub on_disconnected_callback: Box<dyn FnOnce()>,
    /// The timer of the status changes.
    pub timer: Box<dyn OneShotTimer>,
    /// The queue that the Mojo pipes of the broker are made on.
    pub queue: TaskQueue,
    /// `base::Time::Now()`.
    pub clock: Box<dyn Now>,
    /// `base::RandUint64()`.
    pub random: Box<dyn Random>,
    /// Where the metrics are recorded.
    pub histograms: Histograms,
}

/// Passes the calls of a `ConnectionLifecycleListener` pipe to the broker, while
/// the broker is alive.
struct LifecycleListenerTarget(Weak<NearbyConnectionBrokerImpl>);

impl ConnectionLifecycleListener for LifecycleListenerTarget {
    fn on_connection_initiated(&self, endpoint_id: String, info: ConnectionInfo) {
        if let Some(broker) = self.0.upgrade() {
            broker.on_connection_initiated(&endpoint_id, info);
        }
    }

    fn on_connection_accepted(&self, endpoint_id: String) {
        if let Some(broker) = self.0.upgrade() {
            broker.on_connection_accepted(&endpoint_id);
        }
    }

    fn on_connection_rejected(&self, endpoint_id: String, status: Status) {
        if let Some(broker) = self.0.upgrade() {
            broker.on_connection_rejected(&endpoint_id, status);
        }
    }

    fn on_disconnected(&self, endpoint_id: String) {
        if let Some(broker) = self.0.upgrade() {
            broker.on_disconnected(&endpoint_id);
        }
    }

    fn on_bandwidth_changed(&self, endpoint_id: String, medium: Medium) {
        if let Some(broker) = self.0.upgrade() {
            broker.on_bandwidth_changed(&endpoint_id, medium);
        }
    }
}

/// Passes the calls of a `PayloadListener` pipe to the broker, while the broker
/// is alive.
struct PayloadListenerTarget(Weak<NearbyConnectionBrokerImpl>);

impl PayloadListener for PayloadListenerTarget {
    fn on_payload_received(&self, endpoint_id: String, payload: Payload) {
        if let Some(broker) = self.0.upgrade() {
            broker.on_payload_received(&endpoint_id, payload);
        }
    }

    fn on_payload_transfer_update(&self, endpoint_id: String, update: PayloadTransferUpdate) {
        if let Some(broker) = self.0.upgrade() {
            broker.on_payload_transfer_update(&endpoint_id, update);
        }
    }
}

/// `NearbyConnectionBrokerImpl`: a [`NearbyConnectionBroker`] that finds an
/// endpoint and connects to it through Nearby Connections.
pub struct NearbyConnectionBrokerImpl {
    base: NearbyConnectionBroker,
    /// This object, for the callbacks and the Mojo targets.
    this: Weak<Self>,
    nearby_connections: Rc<Remote<dyn NearbyConnections>>,
    timer: Box<dyn OneShotTimer>,
    queue: TaskQueue,
    clock: Box<dyn Now>,
    random: Box<dyn Random>,
    histograms: Histograms,
    connection_lifecycle_listener_receiver:
        RefCell<Option<Receiver<dyn ConnectionLifecycleListener>>>,
    payload_listener_receiver: RefCell<Option<Receiver<dyn PayloadListener>>>,
    connection_status: Cell<ConnectionStatus>,
    /// Empty until `on_endpoint_discovered`.
    remote_endpoint_id: RefCell<String>,
    /// Becomes true when the WebRTC upgrade occurs.
    has_upgraded_to_webrtc: Cell<bool>,
    /// Whether the metric for a disconnection before the WebRTC upgrade was
    /// logged.
    has_recorded_no_webrtc_metric: Cell<bool>,
    /// True from `on_connection_initiated` until `on_disconnected`.
    need_to_disconnect_endpoint: Cell<bool>,
    /// Null until `on_connection_accepted`.
    time_when_connection_accepted: Cell<Time>,
    has_disconnect_reason_been_logged: Cell<bool>,
    /// The listeners of the file payloads, by payload ID. Ordered by the ID.
    file_payload_listeners: RefCell<BTreeMap<i64, Remote<dyn FilePayloadListener>>>,
}

impl NearbyConnectionBrokerImpl {
    /// The constructor of the C++ class, which the factory calls. Starts the
    /// discovery of the endpoint.
    pub fn new(
        endpoint_finder: &mut dyn NearbyEndpointFinder,
        args: NearbyConnectionBrokerArgs,
    ) -> Rc<Self> {
        let NearbyConnectionBrokerArgs {
            bluetooth_public_address,
            eid,
            pipes,
            nearby_connections,
            on_connected_callback,
            on_disconnected_callback,
            timer,
            queue,
            clock,
            random,
            histograms,
        } = args;
        let broker = Rc::new_cyclic(|this: &Weak<Self>| {
            let base = NearbyConnectionBroker::new(
                this,
                &bluetooth_public_address,
                pipes,
                on_connected_callback,
                on_disconnected_callback,
            );
            Self {
                base,
                this: this.clone(),
                nearby_connections,
                timer,
                queue,
                clock,
                random,
                histograms,
                connection_lifecycle_listener_receiver: RefCell::new(None),
                payload_listener_receiver: RefCell::new(None),
                connection_status: Cell::new(ConnectionStatus::Uninitialized),
                remote_endpoint_id: RefCell::new(String::new()),
                has_upgraded_to_webrtc: Cell::new(false),
                has_recorded_no_webrtc_metric: Cell::new(false),
                need_to_disconnect_endpoint: Cell::new(false),
                time_when_connection_accepted: Cell::new(Time::default()),
                has_disconnect_reason_been_logged: Cell::new(false),
                file_payload_listeners: RefCell::new(BTreeMap::new()),
            }
        });
        broker.transition_to_status(ConnectionStatus::DiscoveringEndpoint);
        broker.base.notify_connection_state_changed(
            NearbyConnectionStep::kDiscoveringEndpointStarted,
            NearbyConnectionStepResult::kSuccess,
        );

        let on_found = {
            let this = broker.this.clone();
            Box::new(
                move |endpoint_id: &str, info: Option<DiscoveredEndpointInfo>| {
                    if let Some(broker) = this.upgrade() {
                        broker.on_endpoint_discovered(endpoint_id.to_string(), info);
                    }
                },
            )
        };
        let on_failure = {
            let this = broker.this.clone();
            Box::new(move |status: Status| {
                if let Some(broker) = this.upgrade() {
                    broker.on_discovery_failure(status);
                }
            })
        };
        endpoint_finder.find_endpoint(bluetooth_public_address, eid, on_found, on_failure);
        broker
    }

    /// `TransitionToStatus()`: sets the status and restarts the timeout of the
    /// status change, unless the status is final.
    fn transition_to_status(&self, connection_status: ConnectionStatus) {
        self.connection_status.set(connection_status);

        self.timer.stop();

        // The connected and disconnected states do not expect any further state
        // changes.
        if matches!(
            connection_status,
            ConnectionStatus::Connected | ConnectionStatus::Disconnected
        ) {
            return;
        }

        // If the state does not change within the timeout, give up.
        let this = self.this.clone();
        self.timer.start(
            CONNECTION_STATUS_CHANGE_TIMEOUT,
            Box::new(move || {
                if let Some(broker) = this.upgrade() {
                    broker.on_connection_status_change_timeout();
                }
            }),
        );
    }

    /// `Disconnect()`: records the reason once, then ends the connection. The
    /// endpoint is disconnected first when the connection was requested or made.
    fn disconnect(&self, reason: NearbyDisconnectionReason) {
        // Only log a single disconnection reason per connection attempt. Edge cases
        // can cause this function to be invoked multiple times.
        if !self.has_disconnect_reason_been_logged.get() {
            self.has_disconnect_reason_been_logged.set(true);
            record_nearby_disconnection(&self.histograms, reason);
        }

        let accepted = self.time_when_connection_accepted.get();
        if !self.has_recorded_no_webrtc_metric.get()
            && !self.has_upgraded_to_webrtc.get()
            && !accepted.is_null()
            && (self.clock.now() - accepted) < WEBRTC_UPGRADE_DELAY
        {
            self.has_recorded_no_webrtc_metric.set(true);
            record_connection_medium_metric(
                &self.histograms,
                ConnectionMedium::DisconnectedInUnder30Seconds,
            );
        }

        if !self.need_to_disconnect_endpoint.get() {
            self.transition_to_disconnected_and_invoke_callback();
            return;
        }

        if self.connection_status.get() == ConnectionStatus::Disconnecting {
            return;
        }

        self.transition_to_status(ConnectionStatus::Disconnecting);
        self.base.notify_connection_state_changed(
            NearbyConnectionStep::kDisconnectionStarted,
            NearbyConnectionStepResult::kSuccess,
        );
        let endpoint_id = self.remote_endpoint_id.borrow().clone();
        let this = self.this.clone();
        self.nearby_connections.call(move |nearby| {
            nearby.disconnect_from_endpoint(
                kServiceId.to_string(),
                endpoint_id,
                Box::new(move |status| {
                    if let Some(broker) = this.upgrade() {
                        broker.on_disconnect_from_endpoint_result(status);
                    }
                }),
            );
        });
    }

    /// `TransitionToDisconnectedAndInvokeCallback()`.
    fn transition_to_disconnected_and_invoke_callback(&self) {
        if self.connection_status.get() == ConnectionStatus::Disconnected {
            return;
        }

        self.transition_to_status(ConnectionStatus::Disconnected);
        self.base.notify_connection_state_changed(
            NearbyConnectionStep::kDisconnectionFinished,
            NearbyConnectionStepResult::kSuccess,
        );
        self.clean_up_pending_file_transfers();
        self.base.invoke_disconnected_callback();
    }

    /// `OnEndpointDiscovered()`.
    ///
    /// # Panics
    ///
    /// Panics if the status is not `DiscoveringEndpoint`, or if the endpoint ID
    /// is empty: the C++ `CHECK`s.
    fn on_endpoint_discovered(&self, endpoint_id: String, info: Option<DiscoveredEndpointInfo>) {
        assert_eq!(
            self.connection_status.get(),
            ConnectionStatus::DiscoveringEndpoint
        );
        // The endpoint finder always gives the info with the endpoint. Without it,
        // the discovery fails with an unknown endpoint.
        let Some(info) = info else {
            self.on_discovery_failure(Status::kEndpointUnknown);
            return;
        };
        self.base.notify_connection_state_changed(
            NearbyConnectionStep::kDiscoveringEndpointEnded,
            NearbyConnectionStepResult::kSuccess,
        );

        assert!(!endpoint_id.is_empty());
        *self.remote_endpoint_id.borrow_mut() = endpoint_id.clone();
        self.transition_to_status(ConnectionStatus::RequestingConnection);
        self.base.notify_connection_state_changed(
            NearbyConnectionStep::kRequestingConnectionStarted,
            NearbyConnectionStepResult::kSuccess,
        );

        let (remote, receiver) = pipe::<dyn ConnectionLifecycleListener>(&self.queue);
        let receiver = receiver.bind(Rc::new(LifecycleListenerTarget(self.this.clone())));
        let previous = self
            .connection_lifecycle_listener_receiver
            .replace(Some(receiver));
        drop(previous);

        let options = ConnectionOptions {
            allowed_mediums: MediumSelection {
                bluetooth: true,
                ble: false,
                web_rtc: true,
                wifi_lan: false,
                wifi_direct: false,
            },
            remote_bluetooth_mac_address: None,
            keep_alive_interval: Some(KEEP_ALIVE_INTERVAL),
            keep_alive_timeout: Some(KEEP_ALIVE_TIMEOUT),
        };
        let this = self.this.clone();
        self.nearby_connections.call(move |nearby| {
            nearby.request_connection(
                kServiceId.to_string(),
                info.endpoint_info,
                endpoint_id,
                options,
                remote,
                Box::new(move |status| {
                    if let Some(broker) = this.upgrade() {
                        broker.on_request_connection_result(status);
                    }
                }),
            );
        });
    }

    /// `OnDiscoveryFailure()`.
    ///
    /// # Panics
    ///
    /// Panics if the status is not `DiscoveringEndpoint`: the C++ `CHECK`.
    fn on_discovery_failure(&self, status: Status) {
        assert_eq!(
            self.connection_status.get(),
            ConnectionStatus::DiscoveringEndpoint
        );
        self.base.notify_connection_state_changed(
            NearbyConnectionStep::kDiscoveringEndpointEnded,
            convert_status_to_step_result(status),
        );
        self.disconnect(NearbyDisconnectionReason::FailedDiscovery);
    }

    /// `OnRequestConnectionResult()`.
    fn on_request_connection_result(&self, status: Status) {
        record_request_connection_result(&self.histograms, status);

        // In the success case, on_connection_initiated is expected to be called to
        // continue the flow, so nothing else needs to be done here.
        if status == Status::kSuccess {
            self.base.notify_connection_state_changed(
                NearbyConnectionStep::kRequestingConnectionEnded,
                NearbyConnectionStepResult::kSuccess,
            );
            return;
        }

        // on_discovery_failure may run after a status change timeout. Then the
        // failed step was already recorded as a timeout.
        if self.connection_status.get() != ConnectionStatus::Disconnecting {
            self.base.notify_connection_state_changed(
                NearbyConnectionStep::kRequestingConnectionEnded,
                convert_status_to_step_result(status),
            );
        }
        self.disconnect(NearbyDisconnectionReason::FailedRequestingConnection);
    }

    /// `OnAcceptConnectionResult()`.
    fn on_accept_connection_result(&self, status: Status) {
        record_accept_connection_result(&self.histograms, status);

        if status == Status::kSuccess {
            // By now the connection may already have passed the accepting step, for
            // example if it was accepted. Only move on while it is still accepting,
            // so that a valid connection is not disconnected.
            if self.connection_status.get() == ConnectionStatus::AcceptingConnection {
                self.base.notify_connection_state_changed(
                    NearbyConnectionStep::kAcceptingConnectionFinished,
                    NearbyConnectionStepResult::kSuccess,
                );
                self.transition_to_status(
                    ConnectionStatus::WaitingForConnectionToBeAcceptedByRemoteDevice,
                );
                self.base.notify_connection_state_changed(
                    NearbyConnectionStep::kWaitingForConnectionToBeAcceptedByRemoteDeviceStarted,
                    NearbyConnectionStepResult::kSuccess,
                );
            }
            return;
        }

        if self.connection_status.get() == ConnectionStatus::AcceptingConnection {
            self.base.notify_connection_state_changed(
                NearbyConnectionStep::kAcceptingConnectionFinished,
                convert_status_to_step_result(status),
            );
        }
        self.disconnect(NearbyDisconnectionReason::FailedAcceptingConnection);
    }

    /// `OnSendPayloadResult()`.
    fn on_send_payload_result(&self, callback: Box<dyn FnOnce(bool)>, status: Status) {
        record_send_payload_result(&self.histograms, status);

        let success = status == Status::kSuccess;
        callback(success);

        self.histograms
            .record(SEND_MESSAGE_RESULT_HISTOGRAM, i64::from(success));

        if success {
            return;
        }

        self.disconnect(NearbyDisconnectionReason::SendMessageFailed);
    }

    /// `OnDisconnectFromEndpointResult()`.
    fn on_disconnect_from_endpoint_result(&self, status: Status) {
        record_disconnect_from_endpoint_result(&self.histograms, status);

        // If the disconnection was successful, wait for on_disconnected.
        if status == Status::kSuccess {
            return;
        }

        self.need_to_disconnect_endpoint.set(false);
        self.disconnect(NearbyDisconnectionReason::DisconnectionRequestedByClient);
    }

    /// `OnConnectionStatusChangeTimeout()`.
    ///
    /// # Panics
    ///
    /// Panics on a status that has no timeout, which is `NOTREACHED()` in the C++.
    fn on_connection_status_change_timeout(&self) {
        if self.connection_status.get() == ConnectionStatus::Disconnecting {
            self.transition_to_disconnected_and_invoke_callback();
            return;
        }

        // If there is a timeout requesting a connection, still try to disconnect
        // from the endpoint: it may have been about to connect.
        if self.connection_status.get() == ConnectionStatus::RequestingConnection {
            self.need_to_disconnect_endpoint.set(true);
        }

        let (reason, step) = match self.connection_status.get() {
            ConnectionStatus::DiscoveringEndpoint => (
                NearbyDisconnectionReason::TimeoutDuringDiscovery,
                NearbyConnectionStep::kDiscoveringEndpointEnded,
            ),
            ConnectionStatus::RequestingConnection => (
                NearbyDisconnectionReason::TimeoutDuringRequestConnection,
                NearbyConnectionStep::kRequestingConnectionEnded,
            ),
            ConnectionStatus::AcceptingConnection => (
                NearbyDisconnectionReason::TimeoutDuringAcceptConnection,
                NearbyConnectionStep::kAcceptingConnectionFinished,
            ),
            ConnectionStatus::WaitingForConnectionToBeAcceptedByRemoteDevice => (
                NearbyDisconnectionReason::TimeoutWaitingForConnectionAccepted,
                NearbyConnectionStep::kWaitingForConnectionToBeAcceptedByRemoteDeviceEnded,
            ),
            // NOTREACHED(): a status without a timeout.
            other => unreachable!("unexpected timeout with connection status {other}"),
        };
        self.base.notify_connection_state_changed(
            step,
            NearbyConnectionStepResult::kTimeoutTransitionState,
        );
        self.disconnect(reason);
    }

    /// `OnPayloadFileRegistered()`.
    fn on_payload_file_registered(
        &self,
        payload_id: i64,
        listener: PendingRemote<dyn FilePayloadListener>,
        callback: Box<dyn FnOnce(bool)>,
        status: Status,
    ) {
        let success = status == Status::kSuccess;
        if success {
            let listener_remote = listener.bind();
            let this = self.this.clone();
            listener_remote.set_disconnect_handler(move || {
                if let Some(broker) = this.upgrade() {
                    broker.on_file_payload_listener_disconnect(payload_id);
                }
            });
            // As flat_map::emplace: an existing entry is kept, and the new listener is
            // dropped with the end of this scope.
            self.file_payload_listeners
                .borrow_mut()
                .entry(payload_id)
                .or_insert(listener_remote);
        }
        callback(success);
        record_register_payload_files_result(&self.histograms, status);
    }

    /// `OnFilePayloadListenerDisconnect()`.
    fn on_file_payload_listener_disconnect(&self, payload_id: i64) {
        // Dropped after the borrow ends, as closing a pipe may run code.
        let removed = self.file_payload_listeners.borrow_mut().remove(&payload_id);
        drop(removed);
    }

    /// `CleanUpPendingFileTransfers()`: cancels every file transfer that is still
    /// registered, then forgets them.
    fn clean_up_pending_file_transfers(&self) {
        let listeners = std::mem::take(&mut *self.file_payload_listeners.borrow_mut());
        for (payload_id, listener) in &listeners {
            let payload_id = *payload_id;
            listener.call(move |listener| {
                listener.on_file_transfer_update(FileTransferUpdate {
                    payload_id,
                    status: FileTransferStatus::kCanceled,
                    total_bytes: 0,
                    bytes_transferred: 0,
                });
            });
            log_file_transfer_result(&self.histograms, FileTransferResult::FileTransferCanceled);
        }
        drop(listeners);
    }

    /// `OnConnectionInitiated()`.
    fn on_connection_initiated(&self, endpoint_id: &str, info: ConnectionInfo) {
        if *self.remote_endpoint_id.borrow() != endpoint_id {
            return;
        }

        // Ignore it if the connection is no longer being requested.
        if self.connection_status.get() != ConnectionStatus::RequestingConnection {
            return;
        }

        if info.is_incoming_connection
            || info.authentication_token.is_empty()
            || info.raw_authentication_token.is_empty()
        {
            self.base.notify_connection_state_changed(
                NearbyConnectionStep::kRequestingConnectionEnded,
                NearbyConnectionStepResult::kConnectionRejected,
            );
            let remote_endpoint_id = self.remote_endpoint_id.borrow().clone();
            self.nearby_connections.call(move |nearby| {
                nearby.reject_connection(
                    kServiceId.to_string(),
                    remote_endpoint_id,
                    Box::new(|_status| {}),
                );
            });
            self.disconnect(NearbyDisconnectionReason::ConnectionRejected);
            return;
        }

        self.transition_to_status(ConnectionStatus::AcceptingConnection);
        self.base.notify_connection_state_changed(
            NearbyConnectionStep::kAcceptingConnectionStarted,
            NearbyConnectionStepResult::kSuccess,
        );
        self.need_to_disconnect_endpoint.set(true);

        let (remote, receiver) = pipe::<dyn PayloadListener>(&self.queue);
        let receiver = receiver.bind(Rc::new(PayloadListenerTarget(self.this.clone())));
        let previous = self.payload_listener_receiver.replace(Some(receiver));
        drop(previous);

        let remote_endpoint_id = self.remote_endpoint_id.borrow().clone();
        let this = self.this.clone();
        self.nearby_connections.call(move |nearby| {
            nearby.accept_connection(
                kServiceId.to_string(),
                remote_endpoint_id,
                remote,
                Box::new(move |status| {
                    if let Some(broker) = this.upgrade() {
                        broker.on_accept_connection_result(status);
                    }
                }),
            );
        });
    }

    /// `OnConnectionAccepted()`.
    fn on_connection_accepted(&self, endpoint_id: &str) {
        if *self.remote_endpoint_id.borrow() != endpoint_id {
            return;
        }

        // A DCHECK in the C++, which is a `debug_assert!` here.
        debug_assert!(matches!(
            self.connection_status.get(),
            ConnectionStatus::AcceptingConnection
                | ConnectionStatus::WaitingForConnectionToBeAcceptedByRemoteDevice
        ));
        match self.connection_status.get() {
            ConnectionStatus::AcceptingConnection => {
                self.base.notify_connection_state_changed(
                    NearbyConnectionStep::kAcceptingConnectionFinished,
                    NearbyConnectionStepResult::kSuccess,
                );
            }
            ConnectionStatus::WaitingForConnectionToBeAcceptedByRemoteDevice => {
                self.base.notify_connection_state_changed(
                    NearbyConnectionStep::kWaitingForConnectionToBeAcceptedByRemoteDeviceEnded,
                    NearbyConnectionStepResult::kSuccess,
                );
            }
            _ => {}
        }
        self.transition_to_status(ConnectionStatus::Connected);
        self.base.notify_connection_state_changed(
            NearbyConnectionStep::kConnected,
            NearbyConnectionStepResult::kSuccess,
        );
        record_connection_medium_metric(&self.histograms, ConnectionMedium::ConnectedViaBluetooth);
        self.time_when_connection_accepted.set(self.clock.now());

        self.base.notify_connected();
    }

    /// `OnConnectionRejected()`.
    ///
    /// # Panics
    ///
    /// Panics on a status that has no rejection step, which is `NOTREACHED()`
    /// in the C++.
    fn on_connection_rejected(&self, endpoint_id: &str, _status: Status) {
        if *self.remote_endpoint_id.borrow() != endpoint_id {
            return;
        }

        // A rejection while disconnecting counts as a successful disconnection.
        if self.connection_status.get() == ConnectionStatus::Disconnecting {
            self.need_to_disconnect_endpoint.set(false);
            self.disconnect(NearbyDisconnectionReason::DisconnectionRequestedByClient);
            return;
        }

        let step = match self.connection_status.get() {
            ConnectionStatus::DiscoveringEndpoint => {
                NearbyConnectionStep::kDiscoveringEndpointEnded
            }
            ConnectionStatus::RequestingConnection => {
                NearbyConnectionStep::kRequestingConnectionEnded
            }
            ConnectionStatus::AcceptingConnection => {
                NearbyConnectionStep::kAcceptingConnectionFinished
            }
            ConnectionStatus::WaitingForConnectionToBeAcceptedByRemoteDevice => {
                NearbyConnectionStep::kWaitingForConnectionToBeAcceptedByRemoteDeviceEnded
            }
            // NOTREACHED(): a status that cannot be rejected.
            other => unreachable!("unexpected connection status when rejected: {other}"),
        };
        self.base
            .notify_connection_state_changed(step, NearbyConnectionStepResult::kConnectionRejected);
        self.disconnect(NearbyDisconnectionReason::ConnectionRejected);
    }

    /// `OnDisconnected()`.
    fn on_disconnected(&self, endpoint_id: &str) {
        if *self.remote_endpoint_id.borrow() != endpoint_id {
            return;
        }

        self.need_to_disconnect_endpoint.set(false);
        self.disconnect(NearbyDisconnectionReason::ConnectionLost);
    }

    /// `OnBandwidthChanged()`.
    ///
    /// # Panics
    ///
    /// Panics if the connection was never accepted: the C++ `CHECK`.
    fn on_bandwidth_changed(&self, endpoint_id: &str, medium: Medium) {
        if *self.remote_endpoint_id.borrow() != endpoint_id {
            return;
        }

        if medium == Medium::kWebRtc {
            self.has_upgraded_to_webrtc.set(true);
            record_connection_medium_metric(&self.histograms, ConnectionMedium::UpgradedToWebRtc);
            self.base.notify_connection_state_changed(
                NearbyConnectionStep::kUpgradedToWebRtc,
                NearbyConnectionStepResult::kSuccess,
            );
            let accepted = self.time_when_connection_accepted.get();
            assert!(!accepted.is_null());
            let duration = self.clock.now() - accepted;
            record_web_rtc_upgrade_duration(&self.histograms, duration);
        }
    }

    /// `OnPayloadReceived()`.
    fn on_payload_received(&self, endpoint_id: &str, payload: Payload) {
        if *self.remote_endpoint_id.borrow() != endpoint_id {
            return;
        }

        if self.connection_status.get() != ConnectionStatus::Connected {
            // A received file is closed on the background thread, as below.
            if let PayloadContent::File(file) = payload.content {
                delete_soon(file.file);
            }
            return;
        }

        match payload.content {
            PayloadContent::Bytes(BytesPayload { bytes }) => {
                // An upper bound on an untrusted payload, to limit memory use.
                if bytes.len() > MAX_RECEIVED_PAYLOAD_SIZE {
                    self.disconnect(NearbyDisconnectionReason::ConnectionRejected);
                    return;
                }

                // The message receiver takes text, and Mojo rejects text that is not
                // UTF-8 on its side. Such a message is not passed on.
                if let Ok(message) = String::from_utf8(bytes) {
                    self.notify_message_received(&message);
                    log_message_action(&self.histograms, MessageAction::MessageReceived);
                }
            }
            PayloadContent::File(file) => {
                if self
                    .file_payload_listeners
                    .borrow()
                    .contains_key(&payload.id)
                {
                    log_file_action(&self.histograms, FileAction::RegisteredFileReceived);
                } else {
                    log_file_action(&self.histograms, FileAction::UnexpectedFileReceived);
                    self.disconnect(NearbyDisconnectionReason::ReceivedUnregisteredFilePayload);
                }
                // The broker does not use the file: it is closed in the background.
                delete_soon(file.file);
            }
        }
    }

    /// `NotifyMessageReceived()` of the base, with the message already checked.
    fn notify_message_received(&self, message: &str) {
        self.base.notify_message_received(message);
    }

    /// `OnPayloadTransferUpdate()`.
    fn on_payload_transfer_update(&self, endpoint_id: &str, update: PayloadTransferUpdate) {
        if *self.remote_endpoint_id.borrow() != endpoint_id {
            return;
        }

        {
            let listeners = self.file_payload_listeners.borrow();
            let Some(listener) = listeners.get(&update.payload_id) else {
                return;
            };
            let payload_id = update.payload_id;
            let status = convert_file_transfer_status(update.status);
            let total_bytes = update.total_bytes;
            let bytes_transferred = update.bytes_transferred;
            listener.call(move |listener| {
                listener.on_file_transfer_update(FileTransferUpdate {
                    payload_id,
                    status,
                    total_bytes,
                    bytes_transferred,
                });
            });
        }

        let result = match update.status {
            PayloadStatus::kInProgress => return,
            PayloadStatus::kSuccess => FileTransferResult::FileTransferSuccess,
            PayloadStatus::kFailure => FileTransferResult::FileTransferFailure,
            PayloadStatus::kCanceled => FileTransferResult::FileTransferCanceled,
        };
        log_file_transfer_result(&self.histograms, result);
        // The transfer is complete, so its listener is released.
        let removed = self
            .file_payload_listeners
            .borrow_mut()
            .remove(&update.payload_id);
        drop(removed);
    }
}

impl BrokerHooks for NearbyConnectionBrokerImpl {
    /// `OnMojoDisconnection()`.
    fn on_mojo_disconnection(&self) {
        // If the pipe closes while the connection is requested, still try to
        // disconnect from the endpoint: it may have been about to connect.
        if self.connection_status.get() == ConnectionStatus::RequestingConnection {
            self.need_to_disconnect_endpoint.set(true);
        }

        self.disconnect(NearbyDisconnectionReason::DisconnectionRequestedByClient);
    }
}

impl NearbyMessageSender for NearbyConnectionBrokerImpl {
    /// `SendMessage()`: sends `message` as a bytes payload with a random ID.
    /// Replies `false` without sending while the connection is not made.
    fn send_message(&self, message: String, callback: Box<dyn FnOnce(bool)>) {
        if self.connection_status.get() != ConnectionStatus::Connected {
            callback(false);
            return;
        }

        let message_as_bytes = message.into_bytes();

        // A new random ID for each payload. The ID is read as a signed value, as
        // SendPayload() takes one.
        let payload_id = self.random.next_u64() as i64;

        let remote_endpoint_id = self.remote_endpoint_id.borrow().clone();
        let payload = Payload {
            id: payload_id,
            content: PayloadContent::Bytes(BytesPayload {
                bytes: message_as_bytes,
            }),
        };
        let this = self.this.clone();
        self.nearby_connections.call(move |nearby| {
            nearby.send_payload(
                kServiceId.to_string(),
                vec![remote_endpoint_id],
                payload,
                Box::new(move |status| {
                    if let Some(broker) = this.upgrade() {
                        broker.on_send_payload_result(callback, status);
                    }
                }),
            );
        });

        log_message_action(&self.histograms, MessageAction::MessageSent);
    }
}

impl NearbyFilePayloadHandler for NearbyConnectionBrokerImpl {
    /// `RegisterPayloadFile()`: registers the files of a payload. The listener
    /// is kept once the registration succeeds.
    fn register_payload_file(
        &self,
        payload_id: i64,
        payload_files: PayloadFiles,
        listener: PendingRemote<dyn FilePayloadListener>,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        let PayloadFiles {
            input_file,
            output_file,
        } = payload_files;
        let this = self.this.clone();
        let listener = Some(listener);
        let callback = Some(callback);
        self.nearby_connections.call(move |nearby| {
            nearby.register_payload_file(
                kServiceId.to_string(),
                payload_id,
                input_file,
                output_file,
                Box::new(move |status| {
                    if let (Some(broker), Some(listener), Some(callback)) =
                        (this.upgrade(), listener, callback)
                    {
                        broker.on_payload_file_registered(payload_id, listener, callback, status);
                    }
                }),
            );
        });
    }
}

/// The factory of the C++ `NearbyConnectionBrokerImpl::Factory`, for the
/// `CreateInstance()` that a test overrides.
pub trait Factory {
    /// `CreateInstance()`.
    fn create_instance(
        &self,
        endpoint_finder: &mut dyn NearbyEndpointFinder,
        args: NearbyConnectionBrokerArgs,
    ) -> Rc<NearbyConnectionBrokerImpl>;
}

thread_local! {
    /// `g_test_factory`. Per thread, so that tests on other threads do not share it.
    static TEST_FACTORY: RefCell<Option<Rc<dyn Factory>>> = const { RefCell::new(None) };
}

/// `NearbyConnectionBrokerImpl::Factory::Create()`: uses the factory of the test
/// if there is one, and otherwise makes the broker.
pub fn create(
    endpoint_finder: &mut dyn NearbyEndpointFinder,
    args: NearbyConnectionBrokerArgs,
) -> Rc<NearbyConnectionBrokerImpl> {
    let test_factory = TEST_FACTORY.with(|factory| factory.borrow().clone());
    match test_factory {
        Some(factory) => factory.create_instance(endpoint_finder, args),
        None => NearbyConnectionBrokerImpl::new(endpoint_finder, args),
    }
}

/// `NearbyConnectionBrokerImpl::Factory::SetFactoryForTesting()`. `None` removes
/// the factory.
pub fn set_factory_for_testing(factory: Option<Rc<dyn Factory>>) {
    TEST_FACTORY.with(|slot| *slot.borrow_mut() = factory);
}

#[cfg(test)]
mod tests;
