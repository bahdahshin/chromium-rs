// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/service_manager/public/cpp/bind_source_info_mojom_traits.h.

use chromium_mojom::services::service_manager::public::mojom::service;

use crate::bind_source_info::BindSourceInfo;
use crate::identity::Identity;
use crate::interface_provider_spec_mojom_traits::{
    capability_set_from_mojom, capability_set_to_mojom,
};

impl BindSourceInfo {
    /// The mojom form of the source.
    pub fn to_mojom(&self) -> service::BindSourceInfo {
        service::BindSourceInfo {
            identity: self.identity.to_mojom(),
            required_capabilities: capability_set_to_mojom(&self.required_capabilities),
        }
    }

    /// Reads a source. None if the identity is not valid.
    pub fn from_mojom(data: service::BindSourceInfo) -> Option<BindSourceInfo> {
        let identity = Identity::from_mojom(data.identity)?;
        Some(BindSourceInfo {
            identity,
            required_capabilities: capability_set_from_mojom(data.required_capabilities),
        })
    }
}
