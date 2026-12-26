// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Observer of the events of the component cloud policy service.
//!
//! Ports `components/policy/core/common/cloud/component_cloud_policy_service_observer.h`.

use crate::values_util::ComponentPolicyMap;

/// Callbacks for policy store events used by the component cloud policy service.
/// The service type is not part of this crate, so it is a parameter.
pub trait ComponentCloudPolicyServiceObserver<Service: ?Sized> {
    /// Called on changes to the store's policy. The values in `component_policy`
    /// are the JSON data received from the server.
    fn on_component_policy_updated(&self, component_policy: &ComponentPolicyMap);

    fn on_component_policy_service_destruction(&self, service: &Service);
}
