// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/nearby/public/cpp/tcp_server_socket_port.{h,cc}`.

use crate::rand_generator::rand_generator;

/// A TCP server socket port number used by the Nearby Connections WifiLan
/// medium. The port number is in the interval `[MIN, MAX]`. The range does not
/// overlap the lower port numbers used by core components.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TcpServerSocketPort {
    port: u16,
}

impl TcpServerSocketPort {
    /// The lowest port. This range agrees with the Nearby Connections WifiLan
    /// implementation on GmsCore.
    pub const MIN: u16 = 49152;
    /// The highest port.
    pub const MAX: u16 = 65535;

    /// Creates a `TcpServerSocketPort` from `port`. Returns `None` if `port` is
    /// not a `u16` or is not in `[MIN, MAX]`.
    pub fn from_int(port: i32) -> Option<Self> {
        u16::try_from(port).ok().and_then(Self::from_u16)
    }

    /// Creates a `TcpServerSocketPort` from `port`. Returns `None` if `port` is
    /// not in `[MIN, MAX]`.
    pub fn from_u16(port: u16) -> Option<Self> {
        if is_port_in_range(port) {
            Some(Self { port })
        } else {
            None
        }
    }

    /// Creates a `TcpServerSocketPort` with a random port number in
    /// `[MIN, MAX]`.
    pub fn random() -> Self {
        Self {
            port: generate_random_port(),
        }
    }

    /// The port number.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// The C++ private constructor, which `CHECK`s the range.
    ///
    /// # Panics
    ///
    /// Panics when `port` is not in `[MIN, MAX]`.
    fn new(port: u16) -> Self {
        assert!(is_port_in_range(port), "port {port} is out of range");
        Self { port }
    }
}

/// The C++ public default constructor: a random port.
impl Default for TcpServerSocketPort {
    fn default() -> Self {
        Self::new(generate_random_port())
    }
}

fn is_port_in_range(port: u16) -> bool {
    (TcpServerSocketPort::MIN..=TcpServerSocketPort::MAX).contains(&port)
}

/// Generates a random number in `[MIN, MAX]` inclusive.
fn generate_random_port() -> u16 {
    let range = u64::from(TcpServerSocketPort::MAX - TcpServerSocketPort::MIN) + 1;
    // The result is below `range`, so it fits in a `u16` after the offset.
    let offset = rand_generator(range);
    u16::try_from(u64::from(TcpServerSocketPort::MIN) + offset).unwrap_or(TcpServerSocketPort::MIN)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_int() {
        // Can't convert input to uint16_t.
        assert!(TcpServerSocketPort::from_int(-1).is_none());
        // Outside of restricted range.
        assert!(TcpServerSocketPort::from_int(i32::from(TcpServerSocketPort::MIN) - 1).is_none());
        assert!(TcpServerSocketPort::from_int(i32::from(TcpServerSocketPort::MAX) + 1).is_none());
        // Inside restricted range.
        let port = TcpServerSocketPort::from_int(i32::from(TcpServerSocketPort::MIN));
        assert_eq!(port.map(|p| p.port()), Some(TcpServerSocketPort::MIN));
        let port = TcpServerSocketPort::from_int(i32::from(TcpServerSocketPort::MAX));
        assert_eq!(port.map(|p| p.port()), Some(TcpServerSocketPort::MAX));
    }

    #[test]
    fn from_u16() {
        // Outside of restricted range. Note: MAX is the maximum uint16_t, so the
        // bound above cannot be tested.
        assert!(TcpServerSocketPort::from_u16(TcpServerSocketPort::MIN - 1).is_none());
        // Inside restricted range.
        let port = TcpServerSocketPort::from_u16(TcpServerSocketPort::MIN);
        assert_eq!(port.map(|p| p.port()), Some(TcpServerSocketPort::MIN));
        let port = TcpServerSocketPort::from_u16(TcpServerSocketPort::MAX);
        assert_eq!(port.map(|p| p.port()), Some(TcpServerSocketPort::MAX));
    }

    #[test]
    fn random() {
        // The random value is inside the restricted range. The C++ test checks
        // the exclusive bounds, and so does this one.
        let port = TcpServerSocketPort::random();
        assert!(port.port() > TcpServerSocketPort::MIN);
        assert!(port.port() < TcpServerSocketPort::MAX);
    }
}
