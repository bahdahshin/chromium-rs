// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/camera_roll_manager_impl_unittest.cc`.
//!
//! The C++ fakes are written here with the calls that the tests make:
//! `FakeMessageSender`, `FakeCameraRollDownloadManager`, `FakeConnectionManager`,
//! `FakeMultiDeviceSetupClient` and the thumbnail decoder. The message receiver is
//! the real [`MessageReceiver`]. The task environment with mock time is a
//! [`TestClock`] that the manager reads.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use chromeos_ash_s10::camera_roll_manager::{
    CameraRollManager, CameraRollUiState, DownloadErrorType, Observer as CameraRollObserver,
};
use chromeos_ash_s16::connection_manager::{
    ConnectionManager, ConnectionManagerBase, Status,
};
use chromeos_ash_s5::phonehub::message_receiver::MessageReceiver;
use crate::test_support::FakeMultiDeviceSetupClient;
use chromeos_ash_s5::phonehub::message_sender::MessageSender;
use chromeos_ash_s7::camera_roll_download_manager::{
    CameraRollDownloadManager, CreatePayloadFilesResult,
};
use chromeos_ash_s7::camera_roll_item::CameraRollItem;
use chromeos_ash_s8::phonehub::camera_roll_thumbnail_decoder::{
    BatchDecodeResult, CameraRollThumbnailDecoder,
};
use chromeos_ash_s8::phonehub::util::histogram_util::CameraRollDownloadResult;
use chromeos_ash_s8::uma::histograms as download_result_histograms;
use chromium_base::time::{TestClock, Time, TimeDelta};
use chromium_mojom::chromeos::ash::services::multidevice_setup::public::mojom::multidevice_setup::{
    Feature, FeatureState,
};
use chromium_mojom::bindings::Handle;
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel_types::{
    FileTransferStatus, FileTransferUpdate, PayloadFiles,
};
use chromium_mojom::mojo::public::mojom::base::file::{File, ReadOnlyFile};
use chromium_proto::chromeos::ash::components::phonehub::proto::phonehub_api::{
    CameraRollAccessState, CameraRollItem as CameraRollItemProto,
    CameraRollItemMetadata, CameraRollItemThumbnail, CameraRollItemThumbnail_Format,
    FetchCameraRollItemDataRequest, FetchCameraRollItemDataResponse,
    FetchCameraRollItemDataResponse_FileAvailability, FetchCameraRollItemsRequest,
    FetchCameraRollItemsResponse, InitiateCameraRollItemTransferRequest, PhoneProperties,
    PhoneStatusSnapshot, PhoneStatusUpdate, PingRequest,
};
use third_party_api::skia::{AlphaType, Bitmap, ImageInfo, N32};
use ui_gfx_s1::image::Image;

use super::CameraRollManagerImpl;
use crate::uma::uma_histograms;

const REFRESH_ITEMS_LATENCY: &str = "PhoneHub.CameraRoll.Latency.RefreshItems";
const DOWNLOAD_RESULT: &str = "PhoneHub.CameraRoll.DownloadItem.Result";

/// `FakeMessageSender`. Records the three camera roll requests that the tests read;
/// the other requests are accepted and not recorded.
#[derive(Default)]
struct FakeMessageSender {
    fetch_items_requests: RefCell<Vec<FetchCameraRollItemsRequest>>,
    fetch_item_data_requests: RefCell<Vec<FetchCameraRollItemDataRequest>>,
    initiate_transfer_requests: RefCell<Vec<InitiateCameraRollItemTransferRequest>>,
}

impl MessageSender for FakeMessageSender {
    fn send_cros_state(&self, _: bool, _: bool, _: Option<&[String]>) {}
    fn send_update_notification_mode_request(&self, _: bool) {}
    fn send_update_battery_mode_request(&self, _: bool) {}
    fn send_dismiss_notification_request(&self, _: i64) {}
    fn send_notification_inline_reply_request(&self, _: i64, _: &[u16]) {}
    fn send_show_notification_access_setup_request(&self) {}
    fn send_feature_setup_request(&self, _: bool, _: bool) {}
    fn send_ring_device_request(&self, _: bool) {}

    fn send_fetch_camera_roll_items_request(&self, request: &FetchCameraRollItemsRequest) {
        self.fetch_items_requests.borrow_mut().push(request.clone());
    }

    fn send_fetch_camera_roll_item_data_request(&self, request: &FetchCameraRollItemDataRequest) {
        self.fetch_item_data_requests
            .borrow_mut()
            .push(request.clone());
    }

    fn send_initiate_camera_roll_item_transfer_request(
        &self,
        request: &InitiateCameraRollItemTransferRequest,
    ) {
        self.initiate_transfer_requests
            .borrow_mut()
            .push(request.clone());
    }

    fn send_ping_request(&self, _: &PingRequest) {}
}

