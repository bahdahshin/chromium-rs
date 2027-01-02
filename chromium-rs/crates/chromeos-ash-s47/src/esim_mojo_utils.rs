// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/cellular_setup/esim_mojo_utils.cc`.

use chromeos_ash_s2::hermes_response_status::HermesResponseStatus;
use chromeos_ash_s5::network::cellular_esim_profile::State;
use chromium_mojom::chromeos::ash::services::cellular_setup::public::mojom::esim_manager::{
    ESimOperationResult, ProfileInstallResult, ProfileState,
};

/// Maps a Hermes status to the install result that is sent over mojo. Every
/// status other than success and the two activation errors is a failure.
pub fn install_result_from_status(status: HermesResponseStatus) -> ProfileInstallResult {
    match status {
        HermesResponseStatus::Success => ProfileInstallResult::kSuccess,
        HermesResponseStatus::ErrorNeedConfirmationCode => {
            ProfileInstallResult::kErrorNeedsConfirmationCode
        }
        HermesResponseStatus::ErrorInvalidActivationCode => {
            ProfileInstallResult::kErrorInvalidActivationCode
        }
        _ => ProfileInstallResult::kFailure,
    }
}

/// Maps a profile state to its mojom value.
pub fn profile_state_to_mojo(state: State) -> ProfileState {
    match state {
        State::Active => ProfileState::kActive,
        State::Inactive => ProfileState::kInactive,
        State::Pending => ProfileState::kPending,
        State::Installing => ProfileState::kInstalling,
    }
}

/// Maps a Hermes status to the result of an operation. Only success is not a
/// failure.
pub fn operation_result_from_status(status: HermesResponseStatus) -> ESimOperationResult {
    match status {
        HermesResponseStatus::Success => ESimOperationResult::kSuccess,
        _ => ESimOperationResult::kFailure,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_result_maps_the_activation_errors() {
        assert_eq!(
            install_result_from_status(HermesResponseStatus::Success),
            ProfileInstallResult::kSuccess
        );
        assert_eq!(
            install_result_from_status(HermesResponseStatus::ErrorNeedConfirmationCode),
            ProfileInstallResult::kErrorNeedsConfirmationCode
        );
        assert_eq!(
            install_result_from_status(HermesResponseStatus::ErrorInvalidActivationCode),
            ProfileInstallResult::kErrorInvalidActivationCode
        );
        assert_eq!(
            install_result_from_status(HermesResponseStatus::ErrorUnknown),
            ProfileInstallResult::kFailure
        );
    }

    #[test]
    fn profile_states_map_one_to_one() {
        assert_eq!(
            profile_state_to_mojo(State::Pending),
            ProfileState::kPending
        );
        assert_eq!(
            profile_state_to_mojo(State::Installing),
            ProfileState::kInstalling
        );
        assert_eq!(
            profile_state_to_mojo(State::Inactive),
            ProfileState::kInactive
        );
        assert_eq!(profile_state_to_mojo(State::Active), ProfileState::kActive);
    }

    #[test]
    fn operation_result_is_success_only_for_success() {
        assert_eq!(
            operation_result_from_status(HermesResponseStatus::Success),
            ESimOperationResult::kSuccess
        );
        assert_eq!(
            operation_result_from_status(HermesResponseStatus::ErrorWrongState),
            ESimOperationResult::kFailure
        );
    }
}
