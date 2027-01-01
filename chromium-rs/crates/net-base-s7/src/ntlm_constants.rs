// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/ntlm/ntlm_constants.{h,cc}`: the constants, flags and AV pairs
//! of NTLM messages, from [MS-NLMP].
//!
//! The C++ flag enums are `enum class` with `operator|` and `operator&`. They
//! are newtypes here, with the same bit values, because a flag set is a union
//! of bits.

use std::ops::{BitAnd, BitOr};

/// A security buffer is a structure within an NTLM message that indicates the
/// offset from the beginning of the message and the length of a payload that
/// occurs later in the message. Within the raw message there is also an
/// additional field, however the field is always written with the same value
/// as length, and readers must always ignore it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SecurityBuffer {
    pub offset: u32,
    pub length: u16,
}

impl SecurityBuffer {
    pub fn new(offset: u32, length: u16) -> Self {
        Self { offset, length }
    }
}

impl Default for SecurityBuffer {
    fn default() -> Self {
        Self::new(0, 0)
    }
}

/// `NtlmFeatures`: which features of NTLM are used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NtlmFeatures {
    /// Whether to use NTLMv2.
    pub enable_ntlmv2: bool,
    /// Enables Message Integrity Check (MIC). This flag is ignored if
    /// `enable_ntlmv2` is false.
    pub enable_mic: bool,
    /// Enables Extended Protection for Authentication (EPA). This flag is
    /// ignored if `enable_ntlmv2` is false.
    pub enable_epa: bool,
}

impl NtlmFeatures {
    /// `NtlmFeatures(bool enable_NTLMv2)`: MIC and EPA are on by default.
    pub fn new(enable_ntlmv2: bool) -> Self {
        Self {
            enable_ntlmv2,
            enable_mic: true,
            enable_epa: true,
        }
    }
}

/// There are 3 types of messages in NTLM. The message type is a field in every
/// NTLM message header. See [MS-NLMP] Section 2.2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum MessageType {
    Negotiate = 0x01,
    Challenge = 0x02,
    Authenticate = 0x03,
}

/// Defined in [MS-NLMP] Section 2.2.2.5. Only the used subset is defined.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NegotiateFlags(pub u32);

impl NegotiateFlags {
    pub const NONE: Self = Self(0);
    pub const UNICODE: Self = Self(0x01);
    pub const OEM: Self = Self(0x02);
    pub const REQUEST_TARGET: Self = Self(0x04);
    pub const NTLM: Self = Self(0x200);
    pub const ALWAYS_SIGN: Self = Self(0x8000);
    pub const EXTENDED_SESSION_SECURITY: Self = Self(0x80000);
    pub const TARGET_INFO: Self = Self(0x800000);
}

impl BitOr for NegotiateFlags {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl BitAnd for NegotiateFlags {
    type Output = Self;

    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

/// Identifies the payload type in an AV Pair. See [MS-NLMP] 2.2.2.1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u16)]
pub enum TargetInfoAvId {
    #[default]
    Eol = 0x0000,
    ServerName = 0x0001,
    DomainName = 0x0002,
    Flags = 0x0006,
    Timestamp = 0x0007,
    TargetName = 0x0009,
    ChannelBindings = 0x000A,
}

/// Flags used in a `TargetInfoAvId::Flags` AV Pair. See [MS-NLMP] 2.2.2.1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TargetInfoAvFlags(pub u32);

impl TargetInfoAvFlags {
    pub const NONE: Self = Self(0);
    pub const MIC_PRESENT: Self = Self(0x0000_0002);
}

impl BitOr for TargetInfoAvFlags {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl BitAnd for TargetInfoAvFlags {
    type Output = Self;

    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

/// An AV Pair is a structure that appears inside the target info field. It
/// consists of an `avid` to identify the data type and an `avlen` specifying
/// the size of the payload. Following that is `avlen` bytes of inline payload.
/// AV Pairs are concatenated together and a special terminator with `avid`
/// equal to `Eol` and `avlen` equal to zero signals that no further pairs
/// follow. See [MS-NLMP] 2.2.2.1.
///
/// AV Pairs from the Challenge message are read from the challenge message and
/// a potentially modified version is written into the authenticate message. In
/// some cases the existing AV Pair is modified, eg. flags. In some cases new AV
/// Pairs are add, eg. channel bindings and spn.
///
/// For simplicity of processing two special fields `flags`, and `timestamp`
/// are populated during the initial parsing phase for AVIDs `Flags` and
/// `Timestamp` respectively. This avoids subsequent code having to manipulate
/// the payload value through the buffer directly. For all other AvPairs the
/// value of these 2 fields is undefined and the payload is in the `buffer`
/// field. For these fields the payload is copied verbatim and it's content is
/// not read or validated in any way.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AvPair {
    pub buffer: Vec<u8>,
    pub timestamp: u64,
    pub flags: TargetInfoAvFlags,
    pub avid: TargetInfoAvId,
    pub avlen: u16,
}

impl AvPair {
    /// `AvPair(avid, avlen)`: a pair with an empty buffer and the given length.
    pub fn new(avid: TargetInfoAvId, avlen: u16) -> Self {
        Self {
            avid,
            avlen,
            ..Self::default()
        }
    }

