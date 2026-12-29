// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Policy namespaces: a policy domain and a component ID.
//!
//! Ports `components/policy/core/common/policy_namespace.h` and `.cc`.

use std::hash::{DefaultHasher, Hash, Hasher};

/// Policies are namespaced by a (PolicyDomain, ID) pair. The meaning of the ID
/// depends on the domain.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PolicyDomain {
    /// The component ID for chrome policies is always the empty string.
    #[default]
    Chrome = 0,
    /// The component ID for the extension policies is equal to the extension ID.
    Extensions = 1,
    /// The namespace for the policies of extensions running under the Chrome OS
    /// signin profile. The component ID is equal to the extension ID.
    SigninExtensions = 2,
    /// The component ID for the extension install policies is always empty.
    ExtensionInstall = 3,
}

/// Number of policy domains (`POLICY_DOMAIN_SIZE`).
pub const POLICY_DOMAIN_SIZE: usize = 4;

/// Groups a policy domain and a component ID in one object representing a
/// policy namespace. Objects of this type can be used as keys in maps.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PolicyNamespace {
    pub domain: PolicyDomain,
    pub component_id: String,
}

impl PolicyNamespace {
    pub fn new(domain: PolicyDomain, component_id: &str) -> Self {
        Self {
            domain,
            component_id: component_id.to_owned(),
        }
    }
}

pub type PolicyNamespaceList = Vec<PolicyNamespace>;

/// Hashes a `PolicyNamespace`. The hash values differ from the C++ values, since
/// they come from the standard library hasher.
#[derive(Clone, Copy, Debug, Default)]
pub struct PolicyNamespaceHash;

impl PolicyNamespaceHash {
    pub fn hash(&self, namespace: &PolicyNamespace) -> usize {
        let mut hasher = DefaultHasher::new();
        namespace.component_id.hash(&mut hasher);
        let component_hash = hasher.finish() as usize;
        component_hash ^ (1usize << (namespace.domain as u32))
    }
}
