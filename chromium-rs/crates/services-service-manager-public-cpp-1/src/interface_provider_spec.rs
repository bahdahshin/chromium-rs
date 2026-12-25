// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/service_manager/public/cpp/interface_provider_spec.{h,cc}.

use std::collections::{BTreeMap, BTreeSet, HashMap};

pub type Capability = String;
pub type CapabilitySet = BTreeSet<String>;
pub type Interface = String;
pub type InterfaceSet = BTreeSet<String>;
pub type Name = String;

/// What a service provides to whom, see interface_provider_spec.mojom.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct InterfaceProviderSpec {
    pub provides: BTreeMap<Capability, InterfaceSet>,
    pub needs: BTreeMap<Name, CapabilitySet>,
}

/// Map of spec name to spec.
pub type InterfaceProviderSpecMap = HashMap<String, InterfaceProviderSpec>;

/// The spec called `spec_name` in `map`, if there is one.
pub fn get_interface_provider_spec(
    spec_name: &str,
    map: &InterfaceProviderSpecMap,
) -> Option<InterfaceProviderSpec> {
    map.get(spec_name).cloned()
}
