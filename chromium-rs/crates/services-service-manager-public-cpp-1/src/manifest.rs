// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/service_manager/public/cpp/manifest.{h,cc}.
//!
//! ServiceName, CapabilityName, InterfaceName and FilterName are String here.
//! The C++ Manifest::Options is ManifestOptions, and Manifest::DisplayName is
//! DisplayName. Manifest::InterfaceList is InterfaceList.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use crate::stand_ins::InterfaceName;

pub type InterfaceNameSet = BTreeSet<String>;
pub type CapabilityNameSet = BTreeSet<String>;
pub type ExposedCapabilityMap = BTreeMap<String, InterfaceNameSet>;
pub type RequiredCapabilityMap = BTreeMap<String, CapabilityNameSet>;

/// The display name of a service, shown for example in a task manager.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum DisplayName {
    #[default]
    Default,
    RawString(String),
    ResourceId(i32),
}

impl From<&str> for DisplayName {
    fn from(raw_string: &str) -> Self {
        DisplayName::RawString(raw_string.to_string())
    }
}

impl From<i32> for DisplayName {
    fn from(resource_id: i32) -> Self {
        DisplayName::ResourceId(resource_id)
    }
}

/// Whether instances of a service are shared across groups or instance ids.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InstanceSharingPolicy {
    /// Every tuple of group and instance id is a unique instance.
    #[default]
    NoSharing,
    /// One instance exists, whatever the group and the instance id.
    Singleton,
    /// One instance exists for each instance id, whatever the group.
    SharedAcrossGroups,
}

/// How instances of a service are launched.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ExecutionMode {
    /// Built into the embedder, and run in the browser process.
    #[default]
    InProcessBuiltin,
    /// Built into the embedder, and run in a sandboxed child process.
    OutOfProcessBuiltin,
    /// Run from a standalone executable on disk.
    StandaloneExecutable,
}

/// Options of how a service is launched and how it can reach other instances.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestOptions {
    pub instance_sharing_policy: InstanceSharingPolicy,
    pub can_connect_to_instances_in_any_group: bool,
    pub can_connect_to_instances_with_any_id: bool,
    pub can_register_other_service_instances: bool,
    pub execution_mode: ExecutionMode,
    pub sandbox_type: String,
}

impl Default for ManifestOptions {
    fn default() -> Self {
        Self {
            instance_sharing_policy: InstanceSharingPolicy::NoSharing,
            can_connect_to_instances_in_any_group: false,
            can_connect_to_instances_with_any_id: false,
            can_register_other_service_instances: false,
            execution_mode: ExecutionMode::InProcessBuiltin,
            sandbox_type: "utility".to_string(),
        }
    }
}

/// A file that a service needs, though it cannot open it itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreloadedFileInfo {
    /// The key for locating the open file descriptor.
    pub key: String,
    /// The path of the file.
    pub path: PathBuf,
}

/// The interfaces named by a list of types, as a set of names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InterfaceList {
    names: InterfaceNameSet,
}

impl InterfaceList {
    /// The list of `names`.
    pub fn new(names: &[&str]) -> Self {
        Self {
            names: get_interface_names(names),
        }
    }

    pub fn names(&self) -> &InterfaceNameSet {
        &self.names
    }
}

/// The C++ name of the interface `T`.
pub fn get_interface_name<T: InterfaceName + ?Sized>() -> &'static str {
    T::NAME
}

/// The set of `names`.
pub fn get_interface_names(names: &[&str]) -> InterfaceNameSet {
    names.iter().map(|name| name.to_string()).collect()
}

/// An InterfaceList of the interface types given, as in `InterfaceList<A, B>()`.
#[macro_export]
macro_rules! interface_list {
    ($($interface:ty),* $(,)?) => {
        $crate::manifest::InterfaceList::new(&[$($crate::manifest::get_interface_name::<$interface>()),*])
    };
}

/// Metadata about a service that the Service Manager needs to start and control
/// its instances.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Manifest {
    pub service_name: String,
    pub display_name: DisplayName,
    pub options: ManifestOptions,
    /// The capabilities this service exposes, each with its interfaces.
    pub exposed_capabilities: ExposedCapabilityMap,
    /// The capabilities this service requires, by service name.
    pub required_capabilities: RequiredCapabilityMap,
    /// Deprecated: exposed capabilities scoped to a named interface filter.
    pub exposed_interface_filter_capabilities: BTreeMap<String, ExposedCapabilityMap>,
    /// Deprecated: required capabilities scoped to a named interface filter.
    pub required_interface_filter_capabilities: BTreeMap<String, RequiredCapabilityMap>,
    /// Services packaged by this one, which it starts itself.
    pub packaged_services: Vec<Manifest>,
    pub preloaded_files: Vec<PreloadedFileInfo>,
    /// The interfaces this service may bind on any service.
    pub interfaces_bindable_on_any_service: InterfaceNameSet,
}

