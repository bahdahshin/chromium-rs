// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/camera_roll_manager_impl.h` and `.cc`:
//! the camera roll of the phone. It asks the phone for the newest items, decodes
//! their thumbnails, and downloads full-quality files on request.
//!
//! ## Differences from the C++
//!
//! - The C++ raw pointers to the message sender, the setup client and the
//!   connection manager are `Rc` handles here.
//! - The C++ `ScopedObservation`s are `Weak` references in the observer lists of
//!   the observed objects. The manager keeps the `Rc` of its observer, so the
//!   observation lasts as long as the manager.
//! - `base::WeakPtr` invalidation (`thumbnail_decoder_weak_ptr_factory_`) is a
//!   generation number. A thumbnail callback from before a cancel does nothing.
//! - `base::TimeTicks::Now()` is the [`Clock`] of the manager. The latency is
//!   recorded in milliseconds in the thread's histograms of [`crate::uma`].

use std::cell::Cell;
use std::rc::{Rc, Weak};

use chromium_base::time::{Clock, TimeTicks};

use chromeos_ash_s10::camera_roll_manager::{
    CameraRollManager, CameraRollManagerBase, CameraRollUiState, DownloadErrorType,
};
use chromeos_ash_s16::connection_manager::{ConnectionManager, ConnectionManagerObserver, Status};
use chromeos_ash_s16::multidevice_setup_client::{
    FeatureStatesMap, MultiDeviceSetupClient, MultiDeviceSetupClientObserver,
};
use chromeos_ash_s5::phonehub::message_receiver::{MessageReceiver, Observer as ReceiverObserver};
use chromeos_ash_s5::phonehub::message_sender::MessageSender;
use chromeos_ash_s7::camera_roll_download_manager::{
    CameraRollDownloadManager, CreatePayloadFilesResult,
};
use chromeos_ash_s7::camera_roll_item::CameraRollItem;
use chromeos_ash_s8::phonehub::camera_roll_thumbnail_decoder::{
    BatchDecodeResult, CameraRollThumbnailDecoder,
};
use chromeos_ash_s8::phonehub::util::histogram_util::{
    log_camera_roll_android_has_storage_access_permission, log_camera_roll_download_result,
    CameraRollDownloadResult,
};
use chromium_mojom::chromeos::ash::services::multidevice_setup::public::mojom::multidevice_setup::{
    Feature, FeatureState,
};
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel_types::{
    FileTransferStatus, FileTransferUpdate, PayloadFiles,
};
use chromium_proto::chromeos::ash::components::phonehub::proto::phonehub_api::{
    CameraRollAccessState, CameraRollItemMetadata, FetchCameraRollItemDataRequest,
    FetchCameraRollItemDataResponse, FetchCameraRollItemDataResponse_FileAvailability,
    FetchCameraRollItemsRequest, FetchCameraRollItemsResponse,
    InitiateCameraRollItemTransferRequest, PhoneStatusSnapshot, PhoneStatusUpdate,
};

use crate::clock::SystemClock;
use crate::phonehub::camera_roll_thumbnail_decoder_impl::CameraRollThumbnailDecoderImpl;
use crate::uma::uma_histograms;

/// The number of items that the phone sends at most.
const MAX_CAMERA_ROLL_ITEM_COUNT: i32 = 4;

/// The histogram of the time from the first fetch request to the updated UI.
const REFRESH_ITEMS_LATENCY_HISTOGRAM: &str = "PhoneHub.CameraRoll.Latency.RefreshItems";

/// Observes the four sources that the manager listens to. Holds a `Weak` reference
/// to the manager, so that the observation does not keep the manager alive.
struct Observer(Weak<CameraRollManagerImpl>);

/// `CameraRollManagerImpl`.
pub struct CameraRollManagerImpl {
    base: CameraRollManagerBase,
    is_android_storage_granted: Cell<bool>,
    fetch_items_request_start_timestamp: Cell<Option<TimeTicks>>,

    message_sender: Rc<dyn MessageSender>,
    multidevice_setup_client: Rc<dyn MultiDeviceSetupClient>,
    connection_manager: Rc<dyn ConnectionManager>,

