// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/gcm_driver/gcm_registration_manager.h`.
//!
//! [`GcmRegistrationManager`] is the interface that registers the apps with
//! GCM and keeps the InstanceID data. The C++ class is pure virtual and is a
//! trait. It observes the GCM client, as in C++, so it has the client observer
//! as a supertrait.

use std::rc::Rc;

use components_payments_s1::registration_info::{
    GcmRegistrationInfo, InstanceIdTokenInfo, RegistrationInfo,
};
use components_send_tab_to_self_s1::gcm_client::{GcmClientObserver, GcmResult};

/// `GCMRegistrationManager::RegisterCallback`: the registration ID and the
/// result.
pub type RegisterCallback = Box<dyn FnOnce(&str, GcmResult)>;

/// `GCMRegistrationManager::UnregisterCallback`: the result.
pub type UnregisterCallback = Box<dyn FnOnce(GcmResult)>;

/// `GCMRegistrationManager::GetTokenCallback`: the token and the result.
pub type GetTokenCallback = Box<dyn FnOnce(&str, GcmResult)>;

/// `GCMRegistrationManager::DeleteTokenCallback`: the result.
pub type DeleteTokenCallback = Box<dyn FnOnce(GcmResult)>;

/// `gcm::GCMRegistrationManager`.
pub trait GcmRegistrationManager: GcmClientObserver {
    /// `Register(registration_info, callback)`.
    fn register(&mut self, registration_info: Rc<GcmRegistrationInfo>, callback: RegisterCallback);

    /// `Unregister(registration_info, callback)`.
    fn unregister(
        &mut self,
        registration_info: Rc<GcmRegistrationInfo>,
        callback: UnregisterCallback,
    );

    /// `GetToken(token_info, callback)`.
    fn get_token(&mut self, token_info: Rc<InstanceIdTokenInfo>, callback: GetTokenCallback);

    /// `DeleteToken(token_info, callback)`.
    fn delete_token(&mut self, token_info: Rc<InstanceIdTokenInfo>, callback: DeleteTokenCallback);

    /// `ValidateRegistration(registration_info, registration_id)`.
    fn validate_registration(
        &mut self,
        registration_info: Rc<RegistrationInfo>,
        registration_id: &str,
    ) -> bool;

    /// `GetRegisteredAppIds()`.
    fn get_registered_app_ids(&self) -> Vec<String>;

    /// `AddInstanceIDData(app_id, instance_id, extra_data)`.
    fn add_instance_id_data(&mut self, app_id: &str, instance_id: &str, extra_data: &str);

    /// `RemoveInstanceIDData(app_id)`.
    fn remove_instance_id_data(&mut self, app_id: &str);

    /// `GetInstanceIDData(app_id)`: the instance ID and the extra data.
    fn get_instance_id_data(&self, app_id: &str) -> (String, String);
}
