// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/service_manager/public/cpp/identity.{h,cc}.

use chromium_mojom::mojo::public::mojom::base::token::Token;

use crate::stand_ins::{is_zero, token_to_string};

/// The identity of one service instance running in the system.
///
/// `name` is the name of the service, as in its manifest. `instance_group`
/// isolates groups of instances, `instance_id` picks an instance within a group,
/// and `globally_unique_id` tells apart instances that are identical in the
/// other three fields over time.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Identity {
    name: String,
    instance_group: Token,
    instance_id: Token,
    globally_unique_id: Token,
}

impl Identity {
    pub fn new(
        name: &str,
        instance_group: Token,
        instance_id: Token,
        globally_unique_id: Token,
    ) -> Self {
        Self {
            name: name.to_string(),
            instance_group,
            instance_id,
            globally_unique_id,
        }
    }

    /// Whether the name is not empty and the group and the unique id are not zero.
    pub fn is_valid(&self) -> bool {
        !self.name.is_empty()
            && !is_zero(&self.instance_group)
            && !is_zero(&self.globally_unique_id)
    }

    /// The four fields, joined with slashes.
    pub fn to_display_string(&self) -> String {
        format!(
            "{}/{}/{}/{}",
            token_to_string(&self.instance_group),
            self.name,
            token_to_string(&self.instance_id),
            token_to_string(&self.globally_unique_id)
        )
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn instance_group(&self) -> &Token {
        &self.instance_group
    }

    pub fn instance_id(&self) -> &Token {
        &self.instance_id
    }

    pub fn globally_unique_id(&self) -> &Token {
        &self.globally_unique_id
    }
}
