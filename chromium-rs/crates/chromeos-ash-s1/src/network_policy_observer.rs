// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/network/network_policy_observer.h`.

/// `ash::NetworkPolicyObserver`. The default methods do nothing, as in C++.
pub trait NetworkPolicyObserver {
    /// Called when the policies for `userhash` were set (also when they were
    /// updated). An empty `userhash` designates the device policy.
    /// Note that the policies might be empty and might not have been applied yet
    /// at that time.
    fn policies_changed(&self, userhash: &str) {
        let _ = userhash;
    }

    /// Called every time a policy application for `userhash` finished. This is
    /// only called once no more policies are pending for `userhash`.
    /// Because cellular policy application can be slow, the notification can be
    /// dispatched even if cellular policy application is still in progress. In
    /// this case, another `PoliciesApplied` notification will be invoked when
    /// cellular policy application is done.
    fn policies_applied(&self, userhash: &str) {
        let _ = userhash;
    }

    /// Called every time a network is created or updated because of a policy.
    fn policy_applied_to_network(&self, service_path: &str) {
        let _ = service_path;
    }

    /// Called just before `ManagedNetworkConfigurationHandler` is destroyed so that
    /// observers can safely stop observing.
    fn on_managed_network_configuration_handler_shutting_down(&self) {}
}
