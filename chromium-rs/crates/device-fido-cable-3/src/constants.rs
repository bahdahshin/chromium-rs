// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Protocol constants and request types, from `device/fido/cable/v2_constants.h`
//! and the parts of `device/fido/public/fido_constants.h` that the slice uses.

use chromium_base::feature::Feature;

/// `kAdvertSize`: an encrypted EID as sent in a BLE advert.
pub const ADVERT_SIZE: usize = 16 + 4;
/// `kNonceSize`: the nonce that the authenticator puts in an EID.
pub const NONCE_SIZE: usize = 10;
/// `kClientNonceSize`.
pub const CLIENT_NONCE_SIZE: usize = 16;
/// `kRoutingIdSize`.
pub const ROUTING_ID_SIZE: usize = 3;
/// `kTunnelIdSize`.
pub const TUNNEL_ID_SIZE: usize = 16;
/// `kEIDKeySize`: an AES-256 key followed by an HMAC-SHA256 key.
pub const EID_KEY_SIZE: usize = 32 + 32;
/// `kPSKSize`.
pub const PSK_SIZE: usize = 32;
/// `kQRSecretSize`.
pub const QR_SECRET_SIZE: usize = 16;
/// `kQRSeedSize`: the seed of the P-256 key in a QR code.
pub const QR_SEED_SIZE: usize = 32;
/// `kQRKeySize`: the seed followed by the secret.
pub const QR_KEY_SIZE: usize = QR_SEED_SIZE + QR_SECRET_SIZE;
/// `kCompressedPublicKeySize`: a type byte and a 32-byte field element.
pub const COMPRESSED_PUBLIC_KEY_SIZE: usize = 1 + 256 / 8;
/// `kCableEphemeralIdSize` (`CableEidArray`): one AES block.
pub const CABLE_EID_SIZE: usize = 16;
/// `kPairingIDSize`.
pub const PAIRING_ID_SIZE: usize = 8;
/// `kPostHandshakeMsgPaddingGranularity`. Must be a power of two.
pub const POST_HANDSHAKE_MSG_PADDING_GRANULARITY: usize = 512;

/// `kP256X962Length` from `fido_constants.h`: a type byte, then x and y.
pub const P256_X962_LENGTH: usize = 1 + 32 + 32;

/// `kCableWebSocketProtocol`: the WebSocket subprotocol name.
pub const CABLE_WEBSOCKET_PROTOCOL: &str = "fido.cable";
/// `kCableRoutingIdHeader`: the response header that carries the routing ID.
pub const CABLE_ROUTING_ID_HEADER: &str = "X-caBLE-Routing-ID";
/// `kCableSignalConnectionHeader`: the response header that says the server
/// sends a connect signal.
pub const CABLE_SIGNAL_CONNECTION_HEADER: &str = "X-caBLE-Signal-Connection";

/// `base::Feature` `kDigitalCredentialsHybridLinking`. Disabled by default.
/// Chromium's `BASE_FEATURE` names the feature after the identifier without
/// the `k` prefix.
pub const DIGITAL_CREDENTIALS_HYBRID_LINKING: Feature = Feature {
    name: "DigitalCredentialsHybridLinking",
    enabled_by_default: false,
};

/// `FidoRequestType` from `fido_constants.h`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FidoRequestType {
    MakeCredential = 0,
    GetAssertion = 1,
}

/// `CredentialRequestType` from `v2_handshake.h`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CredentialRequestType {
    Presentation,
    Issuance,
}

/// `RequestType`: a `std::variant` of the two request kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestType {
    Fido(FidoRequestType),
    Credential(CredentialRequestType),
}
