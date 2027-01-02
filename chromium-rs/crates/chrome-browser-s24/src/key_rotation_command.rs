// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The interface of the platform key rotation command of the device trust
//! connector.
//!
//! Port of `chrome/browser/enterprise/connectors/device_trust/key_management/browser/commands/key_rotation_command.h`.
//! The platform implementations are in other files and are not part of this slice.

/// `KeyRotationCommand::Status`: the completion status of the rotate command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// `SUCCEEDED`.
    Succeeded,
    /// `FAILED`.
    Failed,
    /// `TIMED_OUT`.
    TimedOut,
    /// `FAILED_KEY_CONFLICT`.
    FailedKeyConflict,
    /// `FAILED_OS_RESTRICTION`.
    FailedOsRestriction,
    /// `FAILED_INVALID_PERMISSIONS`.
    FailedInvalidPermissions,
    /// `FAILED_INVALID_INSTALLATION`.
    FailedInvalidInstallation,
    /// `FAILED_INVALID_DMTOKEN_STORAGE`.
    FailedInvalidDmtokenStorage,
    /// `FAILED_INVALID_DMTOKEN`.
    FailedInvalidDmtoken,
    /// `FAILED_INVALID_MANAGEMENT_SERVICE`.
    FailedInvalidManagementService,
    /// `FAILED_INVALID_DMSERVER_URL`.
    FailedInvalidDmserverUrl,
    /// `FAILED_INVALID_COMMAND`.
    FailedInvalidCommand,
}

/// `KeyRotationCommand::Callback`: receives the status of the rotate command.
pub type Callback = Box<dyn FnOnce(Status)>;

/// `KeyRotationCommand::Params`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Params {
    /// The device management token.
    pub dm_token: String,
    /// The URL of the device management server.
    pub dm_server_url: String,
    /// The nonce. It is binary data (the platform command gets its base64
    /// encoding), so it is kept as bytes.
    pub nonce: Vec<u8>,
}

/// `KeyRotationCommand`: the platform command that rotates the device key.
pub trait KeyRotationCommand {
    /// `Trigger`: starts the platform-specific key rotation with `params`, and
    /// calls `callback` when it completes.
    fn trigger(&mut self, params: &Params, callback: Callback);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// A command that completes at once with a fixed status, and records the
    /// parameters it was given.
    struct FakeCommand {
        status: Status,
        seen: Rc<RefCell<Vec<Params>>>,
    }

    impl KeyRotationCommand for FakeCommand {
        fn trigger(&mut self, params: &Params, callback: Callback) {
            self.seen.borrow_mut().push(params.clone());
            callback(self.status);
        }
    }

    #[test]
    fn trigger_passes_params_and_reports_the_status() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let mut command = FakeCommand {
            status: Status::FailedKeyConflict,
            seen: Rc::clone(&seen),
        };
        let params = Params {
            dm_token: "token".to_string(),
            dm_server_url: "https://dm.example/".to_string(),
            nonce: vec![0, 0xff, 7],
        };
        let reported = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&reported);
        command.trigger(
            &params,
            Box::new(move |status| *sink.borrow_mut() = Some(status)),
        );
        assert_eq!(*reported.borrow(), Some(Status::FailedKeyConflict));
        assert_eq!(seen.borrow().as_slice(), std::slice::from_ref(&params));
        assert_eq!(seen.borrow()[0].nonce, vec![0, 0xff, 7]);
    }

    #[test]
    fn statuses_are_distinct() {
        let all = [
            Status::Succeeded,
            Status::Failed,
            Status::TimedOut,
            Status::FailedKeyConflict,
            Status::FailedOsRestriction,
            Status::FailedInvalidPermissions,
            Status::FailedInvalidInstallation,
            Status::FailedInvalidDmtokenStorage,
            Status::FailedInvalidDmtoken,
            Status::FailedInvalidManagementService,
            Status::FailedInvalidDmserverUrl,
            Status::FailedInvalidCommand,
        ];
        for (index, status) in all.iter().enumerate() {
            assert!(!all.iter().skip(index + 1).any(|other| other == status));
        }
    }
}
