// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/base32/base32.h` and `.cc`.
//!
//! The C++ file only wraps the encoder and decoder of `base32.rs`, which is
//! not in the source tree. This module ports the wrapper and takes the Rust
//! encoder and decoder as a [`Base32Rs`] implementation.

/// `base32::Base32EncodePolicy`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Base32EncodePolicy {
    /// `INCLUDE_PADDING`: the trailing padding is in the output, when needed.
    #[default]
    IncludePadding,
    /// `OMIT_PADDING`: no trailing padding.
    OmitPadding,
}

/// The `rust::base32_encode` and `rust::base32_decode` functions of
/// `base32.rs`.
pub trait Base32Rs {
    /// `rust::base32_encode`: appends the encoding of `input` to `out`.
    fn base32_encode(&self, input: &[u8], policy: RustEncodePolicy, out: &mut String);

    /// `rust::base32_decode`: appends the decoded bytes to `out`. Returns
    /// false when `input` is not valid base32.
    fn base32_decode(&self, input: &[u8], out: &mut Vec<u8>) -> bool;
}

/// `rust::Base32EncodePolicy`, the enum that the Rust side takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RustEncodePolicy {
    IncludePadding,
    OmitPadding,
}

/// `ToRustEncodePolicy()`.
fn to_rust_encode_policy(policy: Base32EncodePolicy) -> RustEncodePolicy {
    match policy {
        Base32EncodePolicy::IncludePadding => RustEncodePolicy::IncludePadding,
        Base32EncodePolicy::OmitPadding => RustEncodePolicy::OmitPadding,
    }
}

/// `base32::Base32Encode()`.
pub fn base32_encode<B: Base32Rs>(rs: &B, input: &[u8], policy: Base32EncodePolicy) -> String {
    let mut ret = String::new();
    rs.base32_encode(input, to_rust_encode_policy(policy), &mut ret);
    ret
}

/// `base32::Base32Decode()`. Returns no bytes when the input is not valid.
pub fn base32_decode<B: Base32Rs>(rs: &B, input: &[u8]) -> Vec<u8> {
    let mut ret = Vec::new();
    if !rs.base32_decode(input, &mut ret) {
        return Vec::new();
    }
    ret
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Records the calls and returns fixed results. It tests only the
    /// wrapper: the encoder itself is in `base32.rs`, which is not in the
    /// source tree.
    struct FakeRs {
        seen_policy: RefCell<Option<RustEncodePolicy>>,
        decode_ok: bool,
    }

    impl Base32Rs for FakeRs {
        fn base32_encode(&self, input: &[u8], policy: RustEncodePolicy, out: &mut String) {
            *self.seen_policy.borrow_mut() = Some(policy);
            out.push_str(&format!("len={}", input.len()));
        }

        fn base32_decode(&self, input: &[u8], out: &mut Vec<u8>) -> bool {
            out.extend_from_slice(input);
            self.decode_ok
        }
    }

    #[test]
    fn default_policy_includes_padding() {
        assert_eq!(
            Base32EncodePolicy::default(),
            Base32EncodePolicy::IncludePadding
        );
    }

    #[test]
    fn encode_maps_policy_to_rust_enum() {
        let rs = FakeRs {
            seen_policy: RefCell::new(None),
            decode_ok: true,
        };
        assert_eq!(
            base32_encode(&rs, &[1, 2], Base32EncodePolicy::IncludePadding),
            "len=2"
        );
        assert_eq!(
            *rs.seen_policy.borrow(),
            Some(RustEncodePolicy::IncludePadding)
        );
        base32_encode(&rs, &[], Base32EncodePolicy::OmitPadding);
        assert_eq!(
            *rs.seen_policy.borrow(),
            Some(RustEncodePolicy::OmitPadding)
        );
    }

    #[test]
    fn decode_returns_no_bytes_on_failure() {
        let ok = FakeRs {
            seen_policy: RefCell::new(None),
            decode_ok: true,
        };
        assert_eq!(base32_decode(&ok, b"abc"), b"abc".to_vec());
        let failed = FakeRs {
            seen_policy: RefCell::new(None),
            decode_ok: false,
        };
        assert!(base32_decode(&failed, b"abc").is_empty());
    }
}