/// `FakeConnectionManager`. The registration result is set by the test. The
/// update callbacks of the registered payloads are kept, so that the test can send
/// updates.
type UpdateCallback = Box<dyn FnMut(FileTransferUpdate)>;
type HostSeenCallback = Box<dyn FnOnce(Option<Time>)>;
type BatchCallback = Box<dyn FnOnce(BatchDecodeResult, Vec<CameraRollItem>)>;

struct FakeConnectionManager {
    base: ConnectionManagerBase,
    status: Cell<Status>,
    register_payload_file_result: Cell<bool>,
    update_callbacks: RefCell<BTreeMap<i64, UpdateCallback>>,
    host_last_seen_callbacks: RefCell<Vec<HostSeenCallback>>,
}

impl FakeConnectionManager {
    fn new() -> Self {
        Self {
            base: ConnectionManagerBase::default(),
            status: Cell::new(Status::Disconnected),
            register_payload_file_result: Cell::new(true),
            update_callbacks: RefCell::new(BTreeMap::new()),
            host_last_seen_callbacks: RefCell::new(Vec::new()),
        }
    }

    fn set_status(&self, status: Status) {
        if self.status.get() == status {
            return;
        }
        self.status.set(status);
        self.notify_status_changed();
    }

    fn set_register_payload_file_result(&self, result: bool) {
        self.register_payload_file_result.set(result);
    }

    fn send_file_transfer_update(&self, update: FileTransferUpdate) {
        let payload_id = update.payload_id;
        let mut callback = self
            .update_callbacks
            .borrow_mut()
            .remove(&payload_id)
            .expect("a registered payload");
        callback(update);
        self.update_callbacks
            .borrow_mut()
            .insert(payload_id, callback);
    }
}

impl ConnectionManager for FakeConnectionManager {
    fn base(&self) -> &ConnectionManagerBase {
        &self.base
    }

    fn get_status(&self) -> Status {
        self.status.get()
    }

    fn attempt_nearby_connection(&self) -> bool {
        if self.status.get() == Status::Disconnected {
            self.set_status(Status::Connecting);
            return true;
        }
        false
    }

    fn disconnect(&self) {
        self.set_status(Status::Disconnected);
    }

    fn send_message(&self, _payload: &[u8]) {}

    fn register_payload_file(
        &self,
        payload_id: i64,
        _payload_files: PayloadFiles,
        file_transfer_update_callback: Box<dyn FnMut(FileTransferUpdate)>,
        registration_result_callback: Box<dyn FnOnce(bool)>,
    ) {
        let result = self.register_payload_file_result.get();
        registration_result_callback(result);
        if result {
            self.update_callbacks
                .borrow_mut()
                .insert(payload_id, file_transfer_update_callback);
        }
    }

    fn get_host_last_seen_timestamp(&self, callback: Box<dyn FnOnce(Option<Time>)>) {
        self.host_last_seen_callbacks.borrow_mut().push(callback);
    }
}

/// The payload files of a created download. The fake connection manager does not
/// read them, so the handles are only numbers.
fn fake_payload_files() -> PayloadFiles {
    PayloadFiles {
        input_file: ReadOnlyFile {
            fd: Handle(1),
            r#async: false,
        },
        output_file: File {
            fd: Handle(2),
            r#async: false,
        },
    }
}

#[derive(Default)]
struct DownloadState {
    expected_create_result: Cell<Option<CreatePayloadFilesResult>>,
    /// The transfer updates of each payload. A payload is added when its files are
    /// created, and removed by `delete_file`.
    updates: RefCell<BTreeMap<i64, Vec<FileTransferUpdate>>>,
}

/// `FakeCameraRollDownloadManager`. The handle can be cloned: the manager owns one
/// copy, and the test reads the other.
#[derive(Clone, Default)]
struct FakeCameraRollDownloadManager(Rc<DownloadState>);

impl FakeCameraRollDownloadManager {
    fn set_expected_create_payload_files_result(&self, result: CreatePayloadFilesResult) {
        self.0.expected_create_result.set(Some(result));
    }

    fn get_file_transfer_updates(&self, payload_id: i64) -> Vec<FileTransferUpdate> {
        self.0
            .updates
            .borrow()
            .get(&payload_id)
            .cloned()
            .expect("a payload with updates")
    }
}

impl CameraRollDownloadManager for FakeCameraRollDownloadManager {
    fn create_payload_files(
        &self,
        payload_id: i64,
        _item_metadata: &CameraRollItemMetadata,
        payload_files_callback: chromeos_ash_s7::camera_roll_download_manager::CreatePayloadFilesCallback,
    ) {
        let result = self
            .0
            .expected_create_result
            .get()
            .unwrap_or(CreatePayloadFilesResult::Success);
        let payload_files = if result == CreatePayloadFilesResult::Success {
            self.0.updates.borrow_mut().entry(payload_id).or_default();
            Some(fake_payload_files())
        } else {
            None
        };
        payload_files_callback(result, payload_files);
    }

