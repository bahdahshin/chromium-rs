// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/gcm_driver/gcm_app_handler.h` and `gcm_app_handler.cc`.
//!
//! [`GcmAppHandler`] is the interface that provides the handling and the event
//! routing of a GCM app. The C++ class has two functions with a body, and they
//! are the default methods of the trait.

use components_send_tab_to_self_s1::gcm_client::SendErrorDetails;
use components_send_tab_to_self_s1::gcm_message::IncomingMessage;

/// `gcm::GCMAppHandler`.
pub trait GcmAppHandler {
    /// `ShutdownHandler()`. Called during `GCMDriver::Shutdown()` for each app
    /// ID that is still registered to this handler. If several app IDs share a
    /// handler, this must be safe to call several times.
    fn shutdown_handler(&mut self);

    /// `OnStoreReset()`. Called when the GCM store is reset, which changes the
    /// device ID. Stored state of the registrations and InstanceIDs is deleted.
    fn on_store_reset(&mut self);

    /// `OnMessage(app_id, message)`. Called when a GCM message is received.
    fn on_message(&mut self, app_id: &str, message: &IncomingMessage);

    /// `OnMessagesDeleted(app_id)`. Called when some GCM messages have been
    /// deleted from the server.
    fn on_messages_deleted(&mut self, app_id: &str);

    /// `OnSendError(app_id, send_error_details)`. Called when a GCM message
    /// failed to be delivered.
    fn on_send_error(&mut self, app_id: &str, send_error_details: &SendErrorDetails);

    /// `OnMessageDecryptionFailed(app_id, message_id, error_message)`. Called
    /// when a message was received but its decryption failed. The default does
    /// nothing.
    fn on_message_decryption_failed(
        &mut self,
        _app_id: &str,
        _message_id: &str,
        _error_message: &str,
    ) {
    }

    /// `CanHandle(app_id)`. Asked of every handler when no handler has been
    /// added with the exact `app_id` of an incoming event. The first handler
    /// that returns true receives the event. The default is false.
    fn can_handle(&self, _app_id: &str) -> bool {
        false
    }
}
