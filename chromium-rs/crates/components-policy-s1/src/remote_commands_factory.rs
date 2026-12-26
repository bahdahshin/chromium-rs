// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Creates remote commands from their command type.
//!
//! Ports `components/policy/core/common/remote_commands/remote_commands_factory.h`
//! and `.cc`.

use chromium_proto::components::policy::proto::device_management_backend::RemoteCommand_Type;

/// Creates remote command jobs from their command type. The job and service
/// types are not part of this crate, so they are associated types.
pub trait RemoteCommandsFactory {
    /// The remote command job.
    type Job: ?Sized;
    /// The remote commands service that the job runs with.
    type Service: ?Sized;

    /// Returns the job for `command_type`, or `None` if there is none.
    fn build_job_for_type(
        &self,
        command_type: RemoteCommand_Type,
        service: &Self::Service,
    ) -> Option<Box<Self::Job>>;
}
