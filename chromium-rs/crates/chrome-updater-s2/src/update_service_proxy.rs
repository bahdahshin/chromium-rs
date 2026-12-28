// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of chrome/updater/ipc/update_service_proxy.h and .cc.
//!
//! `UpdateServiceProxy` is an `UpdateService` that runs its calls through an
//! `UpdateServiceProxyImpl`. A call that fails with an `RpcError` is sent
//! again, up to three tries in all. When the last try fails, the callback gets
//! the default value of the method. The retries are chained in [`call_done`].
//!
//! Differences from the C++:
//! - `DCHECK_CALLED_ON_VALID_SEQUENCE` is not ported. The Rust type is not
//!   `Send`, so it stays on the thread that creates it.
//! - The C++ `CallDone` holds a reference to the proxy, so that the proxy lives
//!   while calls are pending. The Rust chain holds only the implementation
//!   (through the repeating call), because the proxy has no state other than
//!   the implementation, and its destructor only checks the sequence.

use std::path::Path;
use std::rc::Rc;

use chrome_updater_6::update_service::{
    AppState, AppStatesCallback, PolicySameVersionUpdate, Priority, RpcError, StateUpdateCallback,
    UpdateService, UpdateServiceResult, UpdaterState,
};
use chromium_mojom::chrome::updater::mojom::updater_service::RegistrationRequest;
use components_policy_s2::policy_types::PolicyFetchReason;
use components_update_client_s1::version::Version;

use crate::update_service_proxy_impl::{ProxyCallback, SharedUpdateServiceProxyImpl};

/// `kErrorIpcDisconnect`, the default value of the integer results.
const ERROR_IPC_DISCONNECT: i32 = chrome_updater_s1::constants::ERROR_IPC_DISCONNECT;

/// `CanRetry(try_count)`.
fn can_retry(try_count: u32) -> bool {
    try_count < 3
}

/// The call to repeat: it starts one IPC call and passes its result to the
/// callback. This is the `RepeatingCallback` of the C++.
type RepeatingCall<T> = Rc<dyn Fn(ProxyCallback<T>)>;

/// `CallDone<T>`. A failed result is sent again while `can_retry` allows it.
/// The result that is then passed on is the value, or `default_response`.
fn call_done<T: 'static>(
    call: RepeatingCall<T>,
    callback: Box<dyn FnOnce(T)>,
    default_response: T,
    try_count: u32,
    result: Result<T, RpcError>,
) {
    match result {
        Err(_) if can_retry(try_count) => {
            let next = Rc::clone(&call);
            call(Box::new(move |retry_result| {
                call_done(
                    next,
                    callback,
                    default_response,
                    try_count + 1,
                    retry_result,
                )
            }));
        }
        other => callback(other.unwrap_or(default_response)),
    }
}

/// Starts `call` and passes the result to `callback` through [`call_done`],
/// with the first try numbered 1.
fn start<T: 'static>(call: RepeatingCall<T>, callback: Box<dyn FnOnce(T)>, default_response: T) {
    let first = Rc::clone(&call);
    first(Box::new(move |result| {
        call_done(call, callback, default_response, 1, result)
    }));
}

/// `updater::UpdateServiceProxy`.
pub struct UpdateServiceProxy {
    proxy: SharedUpdateServiceProxyImpl,
}

impl UpdateServiceProxy {
    /// `UpdateServiceProxy(scoped_refptr<UpdateServiceProxyImpl> proxy)`.
    pub fn new(proxy: SharedUpdateServiceProxyImpl) -> Self {
        Self { proxy }
    }

    /// A repeating call that runs `f` on the implementation.
    fn repeat<T: 'static>(
        &self,
        f: impl Fn(&dyn crate::update_service_proxy_impl::UpdateServiceProxyImpl, ProxyCallback<T>)
            + 'static,
    ) -> RepeatingCall<T> {
        let proxy = Rc::clone(&self.proxy);
        Rc::new(move |callback| f(proxy.as_ref(), callback))
    }
}

impl UpdateService for UpdateServiceProxy {
    fn get_version(&self, callback: Box<dyn FnOnce(&Version)>) {
        let call = self.repeat(|p, cb| p.get_version(cb));
        start(
            call,
            Box::new(move |version: Version| callback(&version)),
            Version::default(),
        );
    }

    fn fetch_policies(&self, reason: PolicyFetchReason, callback: Box<dyn FnOnce(i32)>) {
        let call = self.repeat(move |p, cb| p.fetch_policies(reason, cb));
        start(call, callback, ERROR_IPC_DISCONNECT);
    }

