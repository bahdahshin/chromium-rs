// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/preferences/tracked/device_id.h` and
//! `device_id_stub.cc`, the version used on Linux and ChromeOS.

/// `MachineIdStatus`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MachineIdStatus {
    #[default]
    Success = 0,
    /// Returned if attempt to obtain a machine-specific ID fails.
    Failure,
    /// Returned if the method for obtaining a machine-specific ID is not
    /// implemented for the system.
    NotImplemented,
}

/// `GetDeterministicMachineSpecificId`, the stub. There is no machine ID on
/// this system, so `machine_id` is not written and the status is
/// `NotImplemented`.
pub fn get_deterministic_machine_specific_id(machine_id: &mut String) -> MachineIdStatus {
    let _ = machine_id;
    MachineIdStatus::NotImplemented
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_deterministic() {
        let mut first_machine_id = String::new();
        let mut second_machine_id = String::new();
        // Linux and ChromeOS use the stub, which is not implemented.
        let expected_status = MachineIdStatus::NotImplemented;
        assert_eq!(
            expected_status,
            get_deterministic_machine_specific_id(&mut first_machine_id)
        );
        assert_eq!(
            expected_status,
            get_deterministic_machine_specific_id(&mut second_machine_id)
        );
        assert_eq!(
            (expected_status == MachineIdStatus::Success),
            !first_machine_id.is_empty()
        );
        assert_eq!(first_machine_id, second_machine_id);
    }
}