    fn update_download_progress(&self, update: FileTransferUpdate) {
        self.0
            .updates
            .borrow_mut()
            .get_mut(&update.payload_id)
            .expect("a payload with files")
            .push(update);
    }

    fn delete_file(&self, payload_id: i64) {
        self.0.updates.borrow_mut().remove(&payload_id);
    }
}

#[derive(Default)]
struct ThumbnailState {
    last_response: RefCell<FetchCameraRollItemsResponse>,
    pending_callback: RefCell<Option<BatchCallback>>,
}

/// `FakeThumbnailDecoder`. The handle can be cloned, as for the download manager.
#[derive(Clone, Default)]
struct FakeThumbnailDecoder(Rc<ThumbnailState>);

impl FakeThumbnailDecoder {
    /// `CompletePendingCallback`. A completed batch gets one item for each item of
    /// the last response, each with a thumbnail.
    fn complete_pending_callback(&self, result: BatchDecodeResult) {
        let items = if result == BatchDecodeResult::Completed {
            self.0
                .last_response
                .borrow()
                .items
                .iter()
                .map(|item| CameraRollItem::new(item.metadata().clone(), test_thumbnail()))
                .collect()
        } else {
            Vec::new()
        };
        let callback = self
            .0
            .pending_callback
            .borrow_mut()
            .take()
            .expect("a pending callback");
        callback(result, items);
    }
}

impl CameraRollThumbnailDecoder<CameraRollItem> for FakeThumbnailDecoder {
    fn batch_decode(
        &self,
        response: &FetchCameraRollItemsResponse,
        _current_items: &[CameraRollItem],
        callback: BatchCallback,
    ) {
        if self.0.pending_callback.borrow().is_some() {
            self.complete_pending_callback(BatchDecodeResult::Cancelled);
        }
        *self.0.last_response.borrow_mut() = response.clone();
        *self.0.pending_callback.borrow_mut() = Some(callback);
    }
}

/// A 1x1 image, which is not empty.
fn test_thumbnail() -> Image {
    let info = ImageInfo {
        width: 1,
        height: 1,
        color_type: N32,
        alpha_type: AlphaType::Premul,
        color_space: None,
    };
    let bitmap = Bitmap::from_pixels(info, 4, vec![0; 4]).expect("valid 1x1 bitmap");
    Image::create_from_1x_bitmap(bitmap).expect("valid image")
}

/// `FakeObserver`.
#[derive(Default)]
struct FakeObserver {
    ui_state_updated_count: Cell<usize>,
    last_download_error: Cell<Option<DownloadErrorType>>,
}

impl CameraRollObserver for FakeObserver {
    fn on_camera_roll_view_ui_state_updated(&self) {
        self.ui_state_updated_count
            .set(self.ui_state_updated_count.get() + 1);
    }

    fn on_camera_roll_download_error(
        &self,
        error_type: DownloadErrorType,
        _metadata: &CameraRollItemMetadata,
    ) {
        self.last_download_error.set(Some(error_type));
    }
}

