// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/service_manager/public/cpp/manifest_builder.{h,cc}.

use std::path::PathBuf;

use crate::manifest::{
    DisplayName, ExecutionMode, InstanceSharingPolicy, InterfaceList, Manifest, ManifestOptions,
};

/// Builds a Manifest step by step. Each step takes and returns the builder.
#[derive(Clone, Debug, Default)]
pub struct ManifestBuilder {
    manifest: Manifest,
}

impl ManifestBuilder {
    pub fn with_service_name(mut self, service_name: &str) -> Self {
        self.manifest.service_name = service_name.to_string();
        self
    }

    /// A raw string or a resource id, as `DisplayName`.
    pub fn with_display_name(mut self, display_name: impl Into<DisplayName>) -> Self {
        self.manifest.display_name = display_name.into();
        self
    }

    pub fn with_options(mut self, options: ManifestOptions) -> Self {
        self.manifest.options = options;
        self
    }

    /// Exposes the interfaces of `interfaces` as the capability `name`.
    pub fn expose_capability_list(mut self, name: &str, interfaces: InterfaceList) -> Self {
        self.manifest
            .exposed_capabilities
            .insert(name.to_string(), interfaces.names().clone());
        self
    }

    /// Exposes the interface names of `interface_names` as the capability `name`.
    pub fn expose_capability<I, S>(mut self, name: &str, interface_names: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        self.manifest
            .exposed_capabilities
            .entry(name.to_string())
            .or_default()
            .extend(interface_names.into_iter().map(|s| s.as_ref().to_string()));
        self
    }

    /// Requires the capability `capability_name` of `service_name`.
    pub fn require_capability(mut self, service_name: &str, capability_name: &str) -> Self {
        self.manifest
            .required_capabilities
            .entry(service_name.to_string())
            .or_default()
            .insert(capability_name.to_string());
        self
    }

    /// Deprecated. Exposes the interfaces of `interfaces` as the capability
    /// `capability_name` within the interface filter `filter_name`.
    pub fn expose_interface_filter_capability_deprecated_list(
        mut self,
        filter_name: &str,
        capability_name: &str,
        interfaces: InterfaceList,
    ) -> Self {
        self.manifest
            .exposed_interface_filter_capabilities
            .entry(filter_name.to_string())
            .or_default()
            .insert(capability_name.to_string(), interfaces.names().clone());
        self
    }

    /// Deprecated. Exposes the interface names of `interface_names` as the
    /// capability `capability_name` within the interface filter `filter_name`.
    pub fn expose_interface_filter_capability_deprecated<I, S>(
        mut self,
        filter_name: &str,
        capability_name: &str,
        interface_names: I,
    ) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        self.manifest
            .exposed_interface_filter_capabilities
            .entry(filter_name.to_string())
            .or_default()
            .entry(capability_name.to_string())
            .or_default()
            .extend(interface_names.into_iter().map(|s| s.as_ref().to_string()));
        self
    }

    /// Deprecated. Requires the capability `capability_name` of `service_name`
    /// within the interface filter `filter_name`.
    pub fn require_interface_filter_capability_deprecated(
        mut self,
        service_name: &str,
        filter_name: &str,
        capability_name: &str,
    ) -> Self {
        self.manifest
            .required_interface_filter_capabilities
            .entry(filter_name.to_string())
            .or_default()
            .entry(service_name.to_string())
            .or_default()
            .insert(capability_name.to_string());
        self
    }

    /// Packages `manifest` in this service.
    pub fn package_service(mut self, manifest: Manifest) -> Self {
        self.manifest.packaged_services.push(manifest);
        self
    }

    pub fn preload_file(mut self, key: &str, path: PathBuf) -> Self {
        self.manifest
            .preloaded_files
            .push(crate::manifest::PreloadedFileInfo {
                key: key.to_string(),
                path,
            });
        self
    }

    /// The interfaces this service may bind on any service.
    pub fn with_interfaces_bindable_on_any_service(mut self, interfaces: InterfaceList) -> Self {
        self.manifest.interfaces_bindable_on_any_service = interfaces.names().clone();
        self
    }

    pub fn build(self) -> Manifest {
        self.manifest
    }
}

/// Builds the ManifestOptions of a Manifest step by step.
#[derive(Clone, Debug, Default)]
pub struct ManifestOptionsBuilder {
    options: ManifestOptions,
}

impl ManifestOptionsBuilder {
    pub fn with_instance_sharing_policy(mut self, policy: InstanceSharingPolicy) -> Self {
        self.options.instance_sharing_policy = policy;
        self
    }

    pub fn can_connect_to_instances_in_any_group(mut self, value: bool) -> Self {
        self.options.can_connect_to_instances_in_any_group = value;
        self
    }

    pub fn can_connect_to_instances_with_any_id(mut self, value: bool) -> Self {
        self.options.can_connect_to_instances_with_any_id = value;
        self
    }

    pub fn can_register_other_service_instances(mut self, value: bool) -> Self {
        self.options.can_register_other_service_instances = value;
        self
    }

    pub fn with_execution_mode(mut self, mode: ExecutionMode) -> Self {
        self.options.execution_mode = mode;
        self
    }

    pub fn with_sandbox_type(mut self, sandbox_type: &str) -> Self {
        self.options.sandbox_type = sandbox_type.to_string();
        self
    }

    pub fn build(self) -> ManifestOptions {
        self.options
    }
}
