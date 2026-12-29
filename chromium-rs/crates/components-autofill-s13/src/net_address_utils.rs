// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/webrtc/net_address_utils.h` and `.cc`.
//!
//! The webrtc types `webrtc::SocketAddress` and `webrtc::IPAddress` are in no
//! crate. The functions use only the operations below, which are the
//! [`WebrtcAddressTypes`] trait. The conversions between `net` types and the
//! `sockaddr` layout are ported here, with the `net-base` crates.

use net_base_s1::ip_address::IPAddress;
use net_base_s2::ip_endpoint::IPEndPoint;

/// The size of `sockaddr_storage` on Linux, the buffer of the conversions.
pub const SOCKADDR_STORAGE_SIZE: usize = 128;

/// The operations that this file uses from `webrtc::SocketAddress` and
/// `webrtc::IPAddress`.
pub trait WebrtcAddressTypes {
    /// `webrtc::IPAddress`.
    type IpAddress;
    /// `webrtc::SocketAddress`.
    type SocketAddress;

    /// `webrtc::IPAddress(uint32_t)`. `address` is in host byte order.
    fn ip_address_from_v4(&self, address: u32) -> Self::IpAddress;
    /// `webrtc::IPAddress(in6_addr)`.
    fn ip_address_from_v6(&self, address: [u8; 16]) -> Self::IpAddress;
    /// `webrtc::IPAddress()`, the address that is neither IPv4 nor IPv6.
    fn ip_address_unspecified(&self) -> Self::IpAddress;
    /// `webrtc::SocketAddress(const IPAddress&, int port)`.
    fn socket_address_new(&self, ip: &Self::IpAddress, port: u16) -> Self::SocketAddress;
    /// `webrtc::SocketAddressFromSockAddrStorage()`. `None` when it fails.
    fn socket_address_from_sockaddr_storage(
        &self,
        storage: &[u8; SOCKADDR_STORAGE_SIZE],
    ) -> Option<Self::SocketAddress>;
    /// `SocketAddress::ToSockAddrStorage()`. Writes the `sockaddr` of
    /// `address` to the start of `storage` and returns its size, or 0 when
    /// the address cannot be converted.
    fn socket_address_to_sockaddr_storage(
        &self,
        address: &Self::SocketAddress,
        storage: &mut [u8; SOCKADDR_STORAGE_SIZE],
    ) -> usize;
}

/// `webrtc::IPEndPointToSocketAddress()`. Writes `address` only on success.
pub fn ip_endpoint_to_socket_address<T: WebrtcAddressTypes>(
    types: &T,
    ip_endpoint: &IPEndPoint,
    address: &mut T::SocketAddress,
) -> bool {
    let mut storage = [0u8; SOCKADDR_STORAGE_SIZE];
    if ip_endpoint.to_sock_addr(&mut storage).is_none() {
        return false;
    }
    match types.socket_address_from_sockaddr_storage(&storage) {
        Some(converted) => {
            *address = converted;
            true
        }
        None => false,
    }
}

/// `webrtc::SocketAddressToIPEndPoint()`. Writes `ip_endpoint` only on
/// success.
pub fn socket_address_to_ip_endpoint<T: WebrtcAddressTypes>(
    types: &T,
    address: &T::SocketAddress,
    ip_endpoint: &mut IPEndPoint,
) -> bool {
    let mut storage = [0u8; SOCKADDR_STORAGE_SIZE];
    let size = types.socket_address_to_sockaddr_storage(address, &mut storage);
    if size == 0 {
        return false;
    }
    // `size` is never larger than the storage; a larger value fails here
    // instead of reading past it.
    match storage.get(..size).and_then(IPEndPoint::from_sock_addr) {
        Some(converted) => {
            *ip_endpoint = converted;
            true
        }
        None => false,
    }
}

/// `webrtc::NetIPAddressToRtcIPAddress()`. An address that is neither IPv4
/// nor IPv6 gives the unspecified webrtc address.
pub fn net_ip_address_to_rtc_ip_address<T: WebrtcAddressTypes>(
    types: &T,
    ip_address: &IPAddress,
) -> T::IpAddress {
    let bytes = ip_address.bytes().span();
    if ip_address.is_ipv4() {
        // `base::U32FromBigEndian()` of the first four bytes.
        if let Some(v4) = bytes.get(..4).and_then(|b| <[u8; 4]>::try_from(b).ok()) {
            return types.ip_address_from_v4(u32::from_be_bytes(v4));
        }
        return types.ip_address_unspecified();
    }
    if ip_address.is_ipv6() {
        if let Ok(v6) = <[u8; 16]>::try_from(bytes) {
            return types.ip_address_from_v6(v6);
        }
        return types.ip_address_unspecified();
    }
    types.ip_address_unspecified()
}

