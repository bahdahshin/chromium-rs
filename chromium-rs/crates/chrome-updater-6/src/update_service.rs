// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/updater/update_service.h` and `chrome/updater/update_service.cc`.
//!
//! `UpdateService` is the C++ reference-counted interface, which becomes a
//! trait. Its callbacks run on the sequence of the service, so the trait
//! objects are not `Send`. The reference count of C++ is the `Rc` count of the
//! caller. The `operator<<` and `operator==` of `UpdateState` become
//! [`UpdateStateDisplay`] and [`update_state_eq`]: the type comes from
//! `chromium-mojom`, so Rust does not allow this crate to implement the
//! standard traits for it.

use std::cmp::Ordering;
use std::fmt;
use std::path::Path;
use std::rc::Rc;

use chromium_mojom::chrome::updater::mojom::updater_service as mojom;
use components_policy_s2::policy_types::PolicyFetchReason;
use components_update_client_s1::version::Version;

/// `updater::RpcError`.
pub type RpcError = i32;

/// `UpdateService::PolicySameVersionUpdate`.
pub type PolicySameVersionUpdate = mojom::UpdateService_PolicySameVersionUpdate;
/// `UpdateService::Result`.
pub type UpdateServiceResult = mojom::UpdateService_Result;
/// `UpdateService::ErrorCategory`.
pub type ErrorCategory = mojom::UpdateService_ErrorCategory;
/// `UpdateService::UpdateState`.
pub type UpdateState = mojom::UpdateState;
/// `UpdateService::Priority`.
pub type Priority = mojom::UpdateService_Priority;
/// `UpdateService::AppState`.
pub type AppState = mojom::AppState;
/// `UpdateService::UpdaterState`.
pub type UpdaterState = mojom::UpdaterState;
/// `RegistrationRequest`, from `chrome/updater/registration_data.h`.
pub use mojom::RegistrationRequest;

/// `UpdateService::UpdateState::State` and its enumerators.
pub mod update_state {
    /// `UpdateService::UpdateState::State`.
    pub type State = super::mojom::UpdateState_State;
}

/// `base::RepeatingCallback<void(const UpdateState&)>`: the callback that
/// receives each state change of a request.
pub type StateUpdateCallback = Rc<dyn Fn(&UpdateState)>;

/// `base::OnceCallback<void(const std::vector<AppState>&)>`.
pub type AppStatesCallback = Box<dyn FnOnce(&[AppState])>;

/// `EnumTraits<UpdateService::Result>::first_elem`.
pub const RESULT_FIRST_ELEM: UpdateServiceResult = UpdateServiceResult::kSuccess;
/// `EnumTraits<UpdateService::Result>::last_elem`.
pub const RESULT_LAST_ELEM: UpdateServiceResult = UpdateServiceResult::kFetchPoliciesFailed;
/// `EnumTraits<UpdateService::UpdateState::State>::first_elem`.
pub const UPDATE_STATE_FIRST_ELEM: update_state::State = update_state::State::kUnknown;
/// `EnumTraits<UpdateService::UpdateState::State>::last_elem`.
pub const UPDATE_STATE_LAST_ELEM: update_state::State = update_state::State::kPatching;
/// `EnumTraits<UpdateService::ErrorCategory>::first_elem`.
pub const ERROR_CATEGORY_FIRST_ELEM: ErrorCategory = ErrorCategory::kNone;
/// `EnumTraits<UpdateService::ErrorCategory>::last_elem`.
pub const ERROR_CATEGORY_LAST_ELEM: ErrorCategory = ErrorCategory::kInstaller;

/// `CheckedCastToEnum<UpdateService::Result>`: the enumerator with the value
/// `value`, or `None` if it is outside the first and last enumerators.
pub fn checked_cast_to_result(value: i32) -> Option<UpdateServiceResult> {
    checked_cast(
        value,
        RESULT_FIRST_ELEM as i32,
        RESULT_LAST_ELEM as i32,
        UpdateServiceResult::from_i32,
    )
}

/// `CheckedCastToEnum<UpdateService::UpdateState::State>`.
pub fn checked_cast_to_update_state_state(value: i32) -> Option<update_state::State> {
    checked_cast(
        value,
        UPDATE_STATE_FIRST_ELEM as i32,
        UPDATE_STATE_LAST_ELEM as i32,
        update_state::State::from_i32,
    )
}

/// `CheckedCastToEnum<UpdateService::ErrorCategory>`.
pub fn checked_cast_to_error_category(value: i32) -> Option<ErrorCategory> {
    checked_cast(
        value,
        ERROR_CATEGORY_FIRST_ELEM as i32,
        ERROR_CATEGORY_LAST_ELEM as i32,
        ErrorCategory::from_i32,
    )
}

fn checked_cast<T>(value: i32, first: i32, last: i32, from: fn(i32) -> Option<T>) -> Option<T> {
    if first <= value && value <= last {
        from(value)
    } else {
        None
    }
}

