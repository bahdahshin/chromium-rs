// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/public/cose_algorithm_bitfield.h` and `.cc`: the COSE algorithms
//! as bits of an `int32_t`.

use device_fido_s1::fido_constants::CoseAlgorithmIdentifier;

/// `kCoseAlgorithmBitUnknown`: an algorithm that is not known.
pub const COSE_ALGORITHM_BIT_UNKNOWN: i32 = 1 << 0;
/// `kCoseAlgorithmBitEs256`.
pub const COSE_ALGORITHM_BIT_ES256: i32 = 1 << 1;
/// `kCoseAlgorithmBitEs384`.
pub const COSE_ALGORITHM_BIT_ES384: i32 = 1 << 2;
/// `kCoseAlgorithmBitEs512`.
pub const COSE_ALGORITHM_BIT_ES512: i32 = 1 << 3;
/// `kCoseAlgorithmBitRs256`.
pub const COSE_ALGORITHM_BIT_RS256: i32 = 1 << 4;
/// `kCoseAlgorithmBitEd25519`.
pub const COSE_ALGORITHM_BIT_ED25519: i32 = 1 << 5;
/// `kCoseAlgorithmBitMlDsa44`.
pub const COSE_ALGORITHM_BIT_ML_DSA44: i32 = 1 << 6;
/// `kCoseAlgorithmBitMlDsa65`.
pub const COSE_ALGORITHM_BIT_ML_DSA65: i32 = 1 << 7;
/// `kCoseAlgorithmBitMlDsa87`.
pub const COSE_ALGORITHM_BIT_ML_DSA87: i32 = 1 << 8;

/// The COSE identifiers as the integers that are compared with the input.
const ES256: i32 = CoseAlgorithmIdentifier::Es256 as i32;
const ES384: i32 = CoseAlgorithmIdentifier::Es384 as i32;
const ES512: i32 = CoseAlgorithmIdentifier::Es512 as i32;
const RS256: i32 = CoseAlgorithmIdentifier::Rs256 as i32;
const EDDSA: i32 = CoseAlgorithmIdentifier::EdDsa as i32;
const ML_DSA44: i32 = CoseAlgorithmIdentifier::MlDsa44 as i32;
const ML_DSA65: i32 = CoseAlgorithmIdentifier::MlDsa65 as i32;
const ML_DSA87: i32 = CoseAlgorithmIdentifier::MlDsa87 as i32;
const INVALID_FOR_TESTING: i32 = CoseAlgorithmIdentifier::InvalidForTesting as i32;

/// `CoseAlgorithmToBit`: the bit of one algorithm. An algorithm that is not
/// known gives `COSE_ALGORITHM_BIT_UNKNOWN`.
fn cose_algorithm_to_bit(algorithm: i32) -> i32 {
    match algorithm {
        ES256 => COSE_ALGORITHM_BIT_ES256,
        ES384 => COSE_ALGORITHM_BIT_ES384,
        ES512 => COSE_ALGORITHM_BIT_ES512,
        RS256 => COSE_ALGORITHM_BIT_RS256,
        EDDSA => COSE_ALGORITHM_BIT_ED25519,
        ML_DSA44 => COSE_ALGORITHM_BIT_ML_DSA44,
        ML_DSA65 => COSE_ALGORITHM_BIT_ML_DSA65,
        ML_DSA87 => COSE_ALGORITHM_BIT_ML_DSA87,
        INVALID_FOR_TESTING => COSE_ALGORITHM_BIT_UNKNOWN,
        _ => COSE_ALGORITHM_BIT_UNKNOWN,
    }
}

/// `device::CoseAlgorithmsToBitfield`: the bits of all `algorithms`, combined.
pub fn cose_algorithms_to_bitfield(algorithms: &[i32]) -> i32 {
    let mut bitfield = 0;
    for &algorithm in algorithms {
        bitfield |= cose_algorithm_to_bit(algorithm);
    }
    bitfield
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bitfield_encoding() {
        assert_eq!(cose_algorithms_to_bitfield(&[]), 0);
        let known = [ES256, ES256, ML_DSA65];
        assert_eq!(
            cose_algorithms_to_bitfield(&known),
            COSE_ALGORITHM_BIT_ES256 | COSE_ALGORITHM_BIT_ML_DSA65
        );
        assert_eq!(
            cose_algorithms_to_bitfield(&[99999]),
            COSE_ALGORITHM_BIT_UNKNOWN
        );
    }
}
