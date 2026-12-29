// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Policy client types, such as the policy types to fetch.
//!
//! Ports `components/policy/core/common/cloud/cloud_policy_client_types.h` and
//! `.cc`.

use crate::cloud_policy_constants::dm_protocol;
use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::fmt;
use std::rc::Rc;

/// An extension and its version, as used in extension install policies.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ExtensionIdAndVersion {
    pub extension_id: String,
    pub extension_version: String,
}

impl fmt::Display for ExtensionIdAndVersion {
    /// Formats as `{extension_id}@{extension_version}`. `to_string()` comes from
    /// this.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}@{}", self.extension_id, self.extension_version)
    }
}

/// Provides the extensions for an extension install policy type. Called when
/// the policy type is fetched.
pub trait ExtensionsProvider {
    fn get_extensions(&self) -> BTreeSet<ExtensionIdAndVersion>;
}

/// The second value of a `PolicyTypeToFetch`: either an entity ID or a provider
/// of extensions.
#[derive(Clone)]
enum ExtraParam {
    SettingsEntityId(String),
    // The C++ holds a `raw_ref`, which does not own the provider. Here the
    // provider is shared.
    ExtensionsProvider(Rc<dyn ExtensionsProvider>),
}

/// A policy type to fetch from the server, with its settings entity ID or its
/// extensions. In a set, `policy_type` and the settings entity ID are the
/// primary key.
#[derive(Clone)]
pub struct PolicyTypeToFetch {
    policy_type: String,
    extra_param: ExtraParam,
}

/// Returns true if `policy_type` is an extension install policy type.
fn is_extension_install_policy_type(policy_type: &str) -> bool {
    policy_type == dm_protocol::CHROME_EXTENSION_INSTALL_USER_CLOUD_POLICY_TYPE
        || policy_type == dm_protocol::CHROME_EXTENSION_INSTALL_MACHINE_LEVEL_CLOUD_POLICY_TYPE
}

impl PolicyTypeToFetch {
    /// Creates a policy type to fetch with a settings entity ID.
    pub fn new(policy_type: &str, settings_entity_id: &str) -> Self {
        Self {
            policy_type: policy_type.to_owned(),
            extra_param: ExtraParam::SettingsEntityId(settings_entity_id.to_owned()),
        }
    }

    /// Creates a policy type to fetch for extension install policies.
    ///
    /// # Panics
    ///
    /// Panics if `policy_type` is not an extension install policy type. This
    /// mirrors the C++ `CHECK`, which is a programming error and not an input
    /// error.
    pub fn with_extensions_provider(
        policy_type: &str,
        extension_set_provider: Rc<dyn ExtensionsProvider>,
    ) -> Self {
        assert!(
            is_extension_install_policy_type(policy_type),
            "not an extension install policy type: {policy_type}"
        );
        Self {
            policy_type: policy_type.to_owned(),
            extra_param: ExtraParam::ExtensionsProvider(extension_set_provider),
        }
    }

    pub fn policy_type(&self) -> &str {
        &self.policy_type
    }

    /// Returns the settings entity ID, or an empty string if this type has an
    /// extensions provider.
    pub fn settings_entity_id(&self) -> String {
        match &self.extra_param {
            ExtraParam::SettingsEntityId(id) => id.clone(),
            ExtraParam::ExtensionsProvider(_) => String::new(),
        }
    }

    /// Returns the extensions from the provider, or an empty set if there is no
    /// provider.
    pub fn extension_ids_and_version(&self) -> BTreeSet<ExtensionIdAndVersion> {
        match &self.extra_param {
            ExtraParam::ExtensionsProvider(provider) => provider.get_extensions(),
            ExtraParam::SettingsEntityId(_) => BTreeSet::new(),
        }
    }

    /// Orders by policy type, then by the kind of the second value, then by the
    /// value. Providers are ordered by address, as the C++ `raw_ref` is.
    fn ordering(&self, other: &Self) -> Ordering {
        self.policy_type.cmp(&other.policy_type).then_with(|| {
            match (&self.extra_param, &other.extra_param) {
                (ExtraParam::SettingsEntityId(a), ExtraParam::SettingsEntityId(b)) => a.cmp(b),
                (ExtraParam::SettingsEntityId(_), ExtraParam::ExtensionsProvider(_)) => {
                    Ordering::Less
                }
                (ExtraParam::ExtensionsProvider(_), ExtraParam::SettingsEntityId(_)) => {
                    Ordering::Greater
                }
                (ExtraParam::ExtensionsProvider(a), ExtraParam::ExtensionsProvider(b)) => {
                    provider_address(a).cmp(&provider_address(b))
                }
            }
        })
    }
}

/// The address of a provider, for ordering only.
fn provider_address(provider: &Rc<dyn ExtensionsProvider>) -> usize {
    Rc::as_ptr(provider) as *const () as usize
}

impl PartialEq for PolicyTypeToFetch {
    fn eq(&self, other: &Self) -> bool {
        self.ordering(other) == Ordering::Equal
    }
}

impl Eq for PolicyTypeToFetch {}

impl PartialOrd for PolicyTypeToFetch {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for PolicyTypeToFetch {
    fn cmp(&self, other: &Self) -> Ordering {
        self.ordering(other)
    }
}
