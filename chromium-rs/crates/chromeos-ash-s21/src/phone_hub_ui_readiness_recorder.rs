// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/phone_hub_ui_readiness_recorder.{h,cc}`.
//!
//! The C++ raw pointers to the provider and the connection manager are shared
//! `Rc` handles here, so the observers can be held as `Rc`s. The recorder is
//! created as an `Rc`, and it registers itself as an observer of both.
//! The C++ `base::Time::NowFromSystemTime()` is the `Clock` that the caller
//! passes in.

use std::cell::Cell;
use std::rc::Rc;

use chromeos_ash_s16::connection_manager::{ConnectionManager, ConnectionManagerObserver, Status};
use chromeos_ash_s8::phonehub::feature_status::FeatureStatus;
use chromeos_ash_s8::uma::{histograms, uma_histogram_boolean, uma_histogram_enumeration};
use chromium_base::time::{Clock, Time};

use crate::feature_status_provider::{FeatureStatusObserver, FeatureStatusProvider};

/// `ConnectionFlowState`. The values are recorded in the histograms.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ConnectionFlowState {
    SecureChannelNotConnected = 0,
    SecureChannelConnected = 1,
    CrosStateMessageSent = 2,
    PhoneSnapShotReceivedButNoPhoneModelSet = 3,
    UiConnected = 4,
}

impl ConnectionFlowState {
    /// `kMaxValue`.
    pub const MAX_VALUE: ConnectionFlowState = ConnectionFlowState::UiConnected;
}

/// `PhoneHubUiReadinessRecorder`. It observes the feature status and the
/// connection status, and records how long the UI takes to become ready.
pub struct PhoneHubUiReadinessRecorder {
    feature_status_provider: Rc<dyn FeatureStatusProvider>,
    connection_manager: Rc<dyn ConnectionManager>,
    clock: Rc<dyn Clock>,
    is_cros_state_message_sent: Cell<bool>,
    is_phone_status_snapshot_processed: Cell<bool>,
    message_sent_timestamp: Cell<Time>,
    secure_channel_connected_time: Cell<Time>,
    connection_flow_state: Cell<ConnectionFlowState>,
}

impl PhoneHubUiReadinessRecorder {
    /// Creates the recorder, and observes `feature_status_provider` and
    /// `connection_manager`.
    pub fn new(
        feature_status_provider: Rc<dyn FeatureStatusProvider>,
        connection_manager: Rc<dyn ConnectionManager>,
        clock: Rc<dyn Clock>,
    ) -> Rc<Self> {
        let recorder = Rc::new(Self {
            feature_status_provider: feature_status_provider.clone(),
            connection_manager: connection_manager.clone(),
            clock,
            is_cros_state_message_sent: Cell::new(false),
            is_phone_status_snapshot_processed: Cell::new(false),
            message_sent_timestamp: Cell::new(Time::default()),
            secure_channel_connected_time: Cell::new(Time::default()),
            connection_flow_state: Cell::new(ConnectionFlowState::SecureChannelNotConnected),
        });
        let feature_observer: Rc<dyn FeatureStatusObserver> = recorder.clone();
        feature_status_provider.add_observer(&feature_observer);
        let connection_observer: Rc<dyn ConnectionManagerObserver> = recorder.clone();
        connection_manager.add_observer(&connection_observer);
        recorder
    }

    /// `RecordCrosStateMessageSent`.
    pub fn record_cros_state_message_sent(&self) {
        // If SendMessage() is invoked after disconnected then do not log.
        if self.feature_status_provider.get_status() != FeatureStatus::EnabledAndConnected
            || self.is_cros_state_message_sent.get()
        {
            return;
        }
        // Update the timestamp for CrosState message sent.
        self.message_sent_timestamp.set(self.clock.now());
        self.is_cros_state_message_sent.set(true);
        self.connection_flow_state
            .set(ConnectionFlowState::CrosStateMessageSent);
    }

    /// `RecordPhoneStatusSnapShotReceived`.
    pub fn record_phone_status_snap_shot_received(&self) {
        // If PhoneStatusSnapshot is processed after disconnected then do not log.
        if self.feature_status_provider.get_status() != FeatureStatus::EnabledAndConnected
            || self.is_phone_status_snapshot_processed.get()
        {
            return;
        }
        histograms().record(
            "PhoneHub.InitialPhoneStatusSnapshot.Latency",
            (self.clock.now() - self.message_sent_timestamp.get()).in_millis(),
        );
        uma_histogram_boolean("PhoneHub.InitialPhoneStatusSnapshot.Received", true);
        self.message_sent_timestamp.set(Time::default());
        self.is_phone_status_snapshot_processed.set(true);
        self.connection_flow_state
            .set(ConnectionFlowState::PhoneSnapShotReceivedButNoPhoneModelSet);
    }

