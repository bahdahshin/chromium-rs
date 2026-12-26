// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/diff_serv_code_point.h`.
//!
//! The C++ enums have aliases (`DSCP_DEFAULT` is `DSCP_CS0`), which a Rust enum
//! cannot have, so the code points are `i32` constants. `-1` means "no change".

/// A differentiated services code point, the top six bits of the TOS byte.
pub type DiffServCodePoint = i32;

/// An explicit congestion notification code point, the low two bits of the TOS
/// byte.
pub type EcnCodePoint = i32;

pub const DSCP_NO_CHANGE: DiffServCodePoint = -1;
pub const DSCP_FIRST: DiffServCodePoint = DSCP_NO_CHANGE;
pub const DSCP_DEFAULT: DiffServCodePoint = 0;
pub const DSCP_CS0: DiffServCodePoint = 0;
pub const DSCP_CS1: DiffServCodePoint = 8;
pub const DSCP_AF11: DiffServCodePoint = 10;
pub const DSCP_AF12: DiffServCodePoint = 12;
pub const DSCP_AF13: DiffServCodePoint = 14;
pub const DSCP_CS2: DiffServCodePoint = 16;
pub const DSCP_AF21: DiffServCodePoint = 18;
pub const DSCP_AF22: DiffServCodePoint = 20;
pub const DSCP_AF23: DiffServCodePoint = 22;
pub const DSCP_CS3: DiffServCodePoint = 24;
pub const DSCP_AF31: DiffServCodePoint = 26;
pub const DSCP_AF32: DiffServCodePoint = 28;
pub const DSCP_AF33: DiffServCodePoint = 30;
pub const DSCP_CS4: DiffServCodePoint = 32;
pub const DSCP_AF41: DiffServCodePoint = 34;
pub const DSCP_AF42: DiffServCodePoint = 36;
pub const DSCP_AF43: DiffServCodePoint = 38;
pub const DSCP_CS5: DiffServCodePoint = 40;
pub const DSCP_EF: DiffServCodePoint = 46;
pub const DSCP_CS6: DiffServCodePoint = 48;
pub const DSCP_CS7: DiffServCodePoint = 56;
pub const DSCP_LAST: DiffServCodePoint = DSCP_CS7;

pub const ECN_NO_CHANGE: EcnCodePoint = -1;
pub const ECN_FIRST: EcnCodePoint = ECN_NO_CHANGE;
pub const ECN_DEFAULT: EcnCodePoint = 0;
pub const ECN_NOT_ECT: EcnCodePoint = 0;
pub const ECN_ECT1: EcnCodePoint = 1;
pub const ECN_ECT0: EcnCodePoint = 2;
pub const ECN_CE: EcnCodePoint = 3;
pub const ECN_LAST: EcnCodePoint = ECN_CE;

/// The DSCP and ECN parts of a TOS byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DscpAndEcn {
    pub dscp: DiffServCodePoint,
    pub ecn: EcnCodePoint,
}

/// Splits a TOS byte into its DSCP and ECN parts.
pub fn tos_to_dscp_and_ecn(tos: u8) -> DscpAndEcn {
    // Bitmasks to find the DSCP and ECN pieces of the TOS byte.
    const ECN_MASK: u8 = 0b11;
    const DSCP_MASK: u8 = !ECN_MASK;
    DscpAndEcn {
        dscp: i32::from((tos & DSCP_MASK) >> 2),
        ecn: i32::from(tos & ECN_MASK),
    }
}

/// Combines a DSCP and an ECN code point into a TOS byte. The C++ checks that
/// neither is "no change" and crashes otherwise. This returns `None` instead.
/// The result is truncated to eight bits, as the C++ `static_cast` does.
pub fn dscp_and_ecn_to_tos(dscp: DiffServCodePoint, ecn: EcnCodePoint) -> Option<u8> {
    if dscp == DSCP_NO_CHANGE || ecn == ECN_NO_CHANGE {
        return None;
    }
    Some(((dscp << 2) | ecn) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tos_round_trip() {
        let parts = tos_to_dscp_and_ecn(0b1011_1010);
        assert_eq!(
            parts,
            DscpAndEcn {
                dscp: DSCP_EF,
                ecn: ECN_ECT0
            }
        );
        assert_eq!(
            dscp_and_ecn_to_tos(parts.dscp, parts.ecn),
            Some(0b1011_1010)
        );
    }

    #[test]
    fn no_change_is_rejected() {
        assert_eq!(dscp_and_ecn_to_tos(DSCP_NO_CHANGE, ECN_NOT_ECT), None);
        assert_eq!(dscp_and_ecn_to_tos(DSCP_CS1, ECN_NO_CHANGE), None);
    }
}