    fn register_app(&self, request: &RegistrationRequest, callback: Box<dyn FnOnce(i32)>) {
        let request = request.clone();
        let call = self.repeat(move |p, cb| p.register_app(&request, cb));
        start(call, callback, ERROR_IPC_DISCONNECT);
    }

    fn get_app_states(&self, callback: AppStatesCallback) {
        let call = self.repeat(|p, cb| p.get_app_states(cb));
        start(
            call,
            Box::new(move |states: Vec<AppState>| callback(&states)),
            Vec::new(),
        );
    }

    fn run_periodic_tasks(&self, callback: Box<dyn FnOnce()>) {
        let call = self.repeat(|p, cb| p.run_periodic_tasks(cb));
        start(
            call,
            Box::new(move |_result: i32| callback()),
            ERROR_IPC_DISCONNECT,
        );
    }

    fn check_for_update(
        &self,
        app_id: &str,
        priority: Priority,
        policy_same_version_update: PolicySameVersionUpdate,
        language: &str,
        state_update: StateUpdateCallback,
        callback: Box<dyn FnOnce(UpdateServiceResult)>,
    ) {
        let app_id = app_id.to_owned();
        let language = language.to_owned();
        let call = self.repeat(move |p, cb| {
            p.check_for_update(
                &app_id,
                priority,
                policy_same_version_update,
                &language,
                Rc::clone(&state_update),
                cb,
            )
        });
        start(call, callback, UpdateServiceResult::kIPCConnectionFailed);
    }

    fn update(
        &self,
        app_id: &str,
        install_data_index: &str,
        priority: Priority,
        policy_same_version_update: PolicySameVersionUpdate,
        language: &str,
        state_update: StateUpdateCallback,
        callback: Box<dyn FnOnce(UpdateServiceResult)>,
    ) {
        let app_id = app_id.to_owned();
        let install_data_index = install_data_index.to_owned();
        let language = language.to_owned();
        let call = self.repeat(move |p, cb| {
            p.update(
                &app_id,
                &install_data_index,
                priority,
                policy_same_version_update,
                &language,
                Rc::clone(&state_update),
                cb,
            )
        });
        start(call, callback, UpdateServiceResult::kIPCConnectionFailed);
    }

    fn update_all(
        &self,
        state_update: StateUpdateCallback,
        callback: Box<dyn FnOnce(UpdateServiceResult)>,
    ) {
        let call = self.repeat(move |p, cb| p.update_all(Rc::clone(&state_update), cb));
        start(call, callback, UpdateServiceResult::kIPCConnectionFailed);
    }

    fn install(
        &self,
        registration: &RegistrationRequest,
        client_install_data: &str,
        install_data_index: &str,
        priority: Priority,
        language: &str,
        state_update: StateUpdateCallback,
        callback: Box<dyn FnOnce(UpdateServiceResult)>,
    ) {
        let registration = registration.clone();
        let client_install_data = client_install_data.to_owned();
        let install_data_index = install_data_index.to_owned();
        let language = language.to_owned();
        let call = self.repeat(move |p, cb| {
            p.install(
                &registration,
                &client_install_data,
                &install_data_index,
                priority,
                &language,
                Rc::clone(&state_update),
                cb,
            )
        });
        start(call, callback, UpdateServiceResult::kIPCConnectionFailed);
    }

    fn cancel_installs(&self, app_id: &str) {
        self.proxy.cancel_installs(app_id);
    }

    fn run_installer(
        &self,
        app_id: &str,
        installer_path: &Path,
        install_args: &str,
        install_data: &str,
        install_settings: &str,
        language: &str,
        state_update: StateUpdateCallback,
        callback: Box<dyn FnOnce(UpdateServiceResult)>,
    ) {
        let app_id = app_id.to_owned();
        let installer_path = installer_path.to_owned();
        let install_args = install_args.to_owned();
        let install_data = install_data.to_owned();
        let install_settings = install_settings.to_owned();
        let language = language.to_owned();
        let call = self.repeat(move |p, cb| {
            p.run_installer(
                &app_id,
                &installer_path,
                &install_args,
                &install_data,
                &install_settings,
                &language,
                Rc::clone(&state_update),
                cb,
            )
        });
        start(call, callback, UpdateServiceResult::kIPCConnectionFailed);
    }

    fn get_updater_state(&self, callback: Box<dyn FnOnce(&UpdaterState)>) {
        let call = self.repeat(|p, cb| p.get_updater_state(cb));
        start(
            call,
            Box::new(move |state: UpdaterState| callback(&state)),
            UpdaterState::default(),
        );
    }

