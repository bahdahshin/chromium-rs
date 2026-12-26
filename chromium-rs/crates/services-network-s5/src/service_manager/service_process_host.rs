// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/service_manager/service_process_host.h`.

use chromium_mojom::bindings::PendingRemote;
use chromium_mojom::sandbox::policy::mojom::sandbox::Sandbox;
use chromium_mojom::services::service_manager::public::mojom::service::Service;
use services_service_manager_public_cpp_1::identity::Identity;

/// `base::ProcessId`, as the other crates write it.
pub type ProcessId = i32;

/// `service_manager::ServiceProcessHost`: launches a service process.
pub trait ServiceProcessHost {
    /// `Launch`: launches the service process. If that succeeds, the process
    /// is ended when the host is destroyed, at the latest.
    ///
    /// Returns a remote for the service. `callback` is called later with the
    /// process ID, which is `base::kNullProcessId` (0) if the launch failed.
    /// `display_name` is UTF-16, as `std::u16string` is.
    fn launch(
        &mut self,
        identity: &Identity,
        sandbox_type: Sandbox,
        display_name: &[u16],
        callback: Box<dyn FnOnce(ProcessId)>,
    ) -> PendingRemote<dyn Service>;
}