    camera_roll_download_manager: Box<dyn CameraRollDownloadManager>,
    thumbnail_decoder: Box<dyn CameraRollThumbnailDecoder<CameraRollItem>>,
    /// Changed by `CancelPendingThumbnailRequests`. A decode callback of an older
    /// generation does nothing.
    thumbnail_generation: Cell<u64>,

    clock: Rc<dyn Clock>,

    /// Keeps the observer alive as long as the manager lives.
    observer: Rc<Observer>,
}

impl CameraRollManagerImpl {
    /// `CameraRollManagerImpl(...)`. The manager observes `message_receiver`,
    /// `multidevice_setup_client` and `connection_manager`. The thumbnails are decoded
    /// by a [`CameraRollThumbnailDecoderImpl`].
    pub fn new(
        message_receiver: &MessageReceiver,
        message_sender: Rc<dyn MessageSender>,
        multidevice_setup_client: Rc<dyn MultiDeviceSetupClient>,
        connection_manager: Rc<dyn ConnectionManager>,
        camera_roll_download_manager: Box<dyn CameraRollDownloadManager>,
    ) -> Rc<Self> {
        Self::with_dependencies(
            message_receiver,
            message_sender,
            multidevice_setup_client,
            connection_manager,
            camera_roll_download_manager,
            Box::new(CameraRollThumbnailDecoderImpl::new()),
            Rc::new(SystemClock),
        )
    }

    /// The same with a given thumbnail decoder and clock. The C++ tests use a fake
    /// decoder and a mock clock.
    pub fn with_dependencies(
        message_receiver: &MessageReceiver,
        message_sender: Rc<dyn MessageSender>,
        multidevice_setup_client: Rc<dyn MultiDeviceSetupClient>,
        connection_manager: Rc<dyn ConnectionManager>,
        camera_roll_download_manager: Box<dyn CameraRollDownloadManager>,
        thumbnail_decoder: Box<dyn CameraRollThumbnailDecoder<CameraRollItem>>,
        clock: Rc<dyn Clock>,
    ) -> Rc<Self> {
        let manager = Rc::new_cyclic(|weak| CameraRollManagerImpl {
            base: CameraRollManagerBase::default(),
            is_android_storage_granted: Cell::new(false),
            fetch_items_request_start_timestamp: Cell::new(None),
            message_sender,
            multidevice_setup_client,
            connection_manager,
            camera_roll_download_manager,
            thumbnail_decoder,
            thumbnail_generation: Cell::new(0),
            clock,
            observer: Rc::new(Observer(weak.clone())),
        });

        let receiver_observer: Rc<dyn ReceiverObserver> = manager.observer.clone();
        message_receiver.add_observer(&receiver_observer);
        let setup_observer: Rc<dyn MultiDeviceSetupClientObserver> = manager.observer.clone();
        manager
            .multidevice_setup_client
            .add_observer(&setup_observer);
        let connection_observer: Rc<dyn ConnectionManagerObserver> = manager.observer.clone();
        manager
            .connection_manager
            .add_observer(&connection_observer);
        manager
    }

    /// `ReceiverObserver::OnFetchCameraRollItemDataResponseReceived`.
    fn on_fetch_camera_roll_item_data_response_received(
        self: &Rc<Self>,
        response: &FetchCameraRollItemDataResponse,
    ) {
        if response.file_availability != FetchCameraRollItemDataResponse_FileAvailability::AVAILABLE
        {
            log_camera_roll_download_result(CameraRollDownloadResult::FileNotAvailable);
            self.notify_camera_roll_download_error(
                DownloadErrorType::GenericError,
                response.metadata(),
            );
            return;
        }

        let weak = Rc::downgrade(self);
        let response_copy = response.clone();
        self.camera_roll_download_manager.create_payload_files(
            response.payload_id,
            response.metadata(),
            Box::new(move |result, payload_files| {
                if let Some(manager) = weak.upgrade() {
                    manager.on_payload_files_created(&response_copy, result, payload_files);
                }
            }),
        );
    }

