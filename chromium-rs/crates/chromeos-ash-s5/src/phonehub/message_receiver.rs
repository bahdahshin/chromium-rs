// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/message_receiver.h` and `.cc`.

use std::rc::Rc;

use chromium_base::observers::ObserverList;
use chromium_proto::chromeos::ash::components::phonehub::proto::phonehub_api::{
    AppListIncrementalUpdate, AppListUpdate, AppStreamUpdate, FeatureSetupResponse,
    FetchCameraRollItemDataResponse, FetchCameraRollItemsResponse, PhoneStatusSnapshot,
    PhoneStatusUpdate,
};

/// `MessageReceiver::Observer`. The default methods do nothing, as the C++ ones
/// do. Messages are passed by value, as in C++, so each observer gets a copy.
pub trait Observer {
    /// Called when the remote phone's snapshot has been updated, which includes
    /// phone properties and notification updates.
    fn on_phone_status_snapshot_received(&self, _phone_status_snapshot: PhoneStatusSnapshot) {}

    /// Called when the remote phone status has been updated. It includes phone
    /// properties, updated notifications, and removed notifications.
    fn on_phone_status_update_received(&self, _phone_status_update: PhoneStatusUpdate) {}

    /// Called when the remote feature setup is finished on the remote phone.
    fn on_feature_setup_response_received(&self, _feature_setup_response: FeatureSetupResponse) {}

    /// Called when the remote phone sends the list of camera roll items that should
    /// be displayed via FetchCameraRollItemsResponse.
    fn on_fetch_camera_roll_items_response_received(
        &self,
        _response: &FetchCameraRollItemsResponse,
    ) {
    }

    /// Called when the remote phone acknowledges whether the requested camera roll
    /// item file data is ready to be transferred.
    fn on_fetch_camera_roll_item_data_response_received(
        &self,
        _response: &FetchCameraRollItemDataResponse,
    ) {
    }

    /// Called when the remote phone responds to the ping request from the
    /// Chromebook.
    fn on_ping_response_received(&self) {}

    /// Called when there is an update in the streamed app.
    fn on_app_stream_update_received(&self, _app_stream_update: AppStreamUpdate) {}

    /// Called when there is an update of streamable apps.
    fn on_app_list_update_received(&self, _app_list_update: AppListUpdate) {}

    /// Called when there is an incremental update to the apps list, that is an app
    /// added or removed.
    fn on_app_list_incremental_update_received(
        &self,
        _app_list_incremental_update: AppListIncrementalUpdate,
    ) {
    }
}

/// `MessageReceiver`: the base class that tells observers about the messages
/// from the remote phone. The class that parses the messages is not in this crate.
#[derive(Default)]
pub struct MessageReceiver {
    observer_list: ObserverList<dyn Observer>,
}

impl MessageReceiver {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.observer_list.add(observer);
    }

    pub fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.observer_list.remove(observer);
    }

    pub fn notify_phone_status_snapshot_received(
        &self,
        phone_status_snapshot: PhoneStatusSnapshot,
    ) {
        self.observer_list
            .notify(|o| o.on_phone_status_snapshot_received(phone_status_snapshot.clone()));
    }

    pub fn notify_phone_status_update_received(&self, phone_status_update: PhoneStatusUpdate) {
        self.observer_list
            .notify(|o| o.on_phone_status_update_received(phone_status_update.clone()));
    }

    pub fn notify_feature_setup_response_received(&self, response: FeatureSetupResponse) {
        self.observer_list
            .notify(|o| o.on_feature_setup_response_received(response.clone()));
    }

    pub fn notify_fetch_camera_roll_items_response_received(
        &self,
        response: &FetchCameraRollItemsResponse,
    ) {
        self.observer_list
            .notify(|o| o.on_fetch_camera_roll_items_response_received(response));
    }

    pub fn notify_fetch_camera_roll_item_data_response_received(
        &self,
        response: &FetchCameraRollItemDataResponse,
    ) {
        self.observer_list
            .notify(|o| o.on_fetch_camera_roll_item_data_response_received(response));
    }

    pub fn notify_ping_response_received(&self) {
        self.observer_list.notify(|o| o.on_ping_response_received());
    }

    pub fn notify_app_stream_update_received(&self, app_stream_update: AppStreamUpdate) {
        self.observer_list
            .notify(|o| o.on_app_stream_update_received(app_stream_update.clone()));
    }

    pub fn notify_app_list_update_received(&self, app_list_update: AppListUpdate) {
        self.observer_list
            .notify(|o| o.on_app_list_update_received(app_list_update.clone()));
    }

    pub fn notify_app_list_incremental_update_received(
        &self,
        app_list_incremental_update: AppListIncrementalUpdate,
    ) {
        self.observer_list.notify(|o| {
            o.on_app_list_incremental_update_received(app_list_incremental_update.clone())
        });
    }
}