    /// `RecordPhoneHubUiConnected`.
    pub fn record_phone_hub_ui_connected(&self) {
        if self.connection_flow_state.get() == ConnectionFlowState::UiConnected {
            // If connection_flow_state_ is already kUiConnected then we have already
            // logged the event.
            return;
        }
        if self.connection_flow_state.get()
            != ConnectionFlowState::PhoneSnapShotReceivedButNoPhoneModelSet
        {
            // The method should not be invoked when connection_flow_state_ is neither
            // kPhoneSnapShotReceivedButNoPhoneModelSet nor kUiConnected. The C++
            // reports this with DUMP_WILL_BE_NOTREACHED, which does not end the
            // process, so the call is ignored here.
            return;
        }
        self.connection_flow_state
            .set(ConnectionFlowState::UiConnected);
        uma_histogram_enumeration(
            "PhoneHub.UiReady.Result",
            ConnectionFlowState::UiConnected as i64,
        );
        if !self.secure_channel_connected_time.get().is_null() {
            histograms().record(
                "PhoneHub.UiReady.Latency",
                (self.clock.now() - self.secure_channel_connected_time.get()).in_millis(),
            );
        }
    }

    /// `OnDisconnected`.
    fn on_disconnected(&self) {
        if !self.is_cros_state_message_sent.get() {
            // No CrosState message has been sent to phone yet, do nothing.
            return;
        }
        if !self.is_phone_status_snapshot_processed.get() {
            uma_histogram_boolean("PhoneHub.InitialPhoneStatusSnapshot.Received", false);
        }
    }
}

impl FeatureStatusObserver for PhoneHubUiReadinessRecorder {
    fn on_feature_status_changed(&self) {
        match self.feature_status_provider.get_status() {
            FeatureStatus::EnabledButDisconnected
            | FeatureStatus::NotEligibleForFeature
            | FeatureStatus::EligiblePhoneButNotSetUp
            | FeatureStatus::PhoneSelectedAndPendingSetup
            | FeatureStatus::Disabled
            | FeatureStatus::UnavailableBluetoothOff
            | FeatureStatus::LockOrSuspended => {
                self.on_disconnected();
                self.reset_message_state();
            }
            FeatureStatus::EnabledAndConnecting => {
                self.reset_message_state();
            }
            // Devices connected. No actions needed.
            FeatureStatus::EnabledAndConnected => {}
        }
    }
}

impl PhoneHubUiReadinessRecorder {
    /// The part of `OnFeatureStatusChanged` that follows the fall-through.
    fn reset_message_state(&self) {
        self.is_cros_state_message_sent.set(false);
        self.is_phone_status_snapshot_processed.set(false);
        self.message_sent_timestamp.set(Time::default());
    }
}