    /// `OnPayloadFilesCreated`.
    ///
    /// # Panics
    ///
    /// Panics when the result is a success without payload files, as the C++
    /// `CHECK` on `value()` does.
    fn on_payload_files_created(
        self: &Rc<Self>,
        response: &FetchCameraRollItemDataResponse,
        result: CreatePayloadFilesResult,
        payload_files: Option<PayloadFiles>,
    ) {
        match result {
            CreatePayloadFilesResult::Success => {
                let Some(payload_files) = payload_files else {
                    panic!("CreatePayloadFiles succeeded without payload files");
                };
                let metadata = response.metadata().clone();
                let payload_id = response.payload_id;
                let update_weak = Rc::downgrade(self);
                let update_metadata = metadata.clone();
                let registered_weak = Rc::downgrade(self);
                self.connection_manager.register_payload_file(
                    payload_id,
                    payload_files,
                    Box::new(move |update| {
                        if let Some(manager) = update_weak.upgrade() {
                            manager.on_file_transfer_update(&update_metadata, update);
                        }
                    }),
                    Box::new(move |success| {
                        if let Some(manager) = registered_weak.upgrade() {
                            manager.on_payload_file_registered(&metadata, payload_id, success);
                        }
                    }),
                );
            }
            CreatePayloadFilesResult::InsufficientDiskSpace => {
                log_camera_roll_download_result(CameraRollDownloadResult::InsufficientDiskSpace);
                self.notify_camera_roll_download_error(
                    DownloadErrorType::InsufficientStorage,
                    response.metadata(),
                );
            }
            CreatePayloadFilesResult::InvalidFileName => {
                log_camera_roll_download_result(CameraRollDownloadResult::InvalidFileName);
                self.notify_camera_roll_download_error(
                    DownloadErrorType::GenericError,
                    response.metadata(),
                );
            }
            CreatePayloadFilesResult::PayloadAlreadyExists => {
                log_camera_roll_download_result(CameraRollDownloadResult::PayloadAlreadyExists);
                self.notify_camera_roll_download_error(
                    DownloadErrorType::GenericError,
                    response.metadata(),
                );
            }
            CreatePayloadFilesResult::NotUniqueFilePath => {
                log_camera_roll_download_result(CameraRollDownloadResult::NotUniqueFilePath);
                self.notify_camera_roll_download_error(
                    DownloadErrorType::GenericError,
                    response.metadata(),
                );
            }
        }
    }

    /// `OnPayloadFileRegistered`.
    fn on_payload_file_registered(
        &self,
        metadata: &CameraRollItemMetadata,
        payload_id: i64,
        success: bool,
    ) {
        if !success {
            self.camera_roll_download_manager.delete_file(payload_id);
            log_camera_roll_download_result(CameraRollDownloadResult::TargetFileNotAccessible);
            self.notify_camera_roll_download_error(DownloadErrorType::GenericError, metadata);
            return;
        }

        let request = InitiateCameraRollItemTransferRequest {
            metadata: Some(metadata.clone()),
            payload_id,
            ..Default::default()
        };
        self.message_sender
            .send_initiate_camera_roll_item_transfer_request(&request);
    }

    /// `OnFileTransferUpdate`.
    fn on_file_transfer_update(
        &self,
        metadata: &CameraRollItemMetadata,
        update: FileTransferUpdate,
    ) {
        match update.status {
            FileTransferStatus::kInProgress => {}
            FileTransferStatus::kSuccess => {
                log_camera_roll_download_result(CameraRollDownloadResult::Success);
            }
            FileTransferStatus::kFailure => {
                log_camera_roll_download_result(CameraRollDownloadResult::TransferFailed);
                self.notify_camera_roll_download_error(
                    DownloadErrorType::NetworkConnection,
                    metadata,
                );
            }
            FileTransferStatus::kCanceled => {
                log_camera_roll_download_result(CameraRollDownloadResult::TransferCanceled);
                self.notify_camera_roll_download_error(
                    DownloadErrorType::NetworkConnection,
                    metadata,
                );
            }
        }

        self.camera_roll_download_manager
            .update_download_progress(update);
    }

