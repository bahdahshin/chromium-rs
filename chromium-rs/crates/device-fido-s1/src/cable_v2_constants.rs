// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/cable/v2_constants.h`: the sizes, message types and
//! events of caBLEv2 (hybrid transport).
//!
//! C++ `size_t` constants are `usize`, and `unsigned` ones are `u32`. The C++
//! namespace `cablev2::tunnelserver` is the module [`tunnelserver`].

/// `device::cablev2::tunnelserver`.
pub mod tunnelserver {
    /// `KnownDomainID`: a `base::StrongAlias` of `uint16_t`. The values 0 to
    /// 255 are assigned and the values from 256 are hashed.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub struct KnownDomainId(u16);

    impl KnownDomainId {
        /// Wraps a raw value, as the `StrongAlias` constructor does.
        pub const fn new(value: u16) -> Self {
            Self(value)
        }

        /// `StrongAlias::value()`.
        pub const fn value(self) -> u16 {
            self.0
        }
    }
}

use tunnelserver::KnownDomainId;

/// `kAdvertSize`: a 16-byte UUID and a 4-byte UUID.
pub const ADVERT_SIZE: usize = 16 + 4;
/// `kNonceSize`: the nonce in the BLE advert.
pub const NONCE_SIZE: usize = 10;
/// `kClientNonceSize`: the client nonce for a pairing-based handshake.
pub const CLIENT_NONCE_SIZE: usize = 16;
/// `kRoutingIdSize`: the routing information in the BLE advert.
pub const ROUTING_ID_SIZE: usize = 3;
/// `kTunnelIdSize`: the opaque tunnel ID.
pub const TUNNEL_ID_SIZE: usize = 16;
/// `kEIDKeySize`: a 256-bit AES key and a 256-bit HMAC key.
pub const EID_KEY_SIZE: usize = 32 + 32;
/// `kPSKSize`: the Noise pre-shared key.
pub const PSK_SIZE: usize = 32;
/// `kRootSecretSize`: the main key of authenticators.
pub const ROOT_SECRET_SIZE: usize = 32;
/// `kQRSecretSize`: the 128-bit secret in the QR code.
pub const QR_SECRET_SIZE: usize = 16;
/// `kQRSeedSize`: the 256-bit seed of the P-256 private key.
pub const QR_SEED_SIZE: usize = 32;
/// `kQRKeySize`: the seed and the secret.
pub const QR_KEY_SIZE: usize = QR_SEED_SIZE + QR_SECRET_SIZE;
/// `kCompressedPublicKeySize`: a compressed X9.62 public key, one type byte
/// and a 256-bit field element.
pub const COMPRESSED_PUBLIC_KEY_SIZE: usize = 1 + (256 / 8);
/// `kPairingIDSize`: the pairing ID shared after scanning a QR code.
pub const PAIRING_ID_SIZE: usize = 8;
/// `kTunnelServer`: the hardcoded tunnel server that phones use.
pub const TUNNEL_SERVER: KnownDomainId = KnownDomainId::new(0);
/// `kPostHandshakeMsgPaddingGranularity`.
pub const POST_HANDSHAKE_MSG_PADDING_GRANULARITY: usize = 512;
/// `kMaxSyncInfoDaysForConsumer`: the oldest sync info that desktops accept.
pub const MAX_SYNC_INFO_DAYS_FOR_CONSUMER: u32 = 31;
/// `kMaxSyncInfoDaysForProducer`: the oldest sync info that phones accept.
pub const MAX_SYNC_INFO_DAYS_FOR_PRODUCER: u32 = MAX_SYNC_INFO_DAYS_FOR_CONSUMER + 7;

// The producer limit is larger, as the C++ comment requires.
const _: () = assert!(MAX_SYNC_INFO_DAYS_FOR_CONSUMER < MAX_SYNC_INFO_DAYS_FOR_PRODUCER);

/// `MessageType`: the types of caBLEv2 messages on the wire.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum MessageType {
    Shutdown = 0,
    Ctap = 1,
    Update = 2,
    Json = 3,
}

impl MessageType {
    /// `kMaxValue`. Equal to `Json`.
    pub const MAX_VALUE: Self = Self::Json;
}

/// `Event`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Event {
    /// The phone has connected to the tunnel server and started BLE advertising.
    PhoneConnected,
    /// A matching BLE advert has been received, and a device discovered.
    BleAdvertReceived,
    /// The device is ready to receive a CTAP-level message.
    Ready,
}

/// `PayloadType`: the application-level payloads over a hybrid connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PayloadType {
    Ctap,
    Json,
}

/// `Feature`: the features that a hybrid device can support.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Feature {
    Ctap,
    /// Digital identity requests, such as mobile driver's licenses. The name
    /// keeps the spelling of the C++ `kDigitialIdentities`.
    DigitialIdentities,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_match_the_documented_sums() {
        assert_eq!(ADVERT_SIZE, 20);
        assert_eq!(EID_KEY_SIZE, 64);
        assert_eq!(QR_KEY_SIZE, 48);
        assert_eq!(COMPRESSED_PUBLIC_KEY_SIZE, 33);
    }

    #[test]
    fn sync_info_producer_limit_is_seven_days_more() {
        assert_eq!(MAX_SYNC_INFO_DAYS_FOR_PRODUCER, 38);
    }

    #[test]
    fn message_type_wire_values() {
        assert_eq!(MessageType::Shutdown as u8, 0);
        assert_eq!(MessageType::Json as u8, 3);
        assert_eq!(MessageType::MAX_VALUE, MessageType::Json);
    }

    #[test]
    fn tunnel_server_is_domain_zero() {
        assert_eq!(TUNNEL_SERVER.value(), 0);
        assert_eq!(TUNNEL_SERVER, KnownDomainId::new(0));
    }
}
