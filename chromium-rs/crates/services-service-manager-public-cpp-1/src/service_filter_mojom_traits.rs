// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/service_manager/public/cpp/service_filter_mojom_traits.{h,cc}.

use chromium_mojom::services::service_manager::public::mojom::service_filter as wire;

use crate::service_filter::ServiceFilter;

impl ServiceFilter {
    /// The mojom form of the filter.
    pub fn to_mojom(&self) -> wire::ServiceFilter {
        wire::ServiceFilter {
            service_name: self.service_name.clone(),
            instance_group: self.instance_group.clone(),
            instance_id: self.instance_id.clone(),
            globally_unique_id: self.globally_unique_id.clone(),
        }
    }

    /// Reads a filter. Reading cannot fail, the fields are already typed.
    pub fn from_mojom(data: wire::ServiceFilter) -> ServiceFilter {
        ServiceFilter {
            service_name: data.service_name,
            instance_group: data.instance_group,
            instance_id: data.instance_id,
            globally_unique_id: data.globally_unique_id,
        }
    }
}
