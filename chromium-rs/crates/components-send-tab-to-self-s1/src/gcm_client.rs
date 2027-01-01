// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/gcm_driver/gcm_client.h` and `.cc`.
//!
//! The C++ `GCMClient` is an interface with pure virtual methods, so it
//! becomes the trait [`GcmClient`]. The types that the interface mentions and
//! that no crate ports yet (`gcm::Encryptor`, `fcm::CheckinInfo`,
//! `GServicesSettings`, `GCMStatsRecorder`, the network objects and the task
//! runners) are associated types of that trait. An implementation picks them.

use std::path::Path;
use std::rc::Rc;

use chromium_base::time::Time;
use components_device_event_log_s1::chrome_build_info::ChromeBuildInfo;
use components_device_event_log_s1::fcm_activity::RecordedActivities;
use components_device_event_log_s1::fcm_decryption_result::FcmDecryptionResult;
use google_apis_youtube_music_s1::gcm_store::{GcmStore, LoadResult};

use crate::gcm_message::{IncomingMessage, MessageData, OutgoingMessage};

/// `GCMClient::StartMode`: controls how GCM is started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartMode {
    /// GCM should be started only when it is being actually used. If no
    /// registration record is found, GCM will not kick off.
    DelayedStart,
    /// GCM should be started immediately.
    ImmediateStart,
}

/// `GCMClient::Result`: the result of an operation. Used for UMA: values can
/// be added, but never renumbered or deleted and reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum GcmResult {
    /// Successful operation.
    Success = 0,
    /// Invalid parameter.
    InvalidParameter = 1,
    /// GCM is disabled.
    GcmDisabled = 2,
    /// Previous asynchronous operation is still pending to finish. Certain
    /// operation, like register, is only allowed one at a time.
    AsyncOperationPending = 3,
    /// Network socket error.
    NetworkError = 4,
    /// Problem at the server.
    ServerError = 5,
    /// Exceeded the specified TTL during message sending.
    TtlExceeded = 6,
    /// Other errors.
    UnknownError = 7,
}

impl GcmResult {
    /// `GCMClient::Result::kMaxValue`. Keep it up to date with the histograms.
    pub const MAX_VALUE: GcmResult = GcmResult::UnknownError;
}

/// `GCMClient::SendErrorDetails`: detailed information of the Send Error event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SendErrorDetails {
    pub message_id: String,
    pub additional_data: MessageData,
    pub result: GcmResult,
}

impl Default for SendErrorDetails {
    fn default() -> Self {
        Self {
            message_id: String::new(),
            additional_data: MessageData::new(),
            result: GcmResult::UnknownError,
        }
    }
}

/// `GCMClient::GCMStatistics`: internal states and activity statistics of a
/// GCM client.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GcmStatistics {
    pub is_recording: bool,
    pub gcm_client_created: bool,
    pub gcm_client_state: String,
    pub connection_client_created: bool,
    pub connection_state: String,
    pub last_checkin: Time,
    pub next_checkin: Time,
    pub android_id: u64,
    pub android_secret: u64,
    pub registered_app_ids: Vec<String>,
    pub send_queue_size: i32,
    pub resend_queue_size: i32,
    pub recorded_activities: RecordedActivities,
}

/// `GCMClient::Observer`: notified of asynchronous GCMClient events and
/// messages. Every method has an empty default, as in the C++ class. The
/// observers are shared, so the methods take `&self`.
pub trait GcmClientObserver {
    /// Called when the message is scheduled to send successfully or an error
    /// occurs. `result` is the type of the error if an error occurred, and
    /// `GcmResult::Success` otherwise.
    fn on_send_finished(&self, _app_id: &str, _message_id: &str, _result: GcmResult) {}

    /// Called when a message has been received.
    fn on_message_received(&self, _app_id: &str, _message: &IncomingMessage) {}

    /// Called when some messages have been deleted from the server.
    fn on_messages_deleted(&self, _app_id: &str) {}

    /// Called when a message failed to send to the server.
    fn on_message_send_error(&self, _app_id: &str, _send_error_details: &SendErrorDetails) {}

    /// Called when the GCM becomes ready. To get to this state, GCMClient
    /// finished loading from the GCM store and retrieved the device check-in
    /// from the server if it hadn't yet.
    fn on_gcm_ready(&self) {}

    /// Called when activities are being recorded and a new activity has just
    /// been recorded.
    fn on_activity_recorded(&self) {}

    /// Called when the GCM store is reset (e.g. due to corruption), which
    /// changes the device ID, invalidating all prior registrations.
    fn on_store_reset(&self) {}

    /// Called when the GCM store has finished loading. Observers that have
    /// active registrations in `load_result` should call
    /// `start(StartMode::ImmediateStart)` to initiate the GCM connection.
    fn on_store_loaded(&self, _load_result: &LoadResult) {}

    /// Called when the GCM client is stopped or its cache is reset, cancelling
    /// any pending network requests.
    fn on_client_stopped(&self) {}
}

