// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/enterprise/data_controls/core/browser/component.{h,cc}`.
//!
//! The C++ overloads `GetComponentMapping` are named apart here:
//! [`component_from_str`] is the `std::string_view` overload and
//! [`component_to_string`] is the `Component` overload.

/// `data_controls::Component`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Component {
    UnknownComponent,
    /// ARC++ as a Guest OS.
    Arc,
    /// Crostini as a Guest OS.
    Crostini,
    /// Deprecated Plugin VM destination. Do not reuse.
    PluginVm,
    /// Removable disk.
    Usb,
    /// Google drive for file storage.
    Drive,
    /// Microsoft OneDrive for file storage.
    OneDrive,
}

/// `data_controls::kArc`.
pub const ARC: &str = "ARC";
/// `data_controls::kCrostini`.
pub const CROSTINI: &str = "CROSTINI";
/// `data_controls::kPluginVm`.
pub const PLUGIN_VM: &str = "PLUGIN_VM";
/// `data_controls::kDrive`.
pub const DRIVE: &str = "DRIVE";
/// `data_controls::kOneDrive`.
pub const ONE_DRIVE: &str = "ONEDRIVE";
/// `data_controls::kUsb`.
pub const USB: &str = "USB";

/// `data_controls::kAllComponents`, in the C++ order.
pub const ALL_COMPONENTS: [Component; 6] = [
    Component::Arc,
    Component::Crostini,
    Component::PluginVm,
    Component::Usb,
    Component::Drive,
    Component::OneDrive,
];

/// `::dlp::DlpComponent`, from `chromeos/dbus/dlp/dlp_service.proto`. That
/// proto is not in the source tree, so only the values this file uses are
/// written here, with the C++ names. They are not numbers of the wire format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DlpComponent {
    UnknownComponent,
    Arc,
    Crostini,
    PluginVm,
    GoogleDrive,
    Usb,
}

/// `GetComponentMapping(std::string_view component)`: the component with the
/// given name, or `UnknownComponent`. The name must match exactly. `OneDrive`
/// is in this mapping, as in the C++ string map.
pub fn component_from_str(component: &str) -> Component {
    match component {
        ARC => Component::Arc,
        CROSTINI => Component::Crostini,
        PLUGIN_VM => Component::PluginVm,
        DRIVE => Component::Drive,
        USB => Component::Usb,
        ONE_DRIVE => Component::OneDrive,
        _ => Component::UnknownComponent,
    }
}

/// `GetComponentMapping(Component component)`: the name of the component. An
/// empty string for `UnknownComponent`.
pub fn component_to_string(component: Component) -> String {
    let name = match component {
        Component::Arc => ARC,
        Component::Crostini => CROSTINI,
        Component::PluginVm => PLUGIN_VM,
        Component::Drive => DRIVE,
        Component::OneDrive => ONE_DRIVE,
        Component::Usb => USB,
        Component::UnknownComponent => "",
    };
    name.to_owned()
}

/// `GetComponentProtoMapping(const std::string& component)`. `OneDrive` has no
/// entry in the proto mapping, so it gives `UnknownComponent`, as in the C++.
pub fn component_proto_mapping(component: &str) -> DlpComponent {
    match component {
        ARC => DlpComponent::Arc,
        CROSTINI => DlpComponent::Crostini,
        PLUGIN_VM => DlpComponent::PluginVm,
        DRIVE => DlpComponent::GoogleDrive,
        USB => DlpComponent::Usb,
        _ => DlpComponent::UnknownComponent,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_map_to_components() {
        assert_eq!(component_from_str("ARC"), Component::Arc);
        assert_eq!(component_from_str("ONEDRIVE"), Component::OneDrive);
        assert_eq!(component_from_str("PLUGIN_VM"), Component::PluginVm);
        assert_eq!(component_from_str("arc"), Component::UnknownComponent);
        assert_eq!(component_from_str(""), Component::UnknownComponent);
    }

    #[test]
    fn components_map_to_names() {
        assert_eq!(component_to_string(Component::Usb), "USB");
        assert_eq!(component_to_string(Component::OneDrive), "ONEDRIVE");
        assert_eq!(component_to_string(Component::UnknownComponent), "");
    }

    #[test]
    fn every_listed_component_round_trips_through_its_name() {
        for component in ALL_COMPONENTS {
            assert_eq!(
                component_from_str(&component_to_string(component)),
                component
            );
        }
        assert_eq!(ALL_COMPONENTS.len(), 6);
    }

    #[test]
    fn proto_mapping_leaves_out_one_drive() {
        assert_eq!(component_proto_mapping("DRIVE"), DlpComponent::GoogleDrive);
        assert_eq!(component_proto_mapping("USB"), DlpComponent::Usb);
        assert_eq!(
            component_proto_mapping("ONEDRIVE"),
            DlpComponent::UnknownComponent
        );
        assert_eq!(component_proto_mapping("CROSTINI"), DlpComponent::Crostini);
    }
}
