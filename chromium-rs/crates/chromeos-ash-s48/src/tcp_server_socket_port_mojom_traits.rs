// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/nearby/public/mojom/tcp_server_socket_port_mojom_traits.{h,cc}`.
//!
//! The wire form is the `TcpServerSocketPort` of the sharing mojom, which has one
//! field, `port`. It is [`TcpServerSocketPortData`] here, since the generated
//! type is not in `chromium-mojom`.

use chromeos_ash_s16::tcp_server_socket_port::TcpServerSocketPort;

/// The wire form of the sharing `TcpServerSocketPort`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TcpServerSocketPortData {
    pub port: u16,
}

/// `StructTraits::port`.
pub fn port(port: &TcpServerSocketPort) -> u16 {
    port.port()
}

/// `StructTraits::Read`. `FromUInt16` checks the range of the port, and the
/// read fails when it is not valid.
pub fn read_tcp_server_socket_port(data: &TcpServerSocketPortData) -> Option<TcpServerSocketPort> {
    TcpServerSocketPort::from_u16(data.port)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_valid_port_reads_and_keeps_its_number() {
        for number in [0u16, 1, 80, 443, 8080, 65535] {
            let data = TcpServerSocketPortData { port: number };
            // The read gives what `FromUInt16` gives for the same number.
            let expected = TcpServerSocketPort::from_u16(number);
            let read = read_tcp_server_socket_port(&data);
            assert_eq!(expected.is_some(), read.is_some());
            if let Some(read) = read {
                assert_eq!(number, port(&read));
            }
        }
    }

    #[test]
    fn a_port_that_from_u16_rejects_does_not_read() {
        let rejected: Vec<u16> = (0u16..=u16::MAX)
            .filter(|number| TcpServerSocketPort::from_u16(*number).is_none())
            .collect();
        for number in rejected {
            assert_eq!(
                None,
                read_tcp_server_socket_port(&TcpServerSocketPortData { port: number })
            );
        }
    }
}
