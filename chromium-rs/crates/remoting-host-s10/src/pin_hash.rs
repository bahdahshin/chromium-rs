// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/pin_hash.{h,cc}`: the shared secret hash of a host
//! PIN, in the form `plain:<base64 PIN>` or `hmac:<base64 hash>`.
//!
//! The C++ calls `protocol::GetSharedSecretHash`, which uses BoringSSL. Here
//! the HMAC is taken from `crypto_s1` through the `Primitives` trait, which the
//! caller supplies.

use chromium_base::strings::{base64_decode, base64_encode};
use crypto_s1::hmac::sign_sha256;
use crypto_s1::primitives::Primitives;

/// The hash of `remoting_protocol_s1::auth_util::get_shared_secret_hash`, for
/// inputs that are bytes. The C++ `std::string_view` arguments can hold any
/// bytes, and the decoded PIN of a `plain:` value is binary. The tag is the HMAC
/// key, and the shared secret is the message.
fn get_shared_secret_hash(
    primitives: &dyn Primitives,
    tag: &[u8],
    shared_secret: &[u8],
) -> Vec<u8> {
    sign_sha256(primitives, tag, shared_secret).to_vec()
}

/// Parses a shared secret hash. `value` is either `plain:<pin_in_base64>` or
/// `hmac:<pin_hmac_in_base64>`. In the first case the decoded PIN is hashed
/// with `host_id`, and the hash is written to `pin_hash_out`. Returns false if
/// `value` has an invalid format. `pin_hash_out` is cleared only when the
/// function name is unknown. It is left as it was when there is no ':' or when
/// the base64 text is invalid.
pub fn parse_pin_hash_from_config(
    primitives: &dyn Primitives,
    value: &[u8],
    host_id: &[u8],
    pin_hash_out: &mut Vec<u8>,
) -> bool {
    // SplitStringOnce: the text before the first ':' and the text after it.
    let Some(separator) = value.iter().position(|&byte| byte == b':') else {
        return false;
    };
    let function_name = &value[..separator];
    let encoded_pin_hash = &value[separator + 1..];

    // The base64 decoder works on text, so bytes that are not UTF-8 are not
    // valid base64, as in the C++ decoder.
    let Some(decoded) = std::str::from_utf8(encoded_pin_hash)
        .ok()
        .and_then(base64_decode)
    else {
        return false;
    };

    if function_name == b"plain" {
        *pin_hash_out = get_shared_secret_hash(primitives, host_id, &decoded);
        return true;
    } else if function_name == b"hmac" {
        *pin_hash_out = decoded;
        return true;
    }

    pin_hash_out.clear();
    false
}

/// Creates a Me2Me shared secret hash of `host_id` and `pin`, in the form
/// `hmac:<base64 hash>`.
pub fn make_host_pin_hash(primitives: &dyn Primitives, host_id: &[u8], pin: &[u8]) -> String {
    let hash = get_shared_secret_hash(primitives, host_id, pin);
    let hash_base64 = base64_encode(&hash);
    format!("hmac:{hash_base64}")
}

/// Parses `hash`, computes the hash of `host_id` and `pin` with the function
/// of `hash`, and returns whether the two hashes are equal.
///
/// # Panics
///
/// Panics if `hash` cannot be parsed. The C++ does `LOG(FATAL)` in that case.
pub fn verify_host_pin_hash(
    primitives: &dyn Primitives,
    hash: &[u8],
    host_id: &[u8],
    pin: &[u8],
) -> bool {
    let mut hash_parsed = Vec::new();
    if !parse_pin_hash_from_config(primitives, hash, host_id, &mut hash_parsed) {
        panic!("Failed to parse PIN hash.");
    }
    let hash_calculated = get_shared_secret_hash(primitives, host_id, pin);
    hash_calculated == hash_parsed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crypto_s1::reference::ReferencePrimitives;

    #[test]
    fn known_hash_value() {
        let hash = make_host_pin_hash(&ReferencePrimitives, b"Host ID", b"1234");
        assert_eq!(hash, "hmac:bk6RVRFLpLO89mr4QPHSg8CemUUtI90r2F0VfvTmWLI=");
    }

    #[test]
    fn verify_host_pin_hash_works() {
        let primitives = &ReferencePrimitives;
        let host_id1 = b"Host ID 1";
        let host_id2 = b"Host ID 2";
        let pin1 = b"1234";
        let pin2 = b"4321";
        assert!(verify_host_pin_hash(
            primitives,
            make_host_pin_hash(primitives, host_id1, pin1).as_bytes(),
            host_id1,
            pin1
        ));
        assert!(!verify_host_pin_hash(
            primitives,
            make_host_pin_hash(primitives, host_id1, pin1).as_bytes(),
            host_id2,
            pin1
        ));
        assert!(!verify_host_pin_hash(
            primitives,
            make_host_pin_hash(primitives, host_id1, pin1).as_bytes(),
            host_id1,
            pin2
        ));
    }

    #[test]
    fn parse_hmac_value_keeps_the_hash() {
        let mut out = Vec::new();
        assert!(parse_pin_hash_from_config(
            &ReferencePrimitives,
            b"hmac:bk6RVRFLpLO89mr4QPHSg8CemUUtI90r2F0VfvTmWLI=",
            b"Host ID",
            &mut out
        ));
        assert_eq!(
            base64_encode(&out),
            "bk6RVRFLpLO89mr4QPHSg8CemUUtI90r2F0VfvTmWLI="
        );
    }

    #[test]
    fn parse_plain_value_hashes_the_pin() {
        // "MTIzNA==" is the base64 of "1234". The hash is the same as the one
        // that `make_host_pin_hash` gives for the same host ID and PIN.
        let mut out = Vec::new();
        assert!(parse_pin_hash_from_config(
            &ReferencePrimitives,
            b"plain:MTIzNA==",
            b"Host ID",
            &mut out
        ));
        let expected = make_host_pin_hash(&ReferencePrimitives, b"Host ID", b"1234");
        assert_eq!(format!("hmac:{}", base64_encode(&out)), expected);
    }

    #[test]
    fn parse_rejects_invalid_values() {
        let primitives = &ReferencePrimitives;
        let mut out = vec![1, 2, 3];
        // No ':' at all.
        assert!(!parse_pin_hash_from_config(
            primitives,
            b"hmacMTIzNA==",
            b"Host ID",
            &mut out
        ));
        assert_eq!(out, [1, 2, 3]);
        // Invalid base64 leaves the output as it was.
        assert!(!parse_pin_hash_from_config(
            primitives,
            b"plain:!!!",
            b"Host ID",
            &mut out
        ));
        assert_eq!(out, [1, 2, 3]);
        // An unknown function clears the output.
        assert!(!parse_pin_hash_from_config(
            primitives,
            b"md5:MTIzNA==",
            b"Host ID",
            &mut out
        ));
        assert!(out.is_empty());
    }

    #[test]
    #[should_panic(expected = "Failed to parse PIN hash.")]
    fn verify_panics_on_invalid_hash() {
        verify_host_pin_hash(&ReferencePrimitives, b"garbage", b"Host ID", b"1234");
    }
}