/// `GCMClient`: the interface that encapsulates the network communications
/// with the Google Cloud Messaging server. It is not supposed to be
/// thread-safe.
///
/// The associated types stand for the classes of the C++ interface that no
/// crate ports yet:
/// - `Encryptor`: `gcm::Encryptor`.
/// - `CheckinInfo`: `fcm::CheckinInfo`.
/// - `GServicesSettings`: `gcm::GServicesSettings`.
/// - `Store`: the `GCMStore` of `google_apis/gcm/engine/gcm_store.h`, which is
///   the trait `GcmStore` of `google-apis-youtube-music-s1`.
/// - `StatsRecorder`: `gcm::GCMStatsRecorder`.
/// - `SharedUrlLoaderFactory`: `network::SharedURLLoaderFactory`.
/// - `NetworkConnectionTracker`: `network::NetworkConnectionTracker`.
/// - `TaskRunner`: `base::SequencedTaskRunner`.
/// - `SocketFactoryReceiver`: the `mojo::PendingReceiver` of a
///   `network::mojom::ProxyResolvingSocketFactory`.
pub trait GcmClient {
    type Encryptor;
    type CheckinInfo;
    type GServicesSettings;
    type StatsRecorder;
    type Store: GcmStore + ?Sized;
    type SharedUrlLoaderFactory;
    type NetworkConnectionTracker;
    type TaskRunner;
    type SocketFactoryReceiver;

    /// Begins initialization of the GCM Client. This will not trigger a
    /// connection. Must be called on `io_task_runner`.
    ///
    /// - `chrome_build_info`: chrome info, i.e. version, channel and so on.
    /// - `store_path`: path to the GCM store.
    /// - `blocking_task_runner`: for running blocking file tasks.
    /// - `io_task_runner`: for running IO tasks.
    /// - `get_socket_factory_callback`: accepts a receiver for a
    ///   `ProxyResolvingSocketFactory`. It must be safe to run on any thread.
    #[allow(clippy::too_many_arguments)]
    fn initialize(
        &mut self,
        chrome_build_info: &ChromeBuildInfo,
        store_path: &Path,
        blocking_task_runner: &Self::TaskRunner,
        io_task_runner: Self::TaskRunner,
        get_socket_factory_callback: Box<dyn Fn(Self::SocketFactoryReceiver)>,
        url_loader_factory: &Rc<Self::SharedUrlLoaderFactory>,
        network_connection_tracker: &mut Self::NetworkConnectionTracker,
        encryptor: Box<Self::Encryptor>,
    );

    /// Adds an observer that is notified of asynchronous events and messages.
    fn add_observer(&mut self, observer: Rc<dyn GcmClientObserver>);

    /// Removes an observer.
    fn remove_observer(&mut self, observer: &Rc<dyn GcmClientObserver>);

    /// This will initiate the GCM connection only if `start_mode` means to
    /// start the GCM immediately or the GCM registration records are found in
    /// the store. It is OK to call `start` multiple times, and the
    /// implementation handles it gracefully.
    fn start(&mut self, start_mode: StartMode);

    /// Stops using the GCM service. This will not erase the persisted data.
    fn stop(&mut self);

    /// Sends a message to a given receiver. `Observer::on_send_finished` is
    /// called asynchronously upon completion.
    /// - `app_id`: application ID.
    /// - `receiver_id`: registration ID of the receiver party.
    /// - `message`: message to be sent.
    fn send(&mut self, app_id: &str, receiver_id: &str, message: &OutgoingMessage);

    /// Records a decryption failure due to `result` for the `app_id`.
    fn record_decryption_failure(&mut self, app_id: &str, result: FcmDecryptionResult);

    /// Enables or disables internal activity recording.
    fn set_recording(&mut self, recording: bool);

    /// Clears all recorded GCM activity logs.
    fn clear_activity_logs(&mut self);

    /// Gets internal states and statistics.
    fn get_statistics(&self) -> GcmStatistics;

    /// Invokes `callback` once the initial push connection for the current
    /// `start` cycle has logged in and completed a post-login heartbeat
    /// round-trip, or immediately if that has already happened. `callback` is
    /// not invoked if the client is stopped, reset, or destroyed before
    /// readiness is reached, or if the connection never succeeds.
    fn wait_for_initial_connection_ready(&mut self, callback: Box<dyn FnOnce()>);

    /// Returns the current device check-in credentials (invalid until loaded
    /// or checked in, and reset when stopped).
    fn get_device_checkin_info(&self) -> &Self::CheckinInfo;

    /// Returns the current G-services settings.
    fn get_gservices_settings(&self) -> &Self::GServicesSettings;

    /// Returns the persistent store owned by this client, or `None` before
    /// `initialize`.
    fn get_gcm_store(&mut self) -> Option<&mut Self::Store>;

    /// Returns the stats recorder owned by this client.
    fn get_stats_recorder(&mut self) -> &mut Self::StatsRecorder;
}