    fn get_policies_json(&self, callback: Box<dyn FnOnce(&str)>) {
        let call = self.repeat(|p, cb| p.get_policies_json(cb));
        start(
            call,
            Box::new(move |json: String| callback(&json)),
            String::new(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::update_service_proxy_impl::UpdateServiceProxyImpl;
    use std::cell::{Cell, RefCell};

    /// An implementation whose `get_version` fails `failures` times, then
    /// succeeds. It counts the calls.
    struct FakeImpl {
        failures: u32,
        calls: Cell<u32>,
        cancelled: RefCell<Vec<String>>,
    }

    impl UpdateServiceProxyImpl for FakeImpl {
        fn get_version(&self, callback: ProxyCallback<Version>) {
            let n = self.calls.get() + 1;
            self.calls.set(n);
            if n <= self.failures {
                callback(Err(7));
            } else {
                callback(Ok(Version::parse("1.2.3.4")));
            }
        }
        fn fetch_policies(&self, _reason: PolicyFetchReason, callback: ProxyCallback<i32>) {
            callback(Err(7));
        }
        fn register_app(&self, _request: &RegistrationRequest, callback: ProxyCallback<i32>) {
            callback(Ok(3));
        }
        fn get_app_states(&self, callback: ProxyCallback<Vec<AppState>>) {
            callback(Err(7));
        }
        fn run_periodic_tasks(&self, callback: ProxyCallback<i32>) {
            callback(Ok(0));
        }
        fn check_for_update(
            &self,
            _app_id: &str,
            _priority: Priority,
            _policy_same_version_update: PolicySameVersionUpdate,
            _language: &str,
            _state_update: StateUpdateCallback,
            callback: ProxyCallback<UpdateServiceResult>,
        ) {
            callback(Err(7));
        }
        fn update(
            &self,
            _app_id: &str,
            _install_data_index: &str,
            _priority: Priority,
            _policy_same_version_update: PolicySameVersionUpdate,
            _language: &str,
            _state_update: StateUpdateCallback,
            callback: ProxyCallback<UpdateServiceResult>,
        ) {
            callback(Ok(UpdateServiceResult::kSuccess));
        }
        fn update_all(
            &self,
            _state_update: StateUpdateCallback,
            callback: ProxyCallback<UpdateServiceResult>,
        ) {
            callback(Err(7));
        }
        fn install(
            &self,
            _registration: &RegistrationRequest,
            _client_install_data: &str,
            _install_data_index: &str,
            _priority: Priority,
            _language: &str,
            _state_update: StateUpdateCallback,
            callback: ProxyCallback<UpdateServiceResult>,
        ) {
            callback(Err(7));
        }
        fn cancel_installs(&self, app_id: &str) {
            self.cancelled.borrow_mut().push(app_id.to_owned());
        }
        fn run_installer(
            &self,
            _app_id: &str,
            _installer_path: &Path,
            _install_args: &str,
            _install_data: &str,
            _install_settings: &str,
            _language: &str,
            _state_update: StateUpdateCallback,
            callback: ProxyCallback<UpdateServiceResult>,
        ) {
            callback(Err(7));
        }
        fn get_updater_state(&self, callback: ProxyCallback<UpdaterState>) {
            callback(Err(7));
        }
        fn get_policies_json(&self, callback: ProxyCallback<String>) {
            callback(Ok("{}".to_owned()));
        }
    }

    fn get_version_result(failures: u32) -> (u32, bool) {
        let fake = Rc::new(FakeImpl {
            failures,
            calls: Cell::new(0),
            cancelled: RefCell::new(Vec::new()),
        });
        let proxy = UpdateServiceProxy::new(fake.clone());
        let valid = Rc::new(Cell::new(false));
        let out = Rc::clone(&valid);
        proxy.get_version(Box::new(move |v: &Version| {
            out.set(v.is_valid());
        }));
        (fake.calls.get(), valid.get())
    }

    #[test]
    fn retries_up_to_three_tries() {
        // Two failures, then success on the third try.
        assert_eq!(get_version_result(2), (3, true));
        // Three failures: the third try is the last, and the default is used.
        assert_eq!(get_version_result(3), (3, false));
        assert_eq!(get_version_result(0), (1, true));
    }

    #[test]
    fn cancel_installs_is_not_retried() {
        let fake = Rc::new(FakeImpl {
            failures: 0,
            calls: Cell::new(0),
            cancelled: RefCell::new(Vec::new()),
        });
        let proxy = UpdateServiceProxy::new(fake.clone());
        proxy.cancel_installs("app");
        assert_eq!(*fake.cancelled.borrow(), vec!["app".to_owned()]);
    }
}
