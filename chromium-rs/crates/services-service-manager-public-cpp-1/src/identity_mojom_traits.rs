// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/service_manager/public/cpp/identity_mojom_traits.{h,cc}.

use chromium_mojom::services::service_manager::public::mojom::connector;

use crate::identity::Identity;
use crate::stand_ins::is_zero;

impl Identity {
    /// The mojom form of the identity.
    pub fn to_mojom(&self) -> connector::Identity {
        connector::Identity {
            name: self.name().to_string(),
            instance_group: self.instance_group().clone(),
            instance_id: self.instance_id().clone(),
            globally_unique_id: self.globally_unique_id().clone(),
        }
    }

    /// Reads an identity. None if the name is empty, or the group or the unique
    /// id is zero.
    pub fn from_mojom(data: connector::Identity) -> Option<Identity> {
        if data.name.is_empty()
            || is_zero(&data.instance_group)
            || is_zero(&data.globally_unique_id)
        {
            return None;
        }
        Some(Identity::new(
            &data.name,
            data.instance_group,
            data.instance_id,
            data.globally_unique_id,
        ))
    }
}
