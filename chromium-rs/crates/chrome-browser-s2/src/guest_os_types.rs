// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/guest_os/public/types.h` and `.cc`.
//!
//! The C++ uses the enums of two protocol buffers, `vm_tools::apps::VmType`
//! and `vm_tools::concierge::VmInfo_VmType`. Their `.proto` files are not in
//! the source tree, and no crate has them. The enums below have the values that
//! the C++ names, and no numbers. The C++ `default` branches are the
//! `Unknown` variant here, since a Rust enum has no unknown values.

use components_services_s2::app_types::AppType;
use storage_browser_s1::file_system_url::FileSystemURL;

/// `vm_tools::apps::VmType`: the kind of VM of an app.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VmType {
    #[default]
    Unknown,
    Termina,
    Arcvm,
    PluginVm,
    Borealis,
    Bruschetta,
}

/// `vm_tools::concierge::VmInfo_VmType`: the kind of VM that concierge knows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConciergeVmType {
    #[default]
    Unknown,
    Termina,
    ArcVm,
    PluginVm,
    Borealis,
    Bruschetta,
}

/// When launching apps, either a file or a string argument such as `-h`. The
/// string is bytes, as the C++ `std::string` is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LaunchArg {
    File(Box<FileSystemURL>),
    Arg(Vec<u8>),
}

/// Converts the concierge-specific type to the type that the apps API uses.
pub fn to_vm_type(vm_type: ConciergeVmType) -> VmType {
    match vm_type {
        ConciergeVmType::Termina => VmType::Termina,
        ConciergeVmType::ArcVm => VmType::Arcvm,
        ConciergeVmType::PluginVm => VmType::PluginVm,
        ConciergeVmType::Borealis => VmType::Borealis,
        ConciergeVmType::Bruschetta => VmType::Bruschetta,
        ConciergeVmType::Unknown => VmType::Unknown,
    }
}

/// Converts the VM type to the app type.
pub fn to_app_type(vm_type: VmType) -> AppType {
    match vm_type {
        VmType::Termina => AppType::Crostini,
        VmType::PluginVm => AppType::PluginVm,
        VmType::Borealis => AppType::Borealis,
        VmType::Bruschetta => AppType::Bruschetta,
        VmType::Arcvm => AppType::Arc,
        VmType::Unknown => AppType::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concierge_types_convert() {
        assert_eq!(to_vm_type(ConciergeVmType::Termina), VmType::Termina);
        assert_eq!(to_vm_type(ConciergeVmType::ArcVm), VmType::Arcvm);
        assert_eq!(to_vm_type(ConciergeVmType::PluginVm), VmType::PluginVm);
        assert_eq!(to_vm_type(ConciergeVmType::Borealis), VmType::Borealis);
        assert_eq!(to_vm_type(ConciergeVmType::Bruschetta), VmType::Bruschetta);
        assert_eq!(to_vm_type(ConciergeVmType::Unknown), VmType::Unknown);
    }

    #[test]
    fn vm_types_map_to_app_types() {
        assert_eq!(to_app_type(VmType::Termina), AppType::Crostini);
        assert_eq!(to_app_type(VmType::PluginVm), AppType::PluginVm);
        assert_eq!(to_app_type(VmType::Borealis), AppType::Borealis);
        assert_eq!(to_app_type(VmType::Bruschetta), AppType::Bruschetta);
        assert_eq!(to_app_type(VmType::Arcvm), AppType::Arc);
        assert_eq!(to_app_type(VmType::Unknown), AppType::Unknown);
    }

    #[test]
    fn launch_arg_keeps_bytes() {
        let arg = LaunchArg::Arg(vec![b'-', b'h', 0xff]);
        assert_eq!(arg, LaunchArg::Arg(vec![b'-', b'h', 0xff]));
    }
}
