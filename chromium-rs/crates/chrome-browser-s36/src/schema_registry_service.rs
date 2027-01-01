// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The policy schema registry of a profile. Port of
//! `chrome/browser/policy/schema_registry_service.{h,cc}`.
//!
//! The C++ owns the registry with a `unique_ptr`. Here it is an `Rc`, because
//! `CombinedSchemaRegistry::track` keeps a reference to the registry.

use components_policy_s1::policy_namespace::{PolicyDomain, PolicyNamespace};
use components_policy_s3::schema::Schema;
use components_sync_s10::schema_registry::{
    CombinedSchemaRegistry, SchemaRegistry, SchemaRegistryApi,
};
use std::rc::Rc;

/// A service of a profile that holds its `SchemaRegistry`.
pub struct SchemaRegistryService {
    registry: Rc<SchemaRegistry>,
}

impl SchemaRegistryService {
    /// The registry initially contains only `chrome_schema`, if it is valid, and
    /// `extension_install_policy_schema`, if it is valid. Both domains are then
    /// ready. The optional `global_registry` must outlive this service, and
    /// tracks `registry`.
    pub fn new(
        registry: Rc<SchemaRegistry>,
        chrome_schema: &Schema,
        extension_install_policy_schema: &Schema,
        global_registry: Option<&Rc<CombinedSchemaRegistry>>,
    ) -> Self {
        if chrome_schema.valid() {
            registry.register_component(
                &PolicyNamespace::new(PolicyDomain::Chrome, ""),
                chrome_schema,
            );
        }
        if extension_install_policy_schema.valid() {
            registry.register_component(
                &PolicyNamespace::new(PolicyDomain::ExtensionInstall, ""),
                extension_install_policy_schema,
            );
        }
        registry.set_domain_ready(PolicyDomain::Chrome);
        registry.set_domain_ready(PolicyDomain::ExtensionInstall);
        if let Some(global_registry) = global_registry {
            global_registry.track(&registry);
        }
        Self { registry }
    }

    /// The registry of the service.
    pub fn registry(&self) -> &SchemaRegistry {
        &self.registry
    }
}
