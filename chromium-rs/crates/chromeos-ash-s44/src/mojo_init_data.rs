// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/experiences/arc/session/mojo_init_data.{h,cc}`.
//!
//! The C++ `iovec` list becomes a list of byte vectors, one for each piece that
//! C++ sends. Nothing borrows from the object, so the result may outlive it.

use chromeos_ash_s36::arc_features::K_ARC_EXCHANGE_VERSION_ON_MOJO_HANDSHAKE;
use chromium_base::feature::FeatureList;
use chromium_base::strings::hex_encode;
use chromium_base::token::Token;
use third_party_api::crypto::SecureRandom;

/// `mojom::ArcBridgeHost::Uuid_`, from the `Uuid` attribute of
/// `chromeos/ash/experiences/arc/mojom/arc_bridge.mojom`. The generator splits
/// the 128-bit value into its first and last 64 bits.
pub const ARC_BRIDGE_HOST_UUID: Token = Token {
    high: 0x1defbc6a5e2446bd,
    low: 0x91173b2f106d7e7a,
};

/// `mojom::ArcBridgeHost::Version_`: the largest `MinVersion` of its methods.
pub const ARC_BRIDGE_HOST_VERSION: u32 = 70;

/// `mojom::PowerHost::Uuid_`, from `chromeos/ash/experiences/arc/mojom/power.mojom`.
pub const POWER_HOST_UUID: Token = Token {
    high: 0xdf491e4ab0354930,
    low: 0x83516db499ef9247,
};

/// `mojom::PowerHost::Version_`: the largest `MinVersion` of its methods.
pub const POWER_HOST_VERSION: u32 = 9;

/// `MojoInitData::InterfaceVersion`. Its C++ layout is 24 bytes: the token, the
/// version, and 4 bytes of padding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct InterfaceVersion {
    /// The UUID of the interface.
    pub uuid: Token,
    /// The version of the interface.
    pub version: u32,
}

impl InterfaceVersion {
    /// The bytes of the C++ struct in memory, in native byte order. The padding
    /// is written as zeros.
    fn to_bytes(self) -> [u8; 24] {
        let mut bytes = [0u8; 24];
        bytes[0..8].copy_from_slice(&self.uuid.high.to_ne_bytes());
        bytes[8..16].copy_from_slice(&self.uuid.low.to_ne_bytes());
        bytes[16..20].copy_from_slice(&self.version.to_ne_bytes());
        bytes
    }
}

/// `kInterfaceVersions`, sorted by `(uuid, version)`.
fn interface_versions() -> [InterfaceVersion; 2] {
    let mut data = [
        InterfaceVersion {
            uuid: ARC_BRIDGE_HOST_UUID,
            version: ARC_BRIDGE_HOST_VERSION,
        },
        InterfaceVersion {
            uuid: POWER_HOST_UUID,
            version: POWER_HOST_VERSION,
        },
    ];
    data.sort();
    data
}

/// `arc::MojoInitData`: the data that is sent to ARC during the bootstrap
/// connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MojoInitData {
    /// 0 or 1. When it is 1, the version of each interface is sent too.
    protocol_version: u8,
    /// Sent at the beginning of the communication and used as the name of the
    /// message pipe. It is 32 hex digits.
    token: String,
}

/// The length of the token, which ARC reads as a protocol version identifier.
const TOKEN_LENGTH: u8 = 32;

impl MojoInitData {
    /// `MojoInitData::MojoInitData()`. The protocol version is 1 if
    /// `kArcExchangeVersionOnMojoHandshake` is enabled in `features`. The
    /// token is 16 random bytes in hex, taken from `rng`.
    pub fn new(features: &FeatureList, rng: &dyn SecureRandom) -> Self {
        let protocol_version = if features.is_enabled(&K_ARC_EXCHANGE_VERSION_ON_MOJO_HANDSHAKE) {
            1
        } else {
            0
        };
        let mut random_bytes = [0u8; (TOKEN_LENGTH / 2) as usize];
        rng.fill(&mut random_bytes);
        Self {
            protocol_version,
            token: hex_encode(&random_bytes),
        }
    }

    /// `MojoInitData::token()`.
    pub fn token(&self) -> &str {
        &self.token
    }