    /// `OnPhoneStatusSnapshotReceived`.
    fn on_phone_status_snapshot_received(&self, phone_status_snapshot: &PhoneStatusSnapshot) {
        self.update_camera_roll_access_state_and_notify_if_needed(
            phone_status_snapshot
                .properties()
                .camera_roll_access_state(),
        );
        if !self.is_android_storage_granted.get() || !self.is_camera_roll_setting_enabled() {
            self.clear_current_items();
            self.cancel_pending_thumbnail_requests();
            return;
        }

        self.send_fetch_camera_roll_items_request();
    }

    /// `OnPhoneStatusUpdateReceived`.
    fn on_phone_status_update_received(&self, phone_status_update: &PhoneStatusUpdate) {
        self.update_camera_roll_access_state_and_notify_if_needed(
            phone_status_update.properties().camera_roll_access_state(),
        );
        if !self.is_android_storage_granted.get() || !self.is_camera_roll_setting_enabled() {
            self.clear_current_items();
            self.cancel_pending_thumbnail_requests();
            return;
        }

        if phone_status_update.has_camera_roll_updates {
            self.send_fetch_camera_roll_items_request();
        }
    }

    /// `OnFetchCameraRollItemsResponseReceived`.
    fn on_fetch_camera_roll_items_response_received(
        &self,
        response: &FetchCameraRollItemsResponse,
    ) {
        let weak = self.self_weak();
        let generation = self.thumbnail_generation.get();
        let current_items = self.current_items().to_vec();
        self.thumbnail_decoder.batch_decode(
            response,
            &current_items,
            Box::new(move |result, items| {
                if let Some(manager) = weak.upgrade() {
                    if manager.thumbnail_generation.get() == generation {
                        manager.on_item_thumbnails_decoded(result, &items);
                    }
                }
            }),
        );
    }

    /// `SendFetchCameraRollItemsRequest`.
    fn send_fetch_camera_roll_items_request(&self) {
        // Pending decodes are cancelled, so that the items do not change after the
        // request has been sent with the current items. The response replaces them.
        self.cancel_pending_thumbnail_requests();

        // The start is kept while a request is in progress. The time measured is the
        // time that the user waits for the UI.
        if self.fetch_items_request_start_timestamp.get().is_none() {
            self.fetch_items_request_start_timestamp
                .set(Some(self.clock.now_ticks()));
        }

        let current_item_metadata: Vec<CameraRollItemMetadata> = self
            .current_items()
            .iter()
            .map(|current_item| current_item.metadata().clone())
            .collect();
        let request = FetchCameraRollItemsRequest {
            max_item_count: MAX_CAMERA_ROLL_ITEM_COUNT,
            current_item_metadata,
            ..Default::default()
        };
        self.message_sender
            .send_fetch_camera_roll_items_request(&request);
    }

    /// `OnItemThumbnailsDecoded`.
    fn on_item_thumbnails_decoded(&self, result: BatchDecodeResult, items: &[CameraRollItem]) {
        if result == BatchDecodeResult::Completed {
            if let Some(start) = self.fetch_items_request_start_timestamp.take() {
                let elapsed = self.clock.now_ticks() - start;
                uma_histograms().record(REFRESH_ITEMS_LATENCY_HISTOGRAM, elapsed.in_millis());
            }
            self.set_current_items(items);
        }
    }

    /// `CancelPendingThumbnailRequests`.
    fn cancel_pending_thumbnail_requests(&self) {
        self.thumbnail_generation
            .set(self.thumbnail_generation.get().wrapping_add(1));
    }

    /// `IsCameraRollSettingEnabled`.
    fn is_camera_roll_setting_enabled(&self) -> bool {
        let camera_roll_feature_state = self
            .multidevice_setup_client
            .get_feature_state(Feature::kPhoneHubCameraRoll);
        camera_roll_feature_state == FeatureState::kEnabledByUser
    }

    /// `OnFeatureStatesChanged`.
    fn on_feature_states_changed(&self, _feature_states_map: &FeatureStatesMap) {
        if !self.is_camera_roll_setting_enabled() {
            // ClearCurrentItems() also computes the UI state.
            self.clear_current_items();
            self.cancel_pending_thumbnail_requests();
        } else {
            self.compute_and_update_ui_state();
        }
    }

