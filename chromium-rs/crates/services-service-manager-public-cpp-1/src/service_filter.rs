// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/service_manager/public/cpp/service_filter.{h,cc}.

use chromium_mojom::mojo::public::mojom::base::token::Token;

use crate::identity::Identity;

/// Says which service instances a request is for. Unset fields match anything.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct ServiceFilter {
    pub service_name: String,
    pub instance_group: Option<Token>,
    pub instance_id: Option<Token>,
    pub globally_unique_id: Option<Token>,
}

impl From<&Identity> for ServiceFilter {
    /// Filters for exactly the instance `identity`, as `ServiceFilter(identity)`.
    fn from(identity: &Identity) -> Self {
        Self::new(
            identity.name(),
            Some(identity.instance_group().clone()),
            Some(identity.instance_id().clone()),
            Some(identity.globally_unique_id().clone()),
        )
    }
}

impl ServiceFilter {
    fn new(
        service_name: &str,
        instance_group: Option<Token>,
        instance_id: Option<Token>,
        globally_unique_id: Option<Token>,
    ) -> Self {
        Self {
            service_name: service_name.to_string(),
            instance_group,
            instance_id,
            globally_unique_id,
        }
    }

    /// Matches any instance of the service `service_name`.
    pub fn by_name(service_name: &str) -> Self {
        Self::new(service_name, None, None, None)
    }

    /// Matches the instance of `service_name` with `instance_id`.
    pub fn by_name_with_id(service_name: &str, instance_id: &Token) -> Self {
        Self::new(service_name, None, Some(instance_id.clone()), None)
    }

    /// Matches the instances of `service_name` in `instance_group`.
    pub fn by_name_in_group(service_name: &str, instance_group: &Token) -> Self {
        Self::new(service_name, Some(instance_group.clone()), None, None)
    }

    /// Matches the instance of `service_name` with `instance_id` in `instance_group`.
    pub fn by_name_with_id_in_group(
        service_name: &str,
        instance_id: &Token,
        instance_group: &Token,
    ) -> Self {
        Self::new(
            service_name,
            Some(instance_group.clone()),
            Some(instance_id.clone()),
            None,
        )
    }

    /// Matches exactly the instance `identity`. The C++ checks it is valid.
    pub fn for_exact_identity(identity: &Identity) -> Self {
        Self::from(identity)
    }
}