    /// `MojoInitData::AsIOvecVector()`. Protocol version 0 sends the version,
    /// the token length and the token. Protocol version 1 also sends the number
    /// of interfaces and the sorted `(uuid, version)` of each of them.
    pub fn as_io_vec_vector(&self) -> Vec<Vec<u8>> {
        let mut pieces = vec![
            vec![self.protocol_version],
            vec![TOKEN_LENGTH],
            self.token.as_bytes().to_vec(),
        ];
        if self.protocol_version == 1 {
            let versions = interface_versions();
            let num_interfaces = versions.len() as u32;
            pieces.push(num_interfaces.to_ne_bytes().to_vec());
            pieces.push(versions.iter().flat_map(|v| v.to_bytes()).collect());
        }
        pieces
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A source of bytes that are not secret, for the tests.
    struct CountingRandom;

    impl SecureRandom for CountingRandom {
        fn fill(&self, out: &mut [u8]) {
            for (index, byte) in out.iter_mut().enumerate() {
                *byte = index as u8 + 1;
            }
        }
    }

    fn features_with(enabled: bool) -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&K_ARC_EXCHANGE_VERSION_ON_MOJO_HANDSHAKE, enabled);
        features
    }

    fn read_u32(bytes: &[u8]) -> u32 {
        let mut array = [0u8; 4];
        array.copy_from_slice(bytes);
        u32::from_ne_bytes(array)
    }

    #[test]
    fn uuids_match_the_mojom_attributes() {
        // The Uuid attributes of the two interfaces, in the mojom files.
        assert_eq!(
            format!(
                "{:016x}{:016x}",
                ARC_BRIDGE_HOST_UUID.high, ARC_BRIDGE_HOST_UUID.low
            ),
            "1defbc6a5e2446bd91173b2f106d7e7a"
        );
        assert_eq!(
            format!("{:016x}{:016x}", POWER_HOST_UUID.high, POWER_HOST_UUID.low),
            "df491e4ab035493083516db499ef9247"
        );
        assert_eq!(
            K_ARC_EXCHANGE_VERSION_ON_MOJO_HANDSHAKE.name,
            "ArcExchangeVersionOnMojoHandshake"
        );
    }

    #[test]
    fn as_iovec_vector_with_exchange_version_feature_disabled() {
        let features = features_with(false);
        let mojo_init_data = MojoInitData::new(&features, &CountingRandom);
        let iov = mojo_init_data.as_io_vec_vector();

        // The length of vector should be 3.
        assert_eq!(iov.len(), 3);

        // Check `protocol_version`.
        assert_eq!(iov[0].len(), 1);
        let protocol_version = iov[0][0];
        assert_eq!(protocol_version, 0);

        // Check `kTokenLength`.
        assert_eq!(iov[1].len(), 1);
        let token_length = iov[1][0];
        assert_eq!(token_length, 32);

        // Check `token_`.
        assert_eq!(iov[2].len(), usize::from(token_length));
    }

    #[test]
    fn as_iovec_vector_with_exchange_version_feature_enabled() {
        let features = features_with(true);
        let mojo_init_data = MojoInitData::new(&features, &CountingRandom);
        let iov = mojo_init_data.as_io_vec_vector();

        // The length of vector should be 5.
        assert_eq!(iov.len(), 5);

        // Check `protocol_version`.
        assert_eq!(iov[0].len(), 1);
        let protocol_version = iov[0][0];
        assert_eq!(protocol_version, 1);

        // Check `kTokenLength`.
        assert_eq!(iov[1].len(), 1);
        let token_length = iov[1][0];
        assert_eq!(token_length, 32);

        // Check `token_`.
        assert_eq!(iov[2].len(), usize::from(token_length));

        // Check `kNumInterfaces`.
        assert_eq!(iov[3].len(), 4);
        let num_interfaces = read_u32(&iov[3]);

        // Check the size of the array containing uuid and versions.
        assert_eq!(iov[4].len(), 24 * num_interfaces as usize);

        let mut arc_bridge_host_version = None;
        let mut previous: Option<Token> = None;
        for entry in iov[4].chunks_exact(24) {
            let uuid = Token {
                high: u64::from_ne_bytes(entry[0..8].try_into().unwrap_or_default()),
                low: u64::from_ne_bytes(entry[8..16].try_into().unwrap_or_default()),
            };
            let version = read_u32(&entry[16..20]);
            // Check if the uuids are sorted.
            if let Some(previous) = previous {
                assert!(previous < uuid);
            }
            previous = Some(uuid);
            if uuid == ARC_BRIDGE_HOST_UUID {
                arc_bridge_host_version = Some(version);
            }
        }

        // Check if `num_interfaces` includes the uuid and version of `ArcBridgeHost`.
        assert_eq!(arc_bridge_host_version, Some(ARC_BRIDGE_HOST_VERSION));
    }
}
