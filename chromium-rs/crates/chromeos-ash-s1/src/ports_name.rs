// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/core/ports/name.h` and
//! `.cc`.

use std::fmt;
use std::hash::{Hash, Hasher};
use std::ops::Deref;

use chromium_base::hash::hash_ints64;

/// `mojo_legacy::core::ports::Name`: two 64-bit values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Name {
    pub v1: u64,
    pub v2: u64,
}

impl Name {
    /// The constructor.
    pub const fn new(v1: u64, v2: u64) -> Self {
        Self { v1, v2 }
    }
}

/// `operator<<(std::ostream&, const Name&)`. Writes `v1` in upper-case hex, then
/// `.v2` in the same way if `v2` is not zero.
impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:X}", self.v1)?;
        if self.v2 != 0 {
            write!(f, ".{:X}", self.v2)?;
        }
        Ok(())
    }
}

/// `mojo_legacy::core::ports::PortName`. Derefs to the `Name` it contains, as the
/// C++ class derives from `Name`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct PortName(Name);

impl PortName {
    /// The constructor.
    pub const fn new(v1: u64, v2: u64) -> Self {
        Self(Name::new(v1, v2))
    }

    /// The hash of the name, `std::hash<PortName>`.
    pub fn hash_code(&self) -> u64 {
        hash_ints64(self.v1, self.v2)
    }
}

impl Default for PortName {
    fn default() -> Self {
        Self::new(0, 0)
    }
}

impl Deref for PortName {
    type Target = Name;

    fn deref(&self) -> &Name {
        &self.0
    }
}

impl Hash for PortName {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u64(self.hash_code());
    }
}

/// `mojo_legacy::core::ports::NodeName`. Derefs to the `Name` it contains.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct NodeName(Name);

impl NodeName {
    /// The constructor.
    pub const fn new(v1: u64, v2: u64) -> Self {
        Self(Name::new(v1, v2))
    }

    /// The hash of the name, `std::hash<NodeName>`.
    pub fn hash_code(&self) -> u64 {
        hash_ints64(self.v1, self.v2)
    }
}

impl Default for NodeName {
    fn default() -> Self {
        Self::new(0, 0)
    }
}

impl Deref for NodeName {
    type Target = Name;

    fn deref(&self) -> &Name {
        &self.0
    }
}

impl Hash for NodeName {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u64(self.hash_code());
    }
}

/// `kInvalidPortName`.
pub const INVALID_PORT_NAME: PortName = PortName::new(0, 0);
/// `kInvalidNodeName`.
pub const INVALID_NODE_NAME: NodeName = NodeName::new(0, 0);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults() {
        let default_port_name = PortName::default();
        assert_eq!(INVALID_PORT_NAME, default_port_name);
        let default_node_name = NodeName::default();
        assert_eq!(INVALID_NODE_NAME, default_node_name);
    }

    #[test]
    fn port_name_checks() {
        let port_name_a = PortName::new(50, 100);
        let port_name_b = PortName::new(50, 100);
        let port_name_c = PortName::new(100, 50);
        assert_eq!(port_name_a, port_name_b);
        assert_ne!(port_name_a, port_name_c);
        assert_ne!(port_name_b, port_name_c);
        assert!(port_name_a < port_name_c);
        assert!(port_name_b < port_name_c);
        assert!(!(port_name_a < port_name_b));
        assert!(!(port_name_b < port_name_a));
        let hash_a = port_name_a.hash_code();
        let hash_b = port_name_b.hash_code();
        let hash_c = port_name_c.hash_code();
        assert_eq!(hash_a, hash_b);
        assert_ne!(hash_a, hash_c);
        assert_ne!(hash_b, hash_c);
    }

    #[test]
    fn node_name_checks() {
        let node_name_a = NodeName::new(50, 100);
        let node_name_b = NodeName::new(50, 100);
        let node_name_c = NodeName::new(100, 50);
        assert_eq!(node_name_a, node_name_b);
        assert_ne!(node_name_a, node_name_c);
        assert_ne!(node_name_b, node_name_c);
        assert!(node_name_a < node_name_c);
        assert!(node_name_b < node_name_c);
        assert!(!(node_name_a < node_name_b));
        assert!(!(node_name_b < node_name_a));
        let hash_a = node_name_a.hash_code();
        let hash_b = node_name_b.hash_code();
        let hash_c = node_name_c.hash_code();
        assert_eq!(hash_a, hash_b);
        assert_ne!(hash_a, hash_c);
        assert_ne!(hash_b, hash_c);
    }

    #[test]
    fn display_writes_upper_hex_and_second_part_only_if_set() {
        assert_eq!(Name::new(0xabc, 0).to_string(), "ABC");
        assert_eq!(Name::new(0xabc, 0x1f).to_string(), "ABC.1F");
    }
}
