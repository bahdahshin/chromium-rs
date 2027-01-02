// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/gcm/engine/gcm_store.h` and its `.cc`.
//!
//! `GCMStore` is a pure interface, so it becomes the trait [`GcmStore`]. Its
//! callbacks are boxed `FnOnce`s. The `MCSMessage` class of `gcm/base` is not
//! ported yet, so the trait takes it as the associated type `Message`.

use std::collections::BTreeMap;

use chromium_base::time::{Time, TimeDelta};

use crate::mcs_proto::MessageLite;

/// `GCMStore::StoreOpenMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StoreOpenMode {
    #[default]
    DoNotCreate,
    CreateIfMissing,
}

/// `GCMStore::OutgoingMessageMap`: messages by persistent id, in key order.
pub type OutgoingMessageMap = BTreeMap<String, Box<dyn MessageLite>>;

/// `GCMStore::PersistentIdList`.
pub type PersistentIdList = Vec<String>;

/// `GCMStore::UpdateCallback`.
pub type UpdateCallback = Box<dyn FnOnce(bool)>;

/// `GCMStore::LoadCallback`.
pub type LoadCallback = Box<dyn FnOnce(Box<LoadResult>)>;

/// `GCMStore::LoadResult`: the data that `Load` returns.
#[derive(Default)]
pub struct LoadResult {
    pub success: bool,
    pub store_does_not_exist: bool,
    pub device_android_id: u64,
    pub device_security_token: u64,
    pub registrations: BTreeMap<String, String>,
    pub incoming_messages: Vec<String>,
    pub outgoing_messages: OutgoingMessageMap,
    pub gservices_settings: BTreeMap<String, String>,
    pub gservices_digest: String,
    pub last_checkin_time: Time,
    pub instance_id_data: BTreeMap<String, String>,
}

impl LoadResult {
    /// `Reset()`: clears the data and the flags. The last check-in time is
    /// the null time, which is `Time::FromInternalValue(0)`.
    pub fn reset(&mut self) {
        self.device_android_id = 0;
        self.device_security_token = 0;
        self.registrations.clear();
        self.incoming_messages.clear();
        self.outgoing_messages.clear();
        self.gservices_settings.clear();
        self.gservices_digest.clear();
        self.last_checkin_time = Time::from_origin(TimeDelta::from_micros(0));
        self.success = false;
        self.store_does_not_exist = false;
        self.instance_id_data.clear();
    }
}

/// `GCMStore`: the persistent store of the GCM engine.
///
/// Every method that takes a callback calls it once, with whether the change
/// was saved. `load` calls its callback with the loaded state.
pub trait GcmStore {
    /// `MCSMessage`, the message that is kept as an outgoing message.
    type Message: ?Sized;

    /// Loads the data from the persistent store, and passes the initial state
    /// back to the caller.
    fn load(&mut self, open_mode: StoreOpenMode, callback: LoadCallback);

    /// Closes the persistent store.
    fn close(&mut self);

    /// Clears the GCM store of all data.
    fn destroy(&mut self, callback: UpdateCallback);

    /// Sets this device's messaging credentials.
    fn set_device_credentials(
        &mut self,
        device_android_id: u64,
        device_security_token: u64,
        callback: UpdateCallback,
    );

    /// Stores a registration. For GCM, `serialized_key` is the app id and
    /// `serialized_value` holds the senders and the registration id. For
    /// InstanceID, `serialized_key` holds the app id, the authorized entity and
    /// the scope, and `serialized_value` is the token.
    fn add_registration(
        &mut self,
        serialized_key: &str,
        serialized_value: &str,
        callback: UpdateCallback,
    );

    /// Removes the registration with `serialized_key`.
    fn remove_registration(&mut self, serialized_key: &str, callback: UpdateCallback);

    /// Adds an unacknowledged incoming message.
    fn add_incoming_message(&mut self, persistent_id: &str, callback: UpdateCallback);

    /// Removes unacknowledged incoming messages.
    fn remove_incoming_messages(
        &mut self,
        persistent_ids: &PersistentIdList,
        callback: UpdateCallback,
    );

    /// Adds an unacknowledged outgoing message. Returns false if the app has
    /// surpassed its message limits, and true otherwise. The message is not
    /// persisted until `callback` is called with `true`.
    fn add_outgoing_message(
        &mut self,
        persistent_id: &str,
        message: &Self::Message,
        callback: UpdateCallback,
    ) -> bool;

    /// Replaces an outgoing message.
    fn overwrite_outgoing_message(
        &mut self,
        persistent_id: &str,
        message: &Self::Message,
        callback: UpdateCallback,
    );

    /// Removes an outgoing message.
    fn remove_outgoing_message(&mut self, persistent_id: &str, callback: UpdateCallback);

    /// Removes outgoing messages.
    fn remove_outgoing_messages(
        &mut self,
        persistent_ids: &PersistentIdList,
        callback: UpdateCallback,
    );

    /// Sets the time of the last check-in of the device.
    fn set_last_checkin_info(&mut self, time: &Time, callback: UpdateCallback);

    /// Persists the G-service settings and their digest. It replaces the
    /// existing data completely.
    fn set_gservices_settings(
        &mut self,
        settings: &BTreeMap<String, String>,
        settings_digest: &str,
        callback: UpdateCallback,
    );

    /// Stores the InstanceID data of an app.
    fn add_instance_id_data(
        &mut self,
        app_id: &str,
        instance_id_data: &str,
        callback: UpdateCallback,
    );

    /// Removes the InstanceID data of an app.
    fn remove_instance_id_data(&mut self, app_id: &str, callback: UpdateCallback);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcs_proto::LoginRequest;

    #[test]
    fn default_load_result_is_empty() {
        let result = LoadResult::default();
        assert!(!result.success);
        assert!(!result.store_does_not_exist);
        assert_eq!(0, result.device_android_id);
        assert_eq!(0, result.device_security_token);
        assert!(result.last_checkin_time.is_null());
    }

    #[test]
    fn reset_clears_everything() {
        let mut result = LoadResult {
            success: true,
            store_does_not_exist: true,
            device_android_id: 5,
            device_security_token: 6,
            gservices_digest: "digest".to_owned(),
            last_checkin_time: Time::from_origin(TimeDelta::from_micros(7)),
            ..LoadResult::default()
        };
        result
            .registrations
            .insert("key".to_owned(), "value".to_owned());
        result.incoming_messages.push("id".to_owned());
        result
            .outgoing_messages
            .insert("id".to_owned(), Box::new(LoginRequest::default()));
        result
            .gservices_settings
            .insert("name".to_owned(), "value".to_owned());
        result
            .instance_id_data
            .insert("app".to_owned(), "data".to_owned());

        result.reset();

        assert!(!result.success);
        assert!(!result.store_does_not_exist);
        assert_eq!(0, result.device_android_id);
        assert_eq!(0, result.device_security_token);
        assert!(result.registrations.is_empty());
        assert!(result.incoming_messages.is_empty());
        assert!(result.outgoing_messages.is_empty());
        assert!(result.gservices_settings.is_empty());
        assert!(result.gservices_digest.is_empty());
        assert!(result.last_checkin_time.is_null());
        assert!(result.instance_id_data.is_empty());
    }
}
