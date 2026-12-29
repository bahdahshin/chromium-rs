// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/message_sender.h`.

use chromium_proto::chromeos::ash::components::phonehub::proto::phonehub_api::{
    FetchCameraRollItemDataRequest, FetchCameraRollItemsRequest,
    InitiateCameraRollItemTransferRequest, PingRequest,
};

/// Sends messages from the local device (this Chrome OS device) to the remote
/// device (the user's phone). Every method is pure virtual in C++, so this is a
/// trait; the implementation is not in this crate.
pub trait MessageSender {
    /// Sends whether the notification setting is enabled on the Chrome OS device.
    /// `attestation_certs` is `None` where the C++ passes a null pointer.
    fn send_cros_state(
        &self,
        notification_setting_enabled: bool,
        camera_roll_setting_enabled: bool,
        attestation_certs: Option<&[String]>,
    );

    /// Requests that the phone enables or disables Do Not Disturb mode.
    fn send_update_notification_mode_request(&self, do_not_disturb_enabled: bool);

    /// Requests that the phone enables or disables battery power saver mode.
    fn send_update_battery_mode_request(&self, battery_saver_mode_enabled: bool);

    /// Requests that the phone dismisses the notification with `notification_id`.
    fn send_dismiss_notification_request(&self, notification_id: i64);

    /// Requests that the phone sends `reply_text` as the reply to the notification
    /// with `notification_id`. The text is UTF-16, as `std::u16string` is in C++.
    fn send_notification_inline_reply_request(&self, notification_id: i64, reply_text: &[u16]);

    /// Requests that the phone shows the notification access setup.
    fn send_show_notification_access_setup_request(&self);

    /// Requests that the phone shows the feature access setup.
    fn send_feature_setup_request(&self, camera_roll: bool, notifications: bool);

    /// Requests that the phone enables or disables ringing.
    fn send_ring_device_request(&self, device_ringing_enabled: bool);

    /// Sends a request to fetch the latest set of camera roll items from the
    /// connected Android phone.
    fn send_fetch_camera_roll_items_request(&self, request: &FetchCameraRollItemsRequest);

    /// Sends a request to let the connected Android phone prepare for a
    /// full-quality file transfer of a photo or video item from the camera roll.
    fn send_fetch_camera_roll_item_data_request(&self, request: &FetchCameraRollItemDataRequest);

    /// Sends a request to let the connected Android phone start the file transfer
    /// of the requested camera roll item.
    fn send_initiate_camera_roll_item_transfer_request(
        &self,
        request: &InitiateCameraRollItemTransferRequest,
    );

    fn send_ping_request(&self, request: &PingRequest);
}
