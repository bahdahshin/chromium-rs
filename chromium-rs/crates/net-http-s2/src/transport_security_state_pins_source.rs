// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/transport_security_state_pins_source.h`: the static
//! public key pins, as generated data.
//!
//! The C++ struct holds a function pointer to the lookup. Here it is a trait,
//! so the generated table can be any implementation.

use net_base_s2::hash_value::SHA256HashValue;

/// `TransportSecurityStatePinsSource::Pinset`: the accepted and the rejected
/// SubjectPublicKeyInfo hashes of a pin set.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pinset {
    /// `accepted_pins`: hashes that may be in the chain.
    pub accepted_pins: Vec<SHA256HashValue>,
    /// `rejected_pins`: hashes that must not be in the chain.
    pub rejected_pins: Vec<SHA256HashValue>,
}

/// `TransportSecurityStatePinsSource::HostPin`: the pin set of a host, and
/// whether subdomains are covered too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HostPin<'a> {
    /// The pin set. It is shared by all the hosts that use it.
    pub pinset: &'a Pinset,
    /// Whether subdomains of the host are covered.
    pub include_subdomains: bool,
}

/// `TransportSecurityStatePinsSource`: the generated static pins, looked up by
/// host name.
pub trait TransportSecurityStatePinsSource: Send + Sync {
    /// `find_host_pin`: the pin of `hostname`, if it has one. `hostname` is
    /// lowercase.
    fn find_host_pin(&self, hostname: &str) -> Option<HostPin<'_>>;
}