impl Manifest {
    /// Adds the exposed and required capabilities, the interface filter
    /// capabilities, the packaged services and the preloaded files of `other`.
    pub fn amend(&mut self, other: Manifest) -> &mut Self {
        for (capability_name, interface_names) in other.exposed_capabilities {
            let exposed = self
                .exposed_capabilities
                .entry(capability_name)
                .or_default();
            exposed.extend(interface_names);
        }
        for (filter_name, capabilities_map) in other.exposed_interface_filter_capabilities {
            for (capability_name, interface_names) in capabilities_map {
                let exposed = self
                    .exposed_interface_filter_capabilities
                    .entry(filter_name.clone())
                    .or_default()
                    .entry(capability_name)
                    .or_default();
                exposed.extend(interface_names);
            }
        }
        for (service, capability_names) in other.required_capabilities {
            let required = self.required_capabilities.entry(service).or_default();
            required.extend(capability_names);
        }
        for (filter_name, capability_maps) in other.required_interface_filter_capabilities {
            for (service, capability_names) in capability_maps {
                let required = self
                    .required_interface_filter_capabilities
                    .entry(filter_name.clone())
                    .or_default()
                    .entry(service)
                    .or_default();
                required.extend(capability_names);
            }
        }
        self.packaged_services.extend(other.packaged_services);
        self.preloaded_files.extend(other.preloaded_files);
        self
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::PathBuf;

    use chromium_mojom::services::service_manager::public::mojom::connector::Connector as MojomConnector;
    use chromium_mojom::services::service_manager::public::mojom::connector::ProcessMetadata as MojomProcessMetadata;

    use super::*;
    use crate::manifest_builder::{ManifestBuilder, ManifestOptionsBuilder};

    const TEST_SERVICE_NAME: &str = "test_service";

    fn set(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    fn packaged_service_1_manifest() -> Manifest {
        ManifestBuilder::default()
            .with_service_name("service_1")
            .with_display_name("Service 1")
            .build()
    }

    fn packaged_service_2_manifest() -> Manifest {
        ManifestBuilder::default()
            .with_service_name("service_2")
            .with_display_name("Service 2")
            .build()
    }

    fn create_test_manifest() -> Manifest {
        ManifestBuilder::default()
            .with_service_name(TEST_SERVICE_NAME)
            .with_display_name("The Test Service, Obviously")
            .with_options(
                ManifestOptionsBuilder::default()
                    .with_sandbox_type("none")
                    .with_instance_sharing_policy(InstanceSharingPolicy::SharedAcrossGroups)
                    .can_connect_to_instances_with_any_id(true)
                    .can_connect_to_instances_in_any_group(true)
                    .can_register_other_service_instances(false)
                    .build(),
            )
            .expose_capability_list(
                "capability_1",
                interface_list!(dyn MojomConnector, dyn MojomProcessMetadata),
            )
            .expose_capability_list("capability_2", interface_list!(dyn MojomConnector))
            .require_capability("service_42", "computation")
            .require_capability("frobinator", "frobination")
            .expose_interface_filter_capability_deprecated_list(
                "navigation:frame",
                "filter_capability_1",
                interface_list!(dyn MojomConnector),
            )
            .require_interface_filter_capability_deprecated(
                "browser",
                "navigation:frame",
                "some_filter_capability",
            )
            .require_interface_filter_capability_deprecated(
                "browser",
                "navigation:frame",
                "another_filter_capability",
            )
            .package_service(packaged_service_1_manifest())
            .package_service(packaged_service_2_manifest())
            .preload_file("file1_key", PathBuf::from("AUTOEXEC.BAT"))
            .preload_file("file2_key", PathBuf::from("CONFIG.SYS"))
            .preload_file("file3_key", PathBuf::from(".vimrc"))
            .build()
    }

    #[test]
    fn basic_builder() {
        let manifest = create_test_manifest();
        assert_eq!(TEST_SERVICE_NAME, manifest.service_name);
        assert_eq!("none", manifest.options.sandbox_type);
        assert!(manifest.options.can_connect_to_instances_in_any_group);
        assert!(manifest.options.can_connect_to_instances_with_any_id);
        assert!(!manifest.options.can_register_other_service_instances);
        assert_eq!(
            InstanceSharingPolicy::SharedAcrossGroups,
            manifest.options.instance_sharing_policy
        );
        assert_eq!(2, manifest.exposed_capabilities.len());
        assert_eq!(
            set(&[
                get_interface_name::<dyn MojomConnector>(),
                get_interface_name::<dyn MojomProcessMetadata>()
            ]),
            manifest.exposed_capabilities["capability_1"]
        );
        assert_eq!(
            set(&[get_interface_name::<dyn MojomConnector>()]),
            manifest.exposed_capabilities["capability_2"]
        );
        assert_eq!(2, manifest.required_capabilities.len());
        assert_eq!(
            set(&["computation"]),
            manifest.required_capabilities["service_42"]
        );
        assert_eq!(
            set(&["frobination"]),
            manifest.required_capabilities["frobinator"]
        );
        assert_eq!(1, manifest.exposed_interface_filter_capabilities.len());
        assert_eq!(
            set(&[get_interface_name::<dyn MojomConnector>()]),
            manifest.exposed_interface_filter_capabilities["navigation:frame"]
                ["filter_capability_1"]
        );
        assert_eq!(1, manifest.required_interface_filter_capabilities.len());
        assert_eq!(
            set(&["another_filter_capability", "some_filter_capability"]),
            manifest.required_interface_filter_capabilities["navigation:frame"]["browser"]
        );
        assert_eq!(2, manifest.packaged_services.len());
        assert_eq!(
            packaged_service_1_manifest().service_name,
            manifest.packaged_services[0].service_name
        );
        assert_eq!(3, manifest.preloaded_files.len());
    }

    #[test]
    fn amend() {
        // Everything is merged when amending capability metadata that overlaps.
        let mut manifest = ManifestBuilder::default()
            .expose_capability("cap1", ["interface1", "interface2"])
            .require_capability("service1", "cap2")
            .require_capability("service2", "cap3")
            .expose_interface_filter_capability_deprecated(
                "filter1",
                "filtercap1",
                ["interface3", "interface4"],
            )
            .require_interface_filter_capability_deprecated("service3", "filter2", "filtercap2")
            .build();
        let overlay = ManifestBuilder::default()
            .expose_capability("cap1", ["xinterface1"])
            .expose_capability("xcap1", ["xinterface2"])
            .require_capability("xservice1", "xcap2")
            .expose_interface_filter_capability_deprecated("filter1", "filtercap1", ["xinterface3"])
            .expose_interface_filter_capability_deprecated(
                "xfilter1",
                "xfiltercap1",
                ["xinterface4"],
            )
            .require_interface_filter_capability_deprecated("xservice2", "xfilter2", "xfiltercap2")
            .build();
        manifest.amend(overlay);

        let exposed_capabilities = &manifest.exposed_capabilities;
        assert_eq!(2, exposed_capabilities.len());
        assert_eq!(
            set(&["interface1", "interface2", "xinterface1"]),
            exposed_capabilities["cap1"]
        );
        assert_eq!(set(&["xinterface2"]), exposed_capabilities["xcap1"]);

        let required_capabilities = &manifest.required_capabilities;
        assert_eq!(3, required_capabilities.len());
        assert_eq!(set(&["cap2"]), required_capabilities["service1"]);
        assert_eq!(set(&["cap3"]), required_capabilities["service2"]);
        assert_eq!(set(&["xcap2"]), required_capabilities["xservice1"]);

        let exposed_filters = &manifest.exposed_interface_filter_capabilities;
        assert_eq!(2, exposed_filters.len());
        assert_eq!(
            set(&["interface3", "interface4", "xinterface3"]),
            exposed_filters["filter1"]["filtercap1"]
        );
        assert_eq!(
            set(&["xinterface4"]),
            exposed_filters["xfilter1"]["xfiltercap1"]
        );

        let required_filters = &manifest.required_interface_filter_capabilities;
        assert_eq!(2, required_filters.len());
        assert_eq!(
            set(&["filtercap2"]),
            required_filters["filter2"]["service3"]
        );
        assert_eq!(
            set(&["xfiltercap2"]),
            required_filters["xfilter2"]["xservice2"]
        );
    }
}