    /// `AvPair(avid, std::vector<uint8_t> buffer)`: `avlen` is the size of the
    /// buffer. A size above 65535 is cut to 16 bits, as the C++ assignment to
    /// `uint16_t` does.
    pub fn from_buffer(avid: TargetInfoAvId, buffer: Vec<u8>) -> Self {
        let avlen = buffer.len() as u16;
        Self {
            buffer,
            avid,
            avlen,
            ..Self::default()
        }
    }

    /// `AvPair(avid, std::array<uint8_t, N> buffer)`: `avlen` is `N`.
    pub fn from_array<const N: usize>(avid: TargetInfoAvId, buffer: [u8; N]) -> Self {
        Self {
            buffer: buffer.to_vec(),
            avid,
            avlen: N as u16,
            ..Self::default()
        }
    }
}

/// `kSignature`: the signature of an NTLM message. The C++ array is a string
/// literal, so it has the terminating NUL, and its size is 8.
pub const SIGNATURE: &[u8; 8] = b"NTLMSSP\0";
/// `kSignatureLen`.
pub const SIGNATURE_LEN: usize = SIGNATURE.len();
/// `kProofInputVersionV2`.
pub const PROOF_INPUT_VERSION_V2: u16 = 0x0101;
/// `kSecurityBufferLen`: a length of 2 bytes, a maximum length of 2 bytes, and
/// an offset of 4 bytes.
pub const SECURITY_BUFFER_LEN: usize = (2 * size_of::<u16>()) + size_of::<u32>();
/// `kNegotiateMessageLen`.
pub const NEGOTIATE_MESSAGE_LEN: usize = 32;
/// `kMinChallengeHeaderLen`.
pub const MIN_CHALLENGE_HEADER_LEN: usize = 32;
/// `kChallengeHeaderLen`.
pub const CHALLENGE_HEADER_LEN: usize = 48;
/// `kResponseLenV1`.
pub const RESPONSE_LEN_V1: usize = 24;
/// `kChallengeLen`.
pub const CHALLENGE_LEN: usize = 8;
/// `kVersionFieldLen`.
pub const VERSION_FIELD_LEN: usize = 8;
/// `kNtlmHashLen`.
pub const NTLM_HASH_LEN: usize = 16;
/// `kNtlmProofLenV2`.
pub const NTLM_PROOF_LEN_V2: usize = NTLM_HASH_LEN;
/// `kSessionKeyLenV2`.
pub const SESSION_KEY_LEN_V2: usize = NTLM_HASH_LEN;
/// `kMicLenV2`.
pub const MIC_LEN_V2: usize = NTLM_HASH_LEN;
/// `kChannelBindingsHashLen`.
pub const CHANNEL_BINDINGS_HASH_LEN: usize = NTLM_HASH_LEN;
/// `kEpaUnhashedStructHeaderLen`.
pub const EPA_UNHASHED_STRUCT_HEADER_LEN: usize = 20;
/// `kProofInputLenV2`.
pub const PROOF_INPUT_LEN_V2: usize = 28;
/// `kAvPairHeaderLen`: the AV id and the AV length, 2 bytes each.
pub const AV_PAIR_HEADER_LEN: usize = 2 * size_of::<u16>();
/// `kNtlmResponseHeaderLenV2`.
pub const NTLM_RESPONSE_HEADER_LEN_V2: usize = NTLM_PROOF_LEN_V2 + PROOF_INPUT_LEN_V2;
/// `kAuthenticateHeaderLenV1`.
pub const AUTHENTICATE_HEADER_LEN_V1: usize = 64;
/// `kMicOffsetV2`.
pub const MIC_OFFSET_V2: usize = 72;
/// `kAuthenticateHeaderLenV2`.
pub const AUTHENTICATE_HEADER_LEN_V2: usize = 88;

/// `kMaxFqdnLen`.
pub const MAX_FQDN_LEN: usize = 255;
/// `kMaxUsernameLen`.
pub const MAX_USERNAME_LEN: usize = 104;
/// `kMaxPasswordLen`.
pub const MAX_PASSWORD_LEN: usize = 256;

/// `kNegotiateMessageFlags`: the flags that a negotiate message sends.
pub const NEGOTIATE_MESSAGE_FLAGS: NegotiateFlags = NegotiateFlags(
    NegotiateFlags::UNICODE.0
        | NegotiateFlags::OEM.0
        | NegotiateFlags::REQUEST_TARGET.0
        | NegotiateFlags::NTLM.0
        | NegotiateFlags::ALWAYS_SIGN.0
        | NegotiateFlags::EXTENDED_SESSION_SECURITY.0,
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signature_has_the_terminating_nul() {
        assert_eq!(SIGNATURE_LEN, 8);
        assert_eq!(&SIGNATURE[..7], b"NTLMSSP");
        assert_eq!(SIGNATURE[7], 0);
    }

    #[test]
    fn lengths_of_headers() {
        assert_eq!(SECURITY_BUFFER_LEN, 8);
        assert_eq!(AV_PAIR_HEADER_LEN, 4);
        assert_eq!(NTLM_RESPONSE_HEADER_LEN_V2, 44);
    }

    #[test]
    fn negotiate_message_flags_are_the_union() {
        assert_eq!(NEGOTIATE_MESSAGE_FLAGS, NegotiateFlags(0x0008_8207));
        assert_eq!(
            NEGOTIATE_MESSAGE_FLAGS & NegotiateFlags::TARGET_INFO,
            NegotiateFlags::NONE
        );
        assert_eq!(
            NEGOTIATE_MESSAGE_FLAGS & NegotiateFlags::UNICODE,
            NegotiateFlags::UNICODE
        );
    }

    #[test]
    fn ntlm_features_default_to_mic_and_epa() {
        let features = NtlmFeatures::new(false);
        assert!(!features.enable_ntlmv2);
        assert!(features.enable_mic);
        assert!(features.enable_epa);
    }

    #[test]
    fn security_buffer_default_is_zero() {
        assert_eq!(SecurityBuffer::default(), SecurityBuffer::new(0, 0));
    }

    #[test]
    fn av_pair_lengths() {
        assert_eq!(AvPair::new(TargetInfoAvId::Flags, 4).avlen, 4);
        let pair = AvPair::from_buffer(TargetInfoAvId::DomainName, vec![1, 2, 3]);
        assert_eq!(pair.avlen, 3);
        assert_eq!(pair.buffer, vec![1, 2, 3]);
        let pair = AvPair::from_array(TargetInfoAvId::Timestamp, [0u8; 8]);
        assert_eq!(pair.avlen, 8);
        assert_eq!(pair.avid, TargetInfoAvId::Timestamp);
    }

    #[test]
    fn av_pair_default_is_eol() {
        let pair = AvPair::default();
        assert_eq!(pair.avid, TargetInfoAvId::Eol);
        assert_eq!(pair.avlen, 0);
        assert_eq!(pair.flags, TargetInfoAvFlags::NONE);
    }

    #[test]
    fn av_flags_combine() {
        let both = TargetInfoAvFlags::MIC_PRESENT | TargetInfoAvFlags::NONE;
        assert_eq!(
            both & TargetInfoAvFlags::MIC_PRESENT,
            TargetInfoAvFlags::MIC_PRESENT
        );
    }
}
