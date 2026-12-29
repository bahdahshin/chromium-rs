// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/core/ports/port_ref.h`
//! and `port_ref.cc`.

use chromeos_ash_s1::ports_name::PortName;

use crate::port::SharedPort;

/// `mojo_legacy::core::ports::PortRef`: a port name, with a reference to the
/// port if it is valid.
#[derive(Clone, Default)]
pub struct PortRef {
    name: PortName,
    port: Option<SharedPort>,
}

impl PortRef {
    /// `PortRef(const PortName& name, scoped_refptr<Port> port)`.
    pub fn new(name: PortName, port: Option<SharedPort>) -> Self {
        Self { name, port }
    }

    /// `name()`.
    pub fn name(&self) -> PortName {
        self.name
    }

    /// `is_valid()`.
    pub fn is_valid(&self) -> bool {
        self.port.is_some()
    }

    /// `PortRef::port()`, which is private to `PortLocker` in C++.
    pub fn port(&self) -> Option<&SharedPort> {
        self.port.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::port::Port;
    use std::sync::{Arc, Mutex};

    // `Port` holds user messages, which are trait objects without a `Send`
    // bound, so a port is shared only on one thread here.
    #[test]
    #[allow(clippy::arc_with_non_send_sync)]
    fn default_ref_is_invalid_and_copies_share_the_port() {
        let empty = PortRef::default();
        assert!(!empty.is_valid());
        assert!(empty.port().is_none());
        let shared: SharedPort = Arc::new(Mutex::new(Port::new(1, 1)));
        let valid = PortRef::new(PortName::new(1, 2), Some(shared.clone()));
        let copy = valid.clone();
        assert!(copy.is_valid());
        assert_eq!(copy.name(), PortName::new(1, 2));
        assert!(Arc::ptr_eq(copy.port().expect("port"), &shared));
    }
}
