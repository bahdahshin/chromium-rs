// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/dbus_interfaces/org_freedesktop_systemd1_Manager.h`.
//!
//! The C++ header is generated. It declares only the names and GVariant types
//! of the methods and properties of the interface, as constants, and has no
//! functions. Each C++ struct is a unit struct here, with its constants as
//! associated constants. The C++ namespace
//! `remoting::org_freedesktop_systemd1_Manager` is this module.

/// Method `GetUnit`.
pub struct GetUnit;

impl GetUnit {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.systemd1.Manager";
    pub const METHOD_NAME: &'static str = "GetUnit";
    /// The type of the input arguments, as a GVariant type string.
    pub const IN_TYPE: &'static str = "(s)";
    /// The type of the output arguments, as a GVariant type string.
    pub const OUT_TYPE: &'static str = "(o)";
}

/// Method `ListUnitsByPatterns`.
pub struct ListUnitsByPatterns;

impl ListUnitsByPatterns {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.systemd1.Manager";
    pub const METHOD_NAME: &'static str = "ListUnitsByPatterns";
    /// The type of the input arguments, as a GVariant type string: the states,
    /// then the patterns.
    pub const IN_TYPE: &'static str = "(asas)";
    /// The type of the output arguments, as a GVariant type string. Each unit
    /// is (name, description, load_state, active_state, sub_state, following,
    /// unit_path, job_id, job_type, job_path).
    pub const OUT_TYPE: &'static str = "(a(ssssssouso))";
}

/// Property `Environment`.
pub struct Environment;

impl Environment {
    pub const INTERFACE_NAME: &'static str = "org.freedesktop.systemd1.Manager";
    pub const PROPERTY_NAME: &'static str = "Environment";
    /// The type of the property, as a GVariant type string.
    pub const TYPE: &'static str = "as";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_types_match_the_header() {
        assert_eq!(GetUnit::IN_TYPE, "(s)");
        assert_eq!(GetUnit::OUT_TYPE, "(o)");
        assert_eq!(ListUnitsByPatterns::IN_TYPE, "(asas)");
        assert_eq!(ListUnitsByPatterns::OUT_TYPE, "(a(ssssssouso))");
        assert_eq!(Environment::TYPE, "as");
        assert_eq!(Environment::PROPERTY_NAME, "Environment");
    }
}
