// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/service_manager/public/cpp/interface_provider_spec_mojom_traits.h.

use std::collections::{BTreeMap, BTreeSet};

use chromium_mojom::services::service_manager::public::mojom::interface_provider_spec as wire;

use crate::interface_provider_spec::{CapabilitySet, InterfaceProviderSpec, InterfaceSet};

impl InterfaceProviderSpec {
    /// The mojom form of the spec.
    pub fn to_mojom(&self) -> wire::InterfaceProviderSpec {
        wire::InterfaceProviderSpec {
            provides: self
                .provides
                .iter()
                .map(|(capability, set)| (capability.clone(), interface_set_to_mojom(set)))
                .collect(),
            needs: self
                .needs
                .iter()
                .map(|(name, set)| (name.clone(), capability_set_to_mojom(set)))
                .collect(),
        }
    }

    /// Reads a spec. Reading cannot fail, the fields are already typed.
    pub fn from_mojom(data: wire::InterfaceProviderSpec) -> InterfaceProviderSpec {
        InterfaceProviderSpec {
            provides: data
                .provides
                .into_iter()
                .map(|(capability, set)| (capability, interface_set_from_mojom(set)))
                .collect(),
            needs: data
                .needs
                .into_iter()
                .map(|(name, set)| (name, capability_set_from_mojom(set)))
                .collect::<BTreeMap<_, _>>(),
        }
    }
}

/// The mojom form of an interface set, a sorted list.
pub fn interface_set_to_mojom(set: &InterfaceSet) -> wire::InterfaceSet {
    wire::InterfaceSet {
        interfaces: set.iter().cloned().collect(),
    }
}

/// Reads an interface set. Duplicates collapse, as in C++.
pub fn interface_set_from_mojom(data: wire::InterfaceSet) -> InterfaceSet {
    data.interfaces.into_iter().collect::<BTreeSet<_>>()
}

/// The mojom form of a capability set, a sorted list.
pub fn capability_set_to_mojom(set: &CapabilitySet) -> wire::CapabilitySet {
    wire::CapabilitySet {
        capabilities: set.iter().cloned().collect(),
    }
}

/// Reads a capability set. Duplicates collapse, as in C++.
pub fn capability_set_from_mojom(data: wire::CapabilitySet) -> CapabilitySet {
    data.capabilities.into_iter().collect::<BTreeSet<_>>()
}