/// `PopulateItemProto`.
fn item_proto(key: &str) -> CameraRollItemProto {
    CameraRollItemProto {
        metadata: Some(CameraRollItemMetadata {
            key: key.to_owned(),
            mime_type: "image/png".to_owned(),
            last_modified_millis: 123_456_789,
            file_size_bytes: 123_456_789,
            ..Default::default()
        }),
        thumbnail: Some(CameraRollItemThumbnail {
            format: CameraRollItemThumbnail_Format::JPEG,
            data: b"encoded_thumbnail_data".to_vec(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn response_with_keys(keys: &[&str]) -> FetchCameraRollItemsResponse {
    FetchCameraRollItemsResponse {
        items: keys.iter().map(|key| item_proto(key)).collect(),
        ..Default::default()
    }
}

/// `VerifyMetadataEqual`.
fn verify_metadata_equal(expected: &CameraRollItemMetadata, actual: &CameraRollItemMetadata) {
    assert_eq!(expected.key, actual.key);
    assert_eq!(expected.mime_type, actual.mime_type);
    assert_eq!(expected.last_modified_millis, actual.last_modified_millis);
    assert_eq!(expected.file_size_bytes, actual.file_size_bytes);
}

struct Harness {
    clock: TestClock,
    receiver: MessageReceiver,
    sender: Rc<FakeMessageSender>,
    setup_client: Rc<FakeMultiDeviceSetupClient>,
    connection: Rc<FakeConnectionManager>,
    download: FakeCameraRollDownloadManager,
    decoder: FakeThumbnailDecoder,
    observer: Rc<FakeObserver>,
    manager: Rc<CameraRollManagerImpl>,
    android_storage_permission_granted: Cell<bool>,
}

impl Harness {
    /// `CameraRollManagerImplTest::SetUp`: the feature is enabled by the user, and the
    /// phone has not sent its state yet.
    fn new() -> Self {
        let clock = TestClock::default();
        let receiver = MessageReceiver::new();
        let sender = Rc::new(FakeMessageSender::default());
        let setup_client = Rc::new(FakeMultiDeviceSetupClient::new());
        setup_client.set_feature_state(Feature::kPhoneHubCameraRoll, FeatureState::kEnabledByUser);
        let connection = Rc::new(FakeConnectionManager::new());
        let download = FakeCameraRollDownloadManager::default();
        let decoder = FakeThumbnailDecoder::default();
        let manager = CameraRollManagerImpl::with_dependencies(
            &receiver,
            sender.clone(),
            setup_client.clone(),
            connection.clone(),
            Box::new(download.clone()),
            Box::new(decoder.clone()),
            Rc::new(clock.clone()),
        );
        let observer = Rc::new(FakeObserver::default());
        let observer_dyn: Rc<dyn CameraRollObserver> = observer.clone();
        manager.add_observer(&observer_dyn);
        Self {
            clock,
            receiver,
            sender,
            setup_client,
            connection,
            download,
            decoder,
            observer,
            manager,
            android_storage_permission_granted: Cell::new(true),
        }
    }

    fn access_state(&self) -> CameraRollAccessState {
        CameraRollAccessState {
            storage_permission_granted: self.android_storage_permission_granted.get(),
            ..Default::default()
        }
    }

    fn send_phone_status_snapshot(&self) {
        let snapshot = PhoneStatusSnapshot {
            properties: Some(PhoneProperties {
                camera_roll_access_state: Some(self.access_state()),
                ..Default::default()
            }),
            ..Default::default()
        };
        self.receiver
            .notify_phone_status_snapshot_received(snapshot);
    }

    fn send_phone_status_update(&self, has_camera_roll_updates: bool) {
        let update = PhoneStatusUpdate {
            properties: Some(PhoneProperties {
                camera_roll_access_state: Some(self.access_state()),
                ..Default::default()
            }),
            has_camera_roll_updates,
            ..Default::default()
        };
        self.receiver.notify_phone_status_update_received(update);
    }

    fn send_fetch_camera_roll_item_data_response(
        &self,
        metadata: &CameraRollItemMetadata,
        file_availability: FetchCameraRollItemDataResponse_FileAvailability,
        payload_id: i64,
    ) {
        let response = FetchCameraRollItemDataResponse {
            metadata: Some(metadata.clone()),
            file_availability,
            payload_id,
            ..Default::default()
        };
        self.receiver
            .notify_fetch_camera_roll_item_data_response_received(&response);
    }

    fn send_file_transfer_update(
        &self,
        payload_id: i64,
        status: FileTransferStatus,
        total_bytes: u64,
        bytes_transferred: u64,
    ) {
        self.connection
            .send_file_transfer_update(FileTransferUpdate {
                payload_id,
                status,
                total_bytes,
                bytes_transferred,
            });
    }

    /// `VerifyFileTransferProgress`: checks the last update that the download manager
    /// received for the payload.
    fn verify_file_transfer_progress(
        &self,
        payload_id: i64,
        status: FileTransferStatus,
        total_bytes: u64,
        bytes_transferred: u64,
    ) {
        let updates = self.download.get_file_transfer_updates(payload_id);
        let latest = updates.last().expect("an update");
        assert_eq!(payload_id, latest.payload_id);
        assert_eq!(status, latest.status);
        assert_eq!(total_bytes, latest.total_bytes);
        assert_eq!(bytes_transferred, latest.bytes_transferred);
    }

    /// `SetCurrentItems`: the phone sends the items, and the thumbnails decode.
    fn set_current_items(&self, keys: &[&str]) {
        self.receiver
            .notify_fetch_camera_roll_items_response_received(&response_with_keys(keys));
        self.complete_thumbnail_decoding(BatchDecodeResult::Completed);
    }

    fn complete_thumbnail_decoding(&self, result: BatchDecodeResult) {
        self.decoder.complete_pending_callback(result);
    }

    fn set_camera_roll_feature_state(&self, feature_state: FeatureState) {
        self.setup_client
            .set_feature_state(Feature::kPhoneHubCameraRoll, feature_state);
    }

    /// `VerifyCurrentItemsMatchResponse`.
    fn verify_current_items_match_response(&self, response: &FetchCameraRollItemsResponse) {
        let items = self.manager.current_items();
        assert_eq!(response.items.len(), items.len());
        for (index, current_item) in items.iter().enumerate() {
            verify_metadata_equal(response.items[index].metadata(), current_item.metadata());
            assert!(!current_item.thumbnail().is_empty());
        }
    }

    fn ui_state_updated_count(&self) -> usize {
        self.observer.ui_state_updated_count.get()
    }

    fn current_items_count(&self) -> usize {
        self.manager.current_items().len()
    }

    fn fetch_items_request_count(&self) -> usize {
        self.sender.fetch_items_requests.borrow().len()
    }

    fn last_fetch_items_request(&self) -> FetchCameraRollItemsRequest {
        self.sender
            .fetch_items_requests
            .borrow()
            .last()
            .cloned()
            .expect("a fetch request")
    }

    fn fetch_item_data_request_count(&self) -> usize {
        self.sender.fetch_item_data_requests.borrow().len()
    }

    fn last_fetch_item_data_request(&self) -> FetchCameraRollItemDataRequest {
        self.sender
            .fetch_item_data_requests
            .borrow()
            .last()
            .cloned()
            .expect("a fetch item data request")
    }

    fn initiate_transfer_request_count(&self) -> usize {
        self.sender.initiate_transfer_requests.borrow().len()
    }

    fn last_initiate_transfer_request(&self) -> InitiateCameraRollItemTransferRequest {
        self.sender
            .initiate_transfer_requests
            .borrow()
            .last()
            .cloned()
            .expect("an initiate transfer request")
    }

    fn last_download_error(&self) -> DownloadErrorType {
        self.observer
            .last_download_error
            .get()
            .expect("a download error")
    }

    /// The download result of `DownloadItem`, as recorded in the thread's histograms.
    fn download_result_count(&self, result: CameraRollDownloadResult) -> usize {
        download_result_histograms().count(DOWNLOAD_RESULT, result as i64)
    }

    /// `DownloadItem` of the last current item.
    fn download_last_item(&self) -> CameraRollItemMetadata {
        let items = self.manager.current_items();
        items.last().expect("a current item").metadata().clone()
    }
}

fn advance(clock: &TestClock, seconds: i64) {
    clock.advance(TimeDelta::from_secs(seconds));
}

#[test]
fn on_camera_roll_items_received() {
    let h = Harness::new();
    h.send_phone_status_snapshot();

    advance(&h.clock, 10);
    let response = response_with_keys(&["key3", "key2", "key1"]);
    h.receiver
        .notify_fetch_camera_roll_items_response_received(&response);
    h.complete_thumbnail_decoding(BatchDecodeResult::Completed);

    assert_eq!(2, h.ui_state_updated_count());
    h.verify_current_items_match_response(&response);
    assert_eq!(
        vec![10_000],
        uma_histograms().samples(REFRESH_ITEMS_LATENCY)
    );
}

#[test]
fn on_camera_roll_items_received_with_cancelled_thumbnail_decoding_request() {
    let h = Harness::new();
    h.send_phone_status_snapshot();

    advance(&h.clock, 10);
    let response = response_with_keys(&["key3", "key2", "key1"]);
    h.receiver
        .notify_fetch_camera_roll_items_response_received(&response);
    h.complete_thumbnail_decoding(BatchDecodeResult::Cancelled);

    assert_eq!(1, h.ui_state_updated_count());
    assert_eq!(0, h.current_items_count());
    assert!(uma_histograms().samples(REFRESH_ITEMS_LATENCY).is_empty());
}

#[test]
fn on_camera_roll_items_received_with_pending_thumbnail_decoded_request() {
    let h = Harness::new();
    h.send_phone_status_snapshot();

    advance(&h.clock, 10);
    let first_response = response_with_keys(&["key2", "key1"]);
    h.receiver
        .notify_fetch_camera_roll_items_response_received(&first_response);

    advance(&h.clock, 5);
    let second_response = response_with_keys(&["key4", "key3"]);
    h.receiver
        .notify_fetch_camera_roll_items_response_received(&second_response);
    h.complete_thumbnail_decoding(BatchDecodeResult::Completed);

    // The first thumbnail decode request is cancelled, and the current item set is
    // updated once, after the second request completes.
    assert_eq!(2, h.ui_state_updated_count());
    h.verify_current_items_match_response(&second_response);
    assert_eq!(
        vec![15_000],
        uma_histograms().samples(REFRESH_ITEMS_LATENCY)
    );
}

#[test]
fn on_camera_roll_items_received_with_existing_items() {
    let h = Harness::new();
    h.send_phone_status_snapshot();
    advance(&h.clock, 10);
    let first_response = response_with_keys(&["key3", "key2", "key1"]);
    h.receiver
        .notify_fetch_camera_roll_items_response_received(&first_response);
    h.complete_thumbnail_decoding(BatchDecodeResult::Completed);
    h.verify_current_items_match_response(&first_response);

    h.send_phone_status_update(true);
    advance(&h.clock, 5);
    // Thumbnails are not sent with the proto if an item's data is already available
    // and up to date.
    let mut second_response = response_with_keys(&["key4", "key3", "key2"]);
    second_response.items[1].thumbnail = None;
    second_response.items[2].thumbnail = None;
    h.receiver
        .notify_fetch_camera_roll_items_response_received(&second_response);
    h.complete_thumbnail_decoding(BatchDecodeResult::Completed);

    assert_eq!(3, h.ui_state_updated_count());
    h.verify_current_items_match_response(&second_response);
    let samples = uma_histograms().samples(REFRESH_ITEMS_LATENCY);
    assert_eq!(1, samples.iter().filter(|&&s| s == 10_000).count());
    assert_eq!(1, samples.iter().filter(|&&s| s == 5_000).count());
}

#[test]
fn on_phone_status_update_received_without_camera_roll_updates() {
    let h = Harness::new();
    h.send_phone_status_update(false);

    assert_eq!(0, h.fetch_items_request_count());
    assert_eq!(CameraRollUiState::ShouldHide, h.manager.ui_state());
    assert_eq!(1, h.ui_state_updated_count());
}

#[test]
fn on_phone_status_update_received_with_camera_roll_updates() {
    let h = Harness::new();
    h.send_phone_status_update(true);

    assert_eq!(1, h.fetch_items_request_count());
    assert_eq!(0, h.last_fetch_items_request().current_item_metadata.len());
    assert_eq!(CameraRollUiState::ShouldHide, h.manager.ui_state());
    assert_eq!(1, h.ui_state_updated_count());
}

#[test]
fn on_phone_status_update_received_with_existing_items() {
    let h = Harness::new();
    h.set_current_items(&["key1", "key2", "key3"]);

    h.send_phone_status_update(true);

    assert_eq!(1, h.fetch_items_request_count());
    assert_eq!(CameraRollUiState::ItemsVisible, h.manager.ui_state());
    assert_eq!(2, h.ui_state_updated_count());
    let request = h.last_fetch_items_request();
    assert_eq!(3, request.current_item_metadata.len());
    let items = h.manager.current_items();
    for (index, item) in items.iter().enumerate() {
        verify_metadata_equal(item.metadata(), &request.current_item_metadata[index]);
    }
}

#[test]
fn on_phone_status_update_received_with_camera_roll_settings_disabled() {
    let h = Harness::new();
    h.set_camera_roll_feature_state(FeatureState::kDisabledByUser);
    h.set_current_items(&["key1", "key2"]);

    h.send_phone_status_update(true);

    assert_eq!(0, h.fetch_items_request_count());
    assert_eq!(CameraRollUiState::ShouldHide, h.manager.ui_state());
    assert_eq!(4, h.ui_state_updated_count());
    assert_eq!(0, h.current_items_count());
}

#[test]
fn on_phone_status_update_received_without_storage_permission() {
    let h = Harness::new();
    h.set_current_items(&["key1", "key2"]);
    h.android_storage_permission_granted.set(false);

    h.send_phone_status_update(false);

    assert_eq!(0, h.fetch_items_request_count());
    assert_eq!(CameraRollUiState::NoStoragePermission, h.manager.ui_state());
    assert_eq!(2, h.ui_state_updated_count());
    assert_eq!(0, h.current_items_count());
}

#[test]
fn on_phone_status_snapshot_received() {
    let h = Harness::new();
    h.send_phone_status_snapshot();

    assert_eq!(1, h.fetch_items_request_count());
    assert_eq!(CameraRollUiState::ShouldHide, h.manager.ui_state());
    assert_eq!(1, h.ui_state_updated_count());
}

#[test]
fn on_phone_status_snapshot_received_with_camera_roll_setting_disabled() {
    let h = Harness::new();
    h.set_camera_roll_feature_state(FeatureState::kDisabledByUser);
    h.set_current_items(&["key1", "key2"]);

    h.send_phone_status_snapshot();

    assert_eq!(0, h.fetch_items_request_count());
    assert_eq!(CameraRollUiState::ShouldHide, h.manager.ui_state());
    assert_eq!(4, h.ui_state_updated_count());
    assert_eq!(0, h.current_items_count());
}

#[test]
fn on_phone_status_snapshot_received_without_storage_permission() {
    let h = Harness::new();
    h.set_current_items(&["key1", "key2"]);
    h.android_storage_permission_granted.set(false);

    h.send_phone_status_snapshot();

    assert_eq!(0, h.fetch_items_request_count());
    assert_eq!(CameraRollUiState::NoStoragePermission, h.manager.ui_state());
    assert_eq!(2, h.ui_state_updated_count());
    assert_eq!(0, h.current_items_count());
}

#[test]
fn on_feature_states_changed_to_disabled() {
    let h = Harness::new();
    h.send_phone_status_snapshot();
    h.set_current_items(&["key1", "key2"]);

    h.set_camera_roll_feature_state(FeatureState::kDisabledByUser);

    assert_eq!(CameraRollUiState::ShouldHide, h.manager.ui_state());
    assert_eq!(3, h.ui_state_updated_count());
    assert_eq!(0, h.current_items_count());
}

#[test]
fn feature_prohibited_by_policy() {
    let h = Harness::new();
    h.set_camera_roll_feature_state(FeatureState::kProhibitedByPolicy);

    h.send_phone_status_snapshot();

    assert_eq!(CameraRollUiState::ShouldHide, h.manager.ui_state());
}

#[test]
fn download_item() {
    let h = Harness::new();
    h.set_current_items(&["key1"]);
    let item_to_download = h.download_last_item();

    // Request to download the item that was added.
    h.manager.download_item(&item_to_download);
    assert_eq!(1, h.fetch_item_data_request_count());
    assert_eq!(
        "key1",
        h.last_fetch_item_data_request()
            .metadata
            .unwrap_or_default()
            .key
    );

    // The manager initiates the transfer after the FetchCameraRollItemDataResponse.
    h.send_fetch_camera_roll_item_data_response(
        &item_to_download,
        FetchCameraRollItemDataResponse_FileAvailability::AVAILABLE,
        1234,
    );
    assert_eq!(1, h.initiate_transfer_request_count());
    let initiate = h.last_initiate_transfer_request();
    assert_eq!("key1", initiate.metadata.unwrap_or_default().key);
    assert_eq!(1234, initiate.payload_id);

    // The manager is ready to receive updates of the item transfer.
    h.send_file_transfer_update(1234, FileTransferStatus::kInProgress, 1000, 200);
    h.verify_file_transfer_progress(1234, FileTransferStatus::kInProgress, 1000, 200);

    h.send_file_transfer_update(1234, FileTransferStatus::kSuccess, 1000, 1000);
    h.verify_file_transfer_progress(1234, FileTransferStatus::kSuccess, 1000, 1000);
    assert_eq!(
        1,
        h.download_result_count(CameraRollDownloadResult::Success)
    );
}

#[test]
fn download_item_and_current_items_changed() {
    let h = Harness::new();
    h.set_current_items(&["key1"]);
    let item_to_download = h.download_last_item();

    h.manager.download_item(&item_to_download);
    h.send_fetch_camera_roll_item_data_response(
        &item_to_download,
        FetchCameraRollItemDataResponse_FileAvailability::AVAILABLE,
        1234,
    );
    h.send_file_transfer_update(1234, FileTransferStatus::kInProgress, 1000, 200);

    // The item being downloaded is no longer in the current item set, but the
    // download still finishes normally.
    h.send_phone_status_update(true);
    h.set_current_items(&["key2"]);
    h.send_file_transfer_update(1234, FileTransferStatus::kSuccess, 1000, 1000);

    h.verify_file_transfer_progress(1234, FileTransferStatus::kSuccess, 1000, 1000);
}

#[test]
fn download_item_when_file_no_longer_available_on_phone() {
    let h = Harness::new();
    h.set_current_items(&["key1"]);
    let item_to_download = h.download_last_item();

    h.manager.download_item(&item_to_download);
    h.send_fetch_camera_roll_item_data_response(
        &item_to_download,
        FetchCameraRollItemDataResponse_FileAvailability::NOT_FOUND,
        1234,
    );

    assert_eq!(0, h.initiate_transfer_request_count());
    assert_eq!(
        1,
        h.download_result_count(CameraRollDownloadResult::FileNotAvailable)
    );
}

#[test]
fn download_item_failed_with_invalid_file_name() {
    let h = Harness::new();
    h.set_current_items(&["key1"]);
    let item_to_download = h.download_last_item();

    h.manager.download_item(&item_to_download);
    h.download
        .set_expected_create_payload_files_result(CreatePayloadFilesResult::InvalidFileName);
    h.send_fetch_camera_roll_item_data_response(
        &item_to_download,
        FetchCameraRollItemDataResponse_FileAvailability::AVAILABLE,
        1234,
    );

    assert_eq!(0, h.initiate_transfer_request_count());
    assert_eq!(DownloadErrorType::GenericError, h.last_download_error());
    assert_eq!(
        1,
        h.download_result_count(CameraRollDownloadResult::InvalidFileName)
    );
}

#[test]
fn download_item_failed_with_insufficient_storage() {
    let h = Harness::new();
    h.set_current_items(&["key1"]);
    let item_to_download = h.download_last_item();

    h.manager.download_item(&item_to_download);
    h.download
        .set_expected_create_payload_files_result(CreatePayloadFilesResult::InsufficientDiskSpace);
    h.send_fetch_camera_roll_item_data_response(
        &item_to_download,
        FetchCameraRollItemDataResponse_FileAvailability::AVAILABLE,
        1234,
    );

    assert_eq!(0, h.initiate_transfer_request_count());
    assert_eq!(
        DownloadErrorType::InsufficientStorage,
        h.last_download_error()
    );
    assert_eq!(
        1,
        h.download_result_count(CameraRollDownloadResult::InsufficientDiskSpace)
    );
}

#[test]
fn download_item_failed_with_duplicated_payload_id() {
    let h = Harness::new();
    h.set_current_items(&["key1"]);
    let item_to_download = h.download_last_item();

    h.manager.download_item(&item_to_download);
    h.download
        .set_expected_create_payload_files_result(CreatePayloadFilesResult::PayloadAlreadyExists);
    h.send_fetch_camera_roll_item_data_response(
        &item_to_download,
        FetchCameraRollItemDataResponse_FileAvailability::AVAILABLE,
        1234,
    );

    assert_eq!(0, h.initiate_transfer_request_count());
    assert_eq!(DownloadErrorType::GenericError, h.last_download_error());
    assert_eq!(
        1,
        h.download_result_count(CameraRollDownloadResult::PayloadAlreadyExists)
    );
}

#[test]
fn download_item_failed_with_duplicated_file_path() {
    let h = Harness::new();
    h.set_current_items(&["key1"]);
    let item_to_download = h.download_last_item();

    h.manager.download_item(&item_to_download);
    h.download
        .set_expected_create_payload_files_result(CreatePayloadFilesResult::NotUniqueFilePath);
    h.send_fetch_camera_roll_item_data_response(
        &item_to_download,
        FetchCameraRollItemDataResponse_FileAvailability::AVAILABLE,
        1234,
    );

    assert_eq!(0, h.initiate_transfer_request_count());
    assert_eq!(DownloadErrorType::GenericError, h.last_download_error());
    assert_eq!(
        1,
        h.download_result_count(CameraRollDownloadResult::NotUniqueFilePath)
    );
}

#[test]
fn download_item_transfer_failed() {
    let h = Harness::new();
    h.set_current_items(&["key1"]);
    let item_to_download = h.download_last_item();

    h.manager.download_item(&item_to_download);
    h.send_fetch_camera_roll_item_data_response(
        &item_to_download,
        FetchCameraRollItemDataResponse_FileAvailability::AVAILABLE,
        1234,
    );
    h.send_file_transfer_update(1234, FileTransferStatus::kInProgress, 1000, 200);
    h.send_file_transfer_update(1234, FileTransferStatus::kFailure, 0, 0);

    assert_eq!(
        DownloadErrorType::NetworkConnection,
        h.last_download_error()
    );
    assert_eq!(
        1,
        h.download_result_count(CameraRollDownloadResult::TransferFailed)
    );
}

#[test]
fn download_item_transfer_canceled() {
    let h = Harness::new();
    h.set_current_items(&["key1"]);
    let item_to_download = h.download_last_item();

    h.manager.download_item(&item_to_download);
    h.send_fetch_camera_roll_item_data_response(
        &item_to_download,
        FetchCameraRollItemDataResponse_FileAvailability::AVAILABLE,
        1234,
    );
    h.send_file_transfer_update(1234, FileTransferStatus::kInProgress, 1000, 200);
    h.send_file_transfer_update(1234, FileTransferStatus::kCanceled, 0, 0);

    assert_eq!(
        DownloadErrorType::NetworkConnection,
        h.last_download_error()
    );
    assert_eq!(
        1,
        h.download_result_count(CameraRollDownloadResult::TransferCanceled)
    );
}

#[test]
fn download_item_and_register_payload_file_fail() {
    let h = Harness::new();
    h.set_current_items(&["key1"]);
    let item_to_download = h.download_last_item();

    h.manager.download_item(&item_to_download);
    h.connection.set_register_payload_file_result(false);
    h.send_fetch_camera_roll_item_data_response(
        &item_to_download,
        FetchCameraRollItemDataResponse_FileAvailability::AVAILABLE,
        1234,
    );

    assert_eq!(0, h.initiate_transfer_request_count());
    assert_eq!(
        1,
        h.download_result_count(CameraRollDownloadResult::TargetFileNotAccessible)
    );
}

#[test]
fn items_cleared_when_device_disconnected() {
    let h = Harness::new();
    h.connection.set_status(Status::Connected);

    h.receiver
        .notify_fetch_camera_roll_items_response_received(&response_with_keys(&[
            "key3", "key2", "key1",
        ]));
    h.complete_thumbnail_decoding(BatchDecodeResult::Completed);

    assert_eq!(3, h.current_items_count());

    h.connection.set_status(Status::Disconnected);

    assert_eq!(0, h.current_items_count());
}