/// `webrtc::RtcIPAddressToNetIPAddress()`. The port is 0. The result is the
/// empty address when the conversion fails, as for the default `IPEndPoint`.
pub fn rtc_ip_address_to_net_ip_address<T: WebrtcAddressTypes>(
    types: &T,
    ip_address: &T::IpAddress,
) -> IPAddress {
    let socket_address = types.socket_address_new(ip_address, 0);
    let mut ip_endpoint = IPEndPoint::default();
    socket_address_to_ip_endpoint(types, &socket_address, &mut ip_endpoint);
    *ip_endpoint.address()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The webrtc types, with the same meaning: an IPv4 address in host byte
    /// order, an IPv6 address, or the unspecified address.
    #[derive(Debug, Clone, PartialEq)]
    enum FakeIp {
        Unspecified,
        V4(u32),
        V6([u8; 16]),
    }

    #[derive(Debug, Clone, PartialEq)]
    struct FakeSocket {
        ip: FakeIp,
        port: u16,
    }

    /// Uses the real `net` conversions for the `sockaddr` layout, so that the
    /// tests check the logic of this file.
    struct Fake;

    impl WebrtcAddressTypes for Fake {
        type IpAddress = FakeIp;
        type SocketAddress = FakeSocket;

        fn ip_address_from_v4(&self, address: u32) -> FakeIp {
            FakeIp::V4(address)
        }

        fn ip_address_from_v6(&self, address: [u8; 16]) -> FakeIp {
            FakeIp::V6(address)
        }

        fn ip_address_unspecified(&self) -> FakeIp {
            FakeIp::Unspecified
        }

        fn socket_address_new(&self, ip: &FakeIp, port: u16) -> FakeSocket {
            FakeSocket {
                ip: ip.clone(),
                port,
            }
        }

        fn socket_address_from_sockaddr_storage(
            &self,
            storage: &[u8; SOCKADDR_STORAGE_SIZE],
        ) -> Option<FakeSocket> {
            let endpoint = IPEndPoint::from_sock_addr(storage)?;
            let ip = match endpoint.address().bytes().span() {
                [a, b, c, d] => FakeIp::V4(u32::from_be_bytes([*a, *b, *c, *d])),
                v6 => FakeIp::V6(<[u8; 16]>::try_from(v6).ok()?),
            };
            Some(FakeSocket {
                ip,
                port: endpoint.port(),
            })
        }

        fn socket_address_to_sockaddr_storage(
            &self,
            address: &FakeSocket,
            storage: &mut [u8; SOCKADDR_STORAGE_SIZE],
        ) -> usize {
            let bytes: Vec<u8> = match &address.ip {
                FakeIp::Unspecified => return 0,
                FakeIp::V4(v4) => v4.to_be_bytes().to_vec(),
                FakeIp::V6(v6) => v6.to_vec(),
            };
            let endpoint = IPEndPoint::new(IPAddress::new(&bytes), address.port, None);
            endpoint.to_sock_addr(storage).unwrap_or(0)
        }
    }

    fn endpoint(bytes: &[u8], port: u16) -> IPEndPoint {
        IPEndPoint::new(IPAddress::new(bytes), port, None)
    }

    #[test]
    fn net_ipv4_becomes_host_order_u32() {
        let ip = IPAddress::new(&[192, 168, 1, 2]);
        assert_eq!(
            net_ip_address_to_rtc_ip_address(&Fake, &ip),
            FakeIp::V4(0xC0A8_0102)
        );
    }

    #[test]
    fn net_ipv6_is_copied() {
        let bytes = [0x20, 0x01, 0x0d, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1];
        let ip = IPAddress::new(&bytes);
        assert_eq!(
            net_ip_address_to_rtc_ip_address(&Fake, &ip),
            FakeIp::V6(bytes)
        );
    }

    #[test]
    fn net_empty_address_is_unspecified() {
        assert_eq!(
            net_ip_address_to_rtc_ip_address(&Fake, &IPAddress::default()),
            FakeIp::Unspecified
        );
    }

    #[test]
    fn rtc_ipv4_becomes_net_address() {
        let ip = rtc_ip_address_to_net_ip_address(&Fake, &FakeIp::V4(0x0A00_0001));
        assert_eq!(ip.bytes().span(), &[10, 0, 0, 1]);
    }

    #[test]
    fn rtc_unspecified_gives_empty_net_address() {
        let ip = rtc_ip_address_to_net_ip_address(&Fake, &FakeIp::Unspecified);
        assert!(ip.bytes().span().is_empty());
    }

    #[test]
    fn endpoint_to_socket_address_keeps_address_and_port() {
        let mut address = FakeSocket {
            ip: FakeIp::Unspecified,
            port: 0,
        };
        let ok =
            ip_endpoint_to_socket_address(&Fake, &endpoint(&[10, 0, 0, 1], 8080), &mut address);
        assert!(ok);
        assert_eq!(
            address,
            FakeSocket {
                ip: FakeIp::V4(0x0A00_0001),
                port: 8080
            }
        );
    }

    #[test]
    fn endpoint_without_address_fails_and_leaves_output_alone() {
        let mut address = FakeSocket {
            ip: FakeIp::V4(7),
            port: 9,
        };
        let ok = ip_endpoint_to_socket_address(&Fake, &IPEndPoint::default(), &mut address);
        assert!(!ok);
        assert_eq!(
            address,
            FakeSocket {
                ip: FakeIp::V4(7),
                port: 9
            }
        );
    }

    #[test]
    fn unspecified_socket_address_fails_and_leaves_output_alone() {
        let address = FakeSocket {
            ip: FakeIp::Unspecified,
            port: 1,
        };
        let mut ip_endpoint = endpoint(&[1, 2, 3, 4], 5);
        assert!(!socket_address_to_ip_endpoint(
            &Fake,
            &address,
            &mut ip_endpoint
        ));
        assert_eq!(ip_endpoint.port(), 5);
        assert_eq!(ip_endpoint.address().bytes().span(), &[1, 2, 3, 4]);
    }

    #[test]
    fn socket_address_to_endpoint_round_trip() {
        let address = FakeSocket {
            ip: FakeIp::V6([0xfe, 0x80, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2]),
            port: 443,
        };
        let mut ip_endpoint = IPEndPoint::default();
        assert!(socket_address_to_ip_endpoint(
            &Fake,
            &address,
            &mut ip_endpoint
        ));
        assert_eq!(ip_endpoint.port(), 443);
        let mut back = FakeSocket {
            ip: FakeIp::Unspecified,
            port: 0,
        };
        assert!(ip_endpoint_to_socket_address(
            &Fake,
            &ip_endpoint,
            &mut back
        ));
        assert_eq!(back, address);
    }
}