/// `UpdateService`: the cross-platform core of the updater. All functions and
/// callbacks must be called on the same sequence.
///
/// The C++ destructor is protected, so the object is destroyed when its last
/// reference goes away. In Rust that is the drop of the last `Rc`.
pub trait UpdateService {
    /// Returns the version of the active updater. The version object is
    /// invalid if an error (including timeout) occurs.
    fn get_version(&self, callback: Box<dyn FnOnce(&Version)>);

    /// Fetches policies from device management.
    fn fetch_policies(&self, reason: PolicyFetchReason, callback: Box<dyn FnOnce(i32)>);

    /// Registers given request to the updater.
    fn register_app(&self, request: &RegistrationRequest, callback: Box<dyn FnOnce(i32)>);

    /// Gets state of all registered apps.
    fn get_app_states(&self, callback: AppStatesCallback);

    /// Runs periodic tasks such as checking for uninstallation of registered
    /// applications or doing background updates for registered applications.
    fn run_periodic_tasks(&self, callback: Box<dyn FnOnce()>);

    /// DEPRECATED - queries the server for updates, gets an update response,
    /// but does not download, install, or run any payload. The parameters are
    /// similar to the parameters of [`UpdateService::update`].
    fn check_for_update(
        &self,
        app_id: &str,
        priority: Priority,
        policy_same_version_update: PolicySameVersionUpdate,
        language: &str,
        state_update: StateUpdateCallback,
        callback: Box<dyn FnOnce(UpdateServiceResult)>,
    );

    /// Updates specified product. This update may be on-demand.
    ///
    /// `app_id` is the ID of the app to update, and `install_data_index` the
    /// index of the server install data. `state_update` is called on the
    /// service's sequence every time the update changes state, and not after
    /// `callback` is posted. `callback` is posted after the update stops.
    #[allow(clippy::too_many_arguments)]
    fn update(
        &self,
        app_id: &str,
        install_data_index: &str,
        priority: Priority,
        policy_same_version_update: PolicySameVersionUpdate,
        language: &str,
        state_update: StateUpdateCallback,
        callback: Box<dyn FnOnce(UpdateServiceResult)>,
    );

    /// Initiates an update check for all registered applications. Receives
    /// state change notifications through the repeating `state_update`
    /// callback. Calls `callback` once the operation is complete.
    fn update_all(
        &self,
        state_update: StateUpdateCallback,
        callback: Box<dyn FnOnce(UpdateServiceResult)>,
    );

    /// Registers and installs an application from the network.
    ///
    /// `client_install_data` is the user provided install data, and
    /// `install_data_index` is the index of the server install data, which is
    /// effective only when `client_install_data` is not set.
    #[allow(clippy::too_many_arguments)]
    fn install(
        &self,
        registration: &RegistrationRequest,
        client_install_data: &str,
        install_data_index: &str,
        priority: Priority,
        language: &str,
        state_update: StateUpdateCallback,
        callback: Box<dyn FnOnce(UpdateServiceResult)>,
    );

    /// Cancels any ongoing installations of the specified product. This does
    /// not interrupt any product installers that are currently running, but
    /// does prevent them from being run if they are not yet downloaded.
    fn cancel_installs(&self, app_id: &str);

    /// Install an app by running its installer. `installer_path` is the
    /// offline installer path, `install_args` the arguments to run the
    /// installer, `install_data` the server install data extracted from the
    /// offline manifest, and `install_settings` an optional serialized
    /// dictionary to customize the installation.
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
        callback: Box<dyn FnOnce(UpdateServiceResult)>,
    );

    /// Gets the current state of the updater.
    fn get_updater_state(&self, callback: Box<dyn FnOnce(&UpdaterState)>);

    /// Gets the current policies for the updater and apps in a JSON string.
    fn get_policies_json(&self, callback: Box<dyn FnOnce(&str)>);
}

/// The text of the state, as `operator<<` writes it.
fn state_name(state: update_state::State) -> &'static str {
    match state {
        update_state::State::kUnknown => "unknown",
        update_state::State::kNotStarted => "not started",
        update_state::State::kCheckingForUpdates => "checking for updates",
        update_state::State::kUpdateAvailable => "update available",
        update_state::State::kDownloading => "downloading",
        update_state::State::kDecompressing => "decompressing",
        update_state::State::kPatching => "patching",
        update_state::State::kInstalling => "installing",
        update_state::State::kUpdated => "updated",
        update_state::State::kNoUpdate => "no update",
        update_state::State::kUpdateError => "update error",
    }
}

/// The text of the error category, as `operator<<` writes it.
fn error_category_name(error_category: ErrorCategory) -> &'static str {
    match error_category {
        ErrorCategory::kNone => "none",
        ErrorCategory::kDownload => "download",
        ErrorCategory::kUnpack => "unpack",
        ErrorCategory::kInstall => "install",
        ErrorCategory::kService => "service",
        ErrorCategory::kUpdateCheck => "update check",
        ErrorCategory::kUnknown => "unknown",
        ErrorCategory::kInstaller => "installer",
    }
}