impl ConnectionManagerObserver for PhoneHubUiReadinessRecorder {
    fn on_connection_status_changed(&self) {
        match self.connection_manager.get_status() {
            Status::Connected => {
                self.secure_channel_connected_time.set(self.clock.now());
                self.connection_flow_state
                    .set(ConnectionFlowState::SecureChannelConnected);
            }
            Status::Connecting | Status::Disconnected => {
                let state = self.connection_flow_state.get();
                if state == ConnectionFlowState::SecureChannelNotConnected
                    || state == ConnectionFlowState::UiConnected
                {
                    self.secure_channel_connected_time.set(Time::default());
                    self.connection_flow_state
                        .set(ConnectionFlowState::SecureChannelNotConnected);
                    return;
                }
                uma_histogram_enumeration("PhoneHub.UiReady.Result", state as i64);
                self.secure_channel_connected_time.set(Time::default());
                self.connection_flow_state
                    .set(ConnectionFlowState::SecureChannelNotConnected);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    use chromeos_ash_s8::uma::{histograms, set_histograms};
    use chromeos_ash_s16::connection_manager::ConnectionManagerBase;
    use chromium_base::metrics::Histograms;
    use chromium_base::time::{TestClock, TimeDelta};
    use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel_types::{
        FileTransferUpdate, PayloadFiles,
    };

    use crate::feature_status_provider::FeatureStatusProviderBase;

    /// The latency that the tests advance the clock by.
    const LATENCY_DELTA: TimeDelta = TimeDelta::from_millis(500);

    /// A feature status provider that the test sets. Setting it notifies the
    /// observers.
    struct FakeFeatureStatusProvider {
        base: FeatureStatusProviderBase,
        status: Cell<FeatureStatus>,
    }

    impl FeatureStatusProvider for FakeFeatureStatusProvider {
        fn base(&self) -> &FeatureStatusProviderBase {
            &self.base
        }

        fn get_status(&self) -> FeatureStatus {
            self.status.get()
        }
    }

    impl FakeFeatureStatusProvider {
        /// Sets the status, and notifies the observers if it changed.
        fn set_status(&self, status: FeatureStatus) {
            if status == self.status.get() {
                return;
            }
            self.status.set(status);
            self.notify_status_changed();
        }
    }

    /// A connection manager that the test sets. Setting it notifies the
    /// observers. The recorder only reads the status, so the other calls do
    /// nothing.
    struct FakeConnectionManager {
        base: ConnectionManagerBase,
        status: Cell<Status>,
    }

    impl ConnectionManager for FakeConnectionManager {
        fn base(&self) -> &ConnectionManagerBase {
            &self.base
        }

        fn get_status(&self) -> Status {
            self.status.get()
        }

        fn attempt_nearby_connection(&self) -> bool {
            false
        }

        fn disconnect(&self) {}

        fn send_message(&self, _payload: &[u8]) {}

        fn register_payload_file(
            &self,
            _payload_id: i64,
            _payload_files: PayloadFiles,
            _file_transfer_update_callback: Box<dyn FnMut(FileTransferUpdate)>,
            registration_result_callback: Box<dyn FnOnce(bool)>,
        ) {
            registration_result_callback(false);
        }

        fn get_host_last_seen_timestamp(&self, callback: Box<dyn FnOnce(Option<Time>)>) {
            callback(None);
        }
    }

    impl FakeConnectionManager {
        /// Sets the status, and notifies the observers if it changed.
        fn set_status(&self, status: Status) {
            if status == self.status.get() {
                return;
            }
            self.status.set(status);
            self.notify_status_changed();
        }
    }

    struct Fixture {
        clock: TestClock,
        provider: Rc<FakeFeatureStatusProvider>,
        connection_manager: Rc<FakeConnectionManager>,
        recorder: Rc<PhoneHubUiReadinessRecorder>,
    }

    fn fixture() -> Fixture {
        set_histograms(Histograms::default());
        let clock = TestClock::default();
        let provider = Rc::new(FakeFeatureStatusProvider {
            base: FeatureStatusProviderBase::default(),
            // The C++ fake starts as kEnabledAndConnected.
            status: Cell::new(FeatureStatus::EnabledAndConnected),
        });
        let connection_manager = Rc::new(FakeConnectionManager {
            base: ConnectionManagerBase::default(),
            status: Cell::new(Status::Disconnected),
        });
        let provider_handle: Rc<dyn FeatureStatusProvider> = provider.clone();
        let connection_handle: Rc<dyn ConnectionManager> = connection_manager.clone();
        let recorder = PhoneHubUiReadinessRecorder::new(
            provider_handle,
            connection_handle,
            Rc::new(clock.clone()),
        );
        Fixture {
            clock,
            provider,
            connection_manager,
            recorder,
        }
    }

    fn count(name: &str, sample: i64) -> usize {
        histograms().count(name, sample)
    }

    #[test]
    fn record_message_latency() {
        let f = fixture();
        f.provider.set_status(FeatureStatus::EnabledAndConnected);
        f.recorder.record_cros_state_message_sent();
        f.clock.advance(LATENCY_DELTA);
        f.recorder.record_phone_status_snap_shot_received();
        assert_eq!(
            histograms().samples("PhoneHub.InitialPhoneStatusSnapshot.Latency"),
            vec![LATENCY_DELTA.in_millis()]
        );
        assert_eq!(count("PhoneHub.InitialPhoneStatusSnapshot.Received", 1), 1);
        assert!(f.recorder.message_sent_timestamp.get().is_null());

        f.provider.set_status(FeatureStatus::EnabledButDisconnected);
        f.recorder.record_cros_state_message_sent();
        assert!(!f.recorder.is_cros_state_message_sent.get());
        f.recorder.record_phone_status_snap_shot_received();
        assert!(!f.recorder.is_phone_status_snapshot_processed.get());
    }

    #[test]
    fn record_message_success() {
        let f = fixture();
        f.provider.set_status(FeatureStatus::EnabledAndConnected);
        f.recorder.record_cros_state_message_sent();
        f.provider
            .set_status(FeatureStatus::UnavailableBluetoothOff);
        assert_eq!(count("PhoneHub.InitialPhoneStatusSnapshot.Received", 1), 0);
        assert_eq!(count("PhoneHub.InitialPhoneStatusSnapshot.Received", 0), 1);
        assert!(!f.recorder.is_cros_state_message_sent.get());
        assert!(!f.recorder.is_phone_status_snapshot_processed.get());

        f.provider.set_status(FeatureStatus::EnabledButDisconnected);
        assert_eq!(count("PhoneHub.InitialPhoneStatusSnapshot.Received", 1), 0);
        assert_eq!(count("PhoneHub.InitialPhoneStatusSnapshot.Received", 0), 1);

        f.provider.set_status(FeatureStatus::EnabledAndConnected);
        f.recorder.record_cros_state_message_sent();
        f.recorder.record_phone_status_snap_shot_received();
        f.provider.set_status(FeatureStatus::EnabledButDisconnected);
        assert_eq!(count("PhoneHub.InitialPhoneStatusSnapshot.Received", 1), 1);
        assert_eq!(count("PhoneHub.InitialPhoneStatusSnapshot.Received", 0), 1);
    }

    #[test]
    fn record_ui_ready_latency() {
        let f = fixture();
        f.connection_manager.set_status(Status::Connected);
        assert_eq!(
            f.recorder.connection_flow_state.get(),
            ConnectionFlowState::SecureChannelConnected
        );
        f.recorder.record_cros_state_message_sent();
        assert_eq!(
            f.recorder.connection_flow_state.get(),
            ConnectionFlowState::CrosStateMessageSent
        );
        f.recorder.record_phone_status_snap_shot_received();
        assert_eq!(
            f.recorder.connection_flow_state.get(),
            ConnectionFlowState::PhoneSnapShotReceivedButNoPhoneModelSet
        );
        f.clock.advance(LATENCY_DELTA);
        f.recorder.record_phone_hub_ui_connected();
        assert_eq!(
            f.recorder.connection_flow_state.get(),
            ConnectionFlowState::UiConnected
        );
        assert_eq!(
            histograms().samples("PhoneHub.UiReady.Latency"),
            vec![LATENCY_DELTA.in_millis()]
        );
        assert_eq!(
            count(
                "PhoneHub.UiReady.Result",
                ConnectionFlowState::UiConnected as i64
            ),
            1
        );
    }

    #[test]
    fn record_ui_readiness_failed_after_secure_channel_connected() {
        let f = fixture();
        f.connection_manager.set_status(Status::Connected);
        assert_eq!(
            f.recorder.connection_flow_state.get(),
            ConnectionFlowState::SecureChannelConnected
        );
        f.connection_manager.set_status(Status::Connecting);
        assert_eq!(
            count(
                "PhoneHub.UiReady.Result",
                ConnectionFlowState::SecureChannelConnected as i64
            ),
            1
        );
    }

    #[test]
    fn record_ui_readiness_failed_after_cros_state_message_sent() {
        let f = fixture();
        f.connection_manager.set_status(Status::Connected);
        f.recorder.record_cros_state_message_sent();
        f.connection_manager.set_status(Status::Disconnected);
        assert_eq!(
            count(
                "PhoneHub.UiReady.Result",
                ConnectionFlowState::CrosStateMessageSent as i64
            ),
            1
        );
    }

    #[test]
    fn record_ui_readiness_failed_after_phone_snap_shot_received() {
        let f = fixture();
        f.connection_manager.set_status(Status::Connected);
        f.recorder.record_cros_state_message_sent();
        f.recorder.record_phone_status_snap_shot_received();
        f.connection_manager.set_status(Status::Disconnected);
        assert_eq!(
            count(
                "PhoneHub.UiReady.Result",
                ConnectionFlowState::PhoneSnapShotReceivedButNoPhoneModelSet as i64
            ),
            1
        );
    }

    #[test]
    fn record_ui_readiness_disconnect_after_successful_connection() {
        let f = fixture();
        f.connection_manager.set_status(Status::Connected);
        f.recorder.record_cros_state_message_sent();
        f.recorder.record_phone_status_snap_shot_received();
        f.recorder.record_phone_hub_ui_connected();
        assert_eq!(
            f.recorder.connection_flow_state.get(),
            ConnectionFlowState::UiConnected
        );
        assert_eq!(
            count(
                "PhoneHub.UiReady.Result",
                ConnectionFlowState::UiConnected as i64
            ),
            1
        );
        f.connection_manager.set_status(Status::Disconnected);
        // If disconnection happens after UI is fully ready, nothing is recorded.
        assert_eq!(
            count(
                "PhoneHub.UiReady.Result",
                ConnectionFlowState::UiConnected as i64
            ),
            1
        );
    }
}
