// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of chrome/updater/ipc/update_service_proxy_impl.h.
//!
//! `UpdateServiceProxyImpl` is the interface of the object that connects to
//! the active updater and runs its `UpdateService` methods over IPC. The
//! implementation is in other files, so only the interface is here. Each
//! callback gets `Ok(value)` or `Err(RpcError)`, as `base::expected` does in
//! the C++.
//!
//! The C++ class is `base::RefCountedThreadSafe`. Here the owner holds an
//! `Rc<dyn UpdateServiceProxyImpl>`, and the methods are called on one thread.

use std::path::Path;
use std::rc::Rc;

use chrome_updater_6::update_service::{
    AppState, PolicySameVersionUpdate, Priority, RpcError, StateUpdateCallback,
    UpdateServiceResult, UpdaterState,
};
use chromium_mojom::chrome::updater::mojom::updater_service::RegistrationRequest;
use components_policy_s2::policy_types::PolicyFetchReason;
use components_update_client_s1::version::Version;

/// `base::OnceCallback<void(base::expected<T, RpcError>)>`.
pub type ProxyCallback<T> = Box<dyn FnOnce(Result<T, RpcError>)>;

/// `UpdateServiceProxyImpl`. The methods take the same arguments as the
/// methods of `UpdateService`, with the callbacks wrapped in `expected`.
pub trait UpdateServiceProxyImpl {
    /// `GetVersion`.
    fn get_version(&self, callback: ProxyCallback<Version>);

    /// `FetchPolicies`.
    fn fetch_policies(&self, reason: PolicyFetchReason, callback: ProxyCallback<i32>);

    /// `RegisterApp`.
    fn register_app(&self, request: &RegistrationRequest, callback: ProxyCallback<i32>);

    /// `GetAppStates`.
    fn get_app_states(&self, callback: ProxyCallback<Vec<AppState>>);

    /// `RunPeriodicTasks`.
    fn run_periodic_tasks(&self, callback: ProxyCallback<i32>);

    /// `CheckForUpdate`.
    #[allow(clippy::too_many_arguments)]
    fn check_for_update(
        &self,
        app_id: &str,
        priority: Priority,
        policy_same_version_update: PolicySameVersionUpdate,
        language: &str,
        state_update: StateUpdateCallback,
        callback: ProxyCallback<UpdateServiceResult>,
    );

    /// `Update`.
    #[allow(clippy::too_many_arguments)]
    fn update(
        &self,
        app_id: &str,
        install_data_index: &str,
        priority: Priority,
        policy_same_version_update: PolicySameVersionUpdate,
        language: &str,
        state_update: StateUpdateCallback,
        callback: ProxyCallback<UpdateServiceResult>,
    );

    /// `UpdateAll`.
    fn update_all(
        &self,
        state_update: StateUpdateCallback,
        callback: ProxyCallback<UpdateServiceResult>,
    );

    /// `Install`.
    #[allow(clippy::too_many_arguments)]
    fn install(
        &self,
        registration: &RegistrationRequest,
        client_install_data: &str,
        install_data_index: &str,
        priority: Priority,
        language: &str,
        state_update: StateUpdateCallback,
        callback: ProxyCallback<UpdateServiceResult>,
    );

    /// `CancelInstalls`. It has no callback.
    fn cancel_installs(&self, app_id: &str);

    /// `RunInstaller`.
    #[allow(clippy::too_many_arguments)]
    fn run_installer(
        &self,
        app_id: &str,
        installer_path: &Path,
        install_args: &str,
        install_data: &str,
        install_settings: &str,
        language: &str,
        state_update: StateUpdateCallback,
        callback: ProxyCallback<UpdateServiceResult>,
    );

    /// `GetUpdaterState`.
    fn get_updater_state(&self, callback: ProxyCallback<UpdaterState>);

    /// `GetPoliciesJson`.
    fn get_policies_json(&self, callback: ProxyCallback<String>);
}

/// A shared implementation, as the C++ `scoped_refptr<UpdateServiceProxyImpl>`.
pub type SharedUpdateServiceProxyImpl = Rc<dyn UpdateServiceProxyImpl>;