/// The next version as `operator<<` writes it: the text when it is a valid
/// version, and nothing otherwise.
fn next_version_text(next_version: &str) -> &str {
    if Version::parse(next_version).is_valid() {
        next_version
    } else {
        ""
    }
}

/// `operator<<(std::ostream&, const UpdateService::UpdateState&)`. Its
/// `Display` writes the same text as the C++ operator, which does not write
/// the installer text or the installer command line.
#[derive(Clone, Copy, Debug)]
pub struct UpdateStateDisplay<'a> {
    update_state: &'a UpdateState,
}

impl<'a> UpdateStateDisplay<'a> {
    /// Wraps `update_state` for writing.
    pub fn new(update_state: &'a UpdateState) -> Self {
        Self { update_state }
    }
}

impl fmt::Display for UpdateStateDisplay<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = self.update_state;
        write!(
            f,
            "UpdateState {{app_id: {}, state: {}, next_version: {}, downloaded_bytes: {}, \
             total_bytes: {}, install_progress: {}, error_category: {}, error_code: {}, \
             extra_code1: {}}}",
            s.app_id,
            state_name(s.state),
            next_version_text(&s.next_version),
            s.downloaded_bytes,
            s.total_bytes,
            s.install_progress,
            error_category_name(s.error_category),
            s.error_code,
            s.extra_code1,
        )
    }
}

/// `operator==(const UpdateService::UpdateState&, const UpdateService::UpdateState&)`.
///
/// Two versions are equal when both are valid and compare equal as versions,
/// or when both are invalid, so `"1.0"` equals `"1.0.0"`. The installer text
/// and the installer command line are not compared, as in the C++.
pub fn update_state_eq(lhs: &UpdateState, rhs: &UpdateState) -> bool {
    let lhs_next_version = Version::parse(&lhs.next_version);
    let rhs_next_version = Version::parse(&rhs.next_version);
    let versions_equal = (lhs_next_version.is_valid()
        && rhs_next_version.is_valid()
        && lhs_next_version.compare(&rhs_next_version) == Ordering::Equal)
        || (!lhs_next_version.is_valid() && !rhs_next_version.is_valid());
    versions_equal
        && lhs.app_id == rhs.app_id
        && lhs.state == rhs.state
        && lhs.downloaded_bytes == rhs.downloaded_bytes
        && lhs.total_bytes == rhs.total_bytes
        && lhs.install_progress == rhs.install_progress
        && lhs.error_category == rhs.error_category
        && lhs.error_code == rhs.error_code
        && lhs.extra_code1 == rhs.extra_code1
}

#[cfg(test)]
mod tests {
    use super::*;

    // Port of `UpdateServiceTest.UpdateServiceState`.
    #[test]
    fn update_service_state() {
        let mut state1 = UpdateState::default();
        let mut state2 = state1.clone();

        // Ignore version in the comparison, if both versions are not set.
        assert!(update_state_eq(&state1, &state2));

        state1.next_version = "1.0".to_string();
        assert!(!update_state_eq(&state1, &state2));

        state2.next_version = "1.0".to_string();
        assert!(update_state_eq(&state1, &state2));

        state2.state = update_state::State::kUpdateError;
        assert!(!update_state_eq(&state1, &state2));

        let text = UpdateStateDisplay::new(&state1).to_string();
        assert_eq!(
            text,
            "UpdateState {app_id: , state: unknown, next_version: 1.0, \
             downloaded_bytes: -1, total_bytes: -1, install_progress: -1, \
             error_category: none, error_code: 0, extra_code1: 0}"
        );
    }

    #[test]
    fn update_state_eq_compares_versions_as_versions() {
        let mut state1 = UpdateState::default();
        let mut state2 = UpdateState::default();
        state1.next_version = "1.0".to_string();
        state2.next_version = "1.0.0".to_string();
        assert!(update_state_eq(&state1, &state2));

        state2.next_version = "1.2".to_string();
        assert!(!update_state_eq(&state1, &state2));
    }

    #[test]
    fn update_state_display_writes_invalid_version_as_empty() {
        let state = UpdateState {
            next_version: "not a version".to_string(),
            ..UpdateState::default()
        };
        let text = UpdateStateDisplay::new(&state).to_string();
        assert!(text.contains(", next_version: , "));
    }

    #[test]
    fn checked_casts_follow_the_enum_ranges() {
        assert_eq!(
            checked_cast_to_result(0),
            Some(UpdateServiceResult::kSuccess)
        );
        assert_eq!(
            checked_cast_to_result(15),
            Some(UpdateServiceResult::kFetchPoliciesFailed)
        );
        assert_eq!(checked_cast_to_result(16), None);
        assert_eq!(checked_cast_to_result(-1), None);
        assert_eq!(
            checked_cast_to_update_state_state(10),
            Some(update_state::State::kPatching)
        );
        assert_eq!(checked_cast_to_update_state_state(11), None);
        assert_eq!(
            checked_cast_to_error_category(7),
            Some(ErrorCategory::kInstaller)
        );
        assert_eq!(checked_cast_to_error_category(8), None);
    }
}