    /// `OnConnectionStatusChanged`.
    fn on_connection_status_changed(&self) {
        if self.connection_manager.get_status() == Status::Disconnected {
            self.clear_current_items();
            self.cancel_pending_thumbnail_requests();
        }
    }

    /// `UpdateCameraRollAccessStateAndNotifyIfNeeded`.
    fn update_camera_roll_access_state_and_notify_if_needed(
        &self,
        access_state: &CameraRollAccessState,
    ) {
        let updated_storage_granted = access_state.storage_permission_granted;
        if self.is_android_storage_granted.get() != updated_storage_granted {
            self.is_android_storage_granted.set(updated_storage_granted);

            log_camera_roll_android_has_storage_access_permission(updated_storage_granted);
            self.compute_and_update_ui_state();
        }
    }

    /// The manager's own reference, for the callbacks.
    fn self_weak(&self) -> Weak<Self> {
        self.observer.0.clone()
    }
}

impl CameraRollManager for CameraRollManagerImpl {
    fn base(&self) -> &CameraRollManagerBase {
        &self.base
    }

    /// `DownloadItem`.
    fn download_item(&self, item_metadata: &CameraRollItemMetadata) {
        let request = FetchCameraRollItemDataRequest {
            metadata: Some(item_metadata.clone()),
            ..Default::default()
        };
        self.message_sender
            .send_fetch_camera_roll_item_data_request(&request);
    }

    /// `ComputeAndUpdateUiState`.
    fn compute_and_update_ui_state(&self) {
        if !self.is_android_storage_granted.get() {
            self.set_ui_state(CameraRollUiState::NoStoragePermission);
            self.notify_camera_roll_view_ui_state_updated();
            return;
        }

        let feature_state = self
            .multidevice_setup_client
            .get_feature_state(Feature::kPhoneHubCameraRoll);
        let ui_state = match feature_state {
            FeatureState::kDisabledByUser => CameraRollUiState::ShouldHide,
            FeatureState::kEnabledByUser => {
                if self.current_items().is_empty() {
                    CameraRollUiState::ShouldHide
                } else {
                    CameraRollUiState::ItemsVisible
                }
            }
            _ => CameraRollUiState::ShouldHide,
        };
        self.set_ui_state(ui_state);
        self.notify_camera_roll_view_ui_state_updated();
    }
}

impl ReceiverObserver for Observer {
    fn on_phone_status_snapshot_received(&self, phone_status_snapshot: PhoneStatusSnapshot) {
        if let Some(manager) = self.0.upgrade() {
            manager.on_phone_status_snapshot_received(&phone_status_snapshot);
        }
    }

    fn on_phone_status_update_received(&self, phone_status_update: PhoneStatusUpdate) {
        if let Some(manager) = self.0.upgrade() {
            manager.on_phone_status_update_received(&phone_status_update);
        }
    }

    fn on_fetch_camera_roll_items_response_received(
        &self,
        response: &FetchCameraRollItemsResponse,
    ) {
        if let Some(manager) = self.0.upgrade() {
            manager.on_fetch_camera_roll_items_response_received(response);
        }
    }

    fn on_fetch_camera_roll_item_data_response_received(
        &self,
        response: &FetchCameraRollItemDataResponse,
    ) {
        if let Some(manager) = self.0.upgrade() {
            manager.on_fetch_camera_roll_item_data_response_received(response);
        }
    }
}

impl MultiDeviceSetupClientObserver for Observer {
    fn on_feature_states_changed(&self, feature_states_map: &FeatureStatesMap) {
        if let Some(manager) = self.0.upgrade() {
            manager.on_feature_states_changed(feature_states_map);
        }
    }
}

impl ConnectionManagerObserver for Observer {
    fn on_connection_status_changed(&self) {
        if let Some(manager) = self.0.upgrade() {
            manager.on_connection_status_changed();
        }
    }
}

#[cfg(test)]
mod tests;
