// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/stream_transport/internal/probe_payload.{h,cc}`.
//!
//! Generates and checks the synthetic payloads of the transport probe. The
//! errors are `base::expected<..., std::string>` in C++, so they are `String`
//! here.

use crate::transport_messages::{ProbeRequest, ProbeRequestResponseSpec, ProbeResponse};

/// `kMaxProbePayloadBytes`.
pub const MAX_PROBE_PAYLOAD_BYTES: i32 = 10_000_000;
/// `kMaxProbeResponses`.
pub const MAX_PROBE_RESPONSES: i32 = 16;
/// `kMaxTotalProbeResponseBytes`.
pub const MAX_TOTAL_PROBE_RESPONSE_BYTES: i64 = 20_000_000;
/// `kMaxProbeDelayMs`.
pub const MAX_PROBE_DELAY_MS: i32 = 30_000;
/// `kMaxProbeIdBytes`.
pub const MAX_PROBE_ID_BYTES: usize = 256;
/// `kMaxSanitizedProbeIdChars`.
pub const MAX_SANITIZED_PROBE_ID_CHARS: usize = 32;
/// `kMinProbeEntropyChars`.
pub const MIN_PROBE_ENTROPY_CHARS: usize = 8;
/// `kProbeBase32Alphabet`.
pub const PROBE_BASE32_ALPHABET: &str = "23456789ABCDEFGHJKLMNPQRSTUVWXYZ";

/// `ProbeResponseSpecInput`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProbeResponseSpecInput {
    /// `payload_size_bytes`.
    pub payload_size_bytes: i32,
    /// `delay_ms`.
    pub delay_ms: i32,
}

const FNV1A_OFFSET_BASIS: u64 = 14695981039346656037;
const FNV1A_PRIME: u64 = 1099511628211;
const GOLDEN_RATIO64: u64 = 0x9E37_79B9_7F4A_7C15;
const SPLIT_MIX64_MULTIPLIER1: u64 = 0xBF58_476D_1CE4_E5B9;
const SPLIT_MIX64_MULTIPLIER2: u64 = 0x94D0_49BB_1331_11EB;
const SPLIT_MIX64_SHIFT1: u32 = 30;
const SPLIT_MIX64_SHIFT2: u32 = 27;
const SPLIT_MIX64_SHIFT3: u32 = 31;
const BASE32_BITS_PER_SYMBOL: u32 = 5;
const BASE32_SYMBOL_MASK: u64 = 0x1F;
const BASE32_SYMBOLS_PER_WORD: usize = 64 / 5;
const REQUEST_STREAM_DISCRIMINATOR: u64 = u64::MAX;

/// `ValidateMaxCount`.
fn validate_max_count(actual: u64, maximum: u64, label: &str) -> Result<(), String> {
    if actual > maximum {
        return Err(format!("{label} ({actual}) exceeds maximum ({maximum})."));
    }
    Ok(())
}

/// `ValidateInclusiveBounds`.
fn validate_inclusive_bounds(
    value: i64,
    minimum: i64,
    maximum: i64,
    label: &str,
) -> Result<(), String> {
    if value < minimum || value > maximum {
        return Err(format!(
            "{label} ({value}) must be in [{minimum}, {maximum}]."
        ));
    }
    Ok(())
}

/// `ValidateResponseSpecFieldBounds`.
fn validate_response_spec_field_bounds(
    index: usize,
    field_name: &str,
    value: i64,
    minimum: i64,
    maximum: i64,
) -> Result<(), String> {
    if value < minimum || value > maximum {
        return validate_inclusive_bounds(
            value,
            minimum,
            maximum,
            &format!("ProbeRequest response_specs[{index}] {field_name}"),
        );
    }
    Ok(())
}

/// `SanitizeProbeId`: the first 32 bytes, with every byte outside the
/// printable ASCII range, and every colon, replaced by `_`.
fn sanitize_probe_id(probe_id: &str) -> String {
    let bytes = probe_id.as_bytes();
    let clamped = bytes.get(..MAX_SANITIZED_PROBE_ID_CHARS).unwrap_or(bytes);
    clamped
        .iter()
        .map(|&byte| {
            if (0x21..=0x7E).contains(&byte) && byte != b':' {
                char::from(byte)
            } else {
                '_'
            }
        })
        .collect()
}

/// `ComputeProbeSeed`: FNV-1a over the probe id, mixed with the discriminator.
fn compute_probe_seed(probe_id: &str, stream_discriminator: u64) -> u64 {
    let mut hash = FNV1A_OFFSET_BASIS;
    for &byte in probe_id.as_bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV1A_PRIME);
    }
    let mixed = stream_discriminator
        .wrapping_add(GOLDEN_RATIO64)
        .wrapping_add(hash << 6)
        .wrapping_add(hash >> 2);
    hash ^= mixed;
    hash
}

/// `NextSplitMix64`.
fn next_split_mix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(GOLDEN_RATIO64);
    let mut mixed = *state;
    mixed = (mixed ^ (mixed >> SPLIT_MIX64_SHIFT1)).wrapping_mul(SPLIT_MIX64_MULTIPLIER1);
    mixed = (mixed ^ (mixed >> SPLIT_MIX64_SHIFT2)).wrapping_mul(SPLIT_MIX64_MULTIPLIER2);
    mixed ^ (mixed >> SPLIT_MIX64_SHIFT3)
}

/// `AppendBase32Stream`: appends `byte_count` symbols of the Base32 alphabet.
fn append_base32_stream(seed: u64, byte_count: usize, output: &mut String) {
    let alphabet = PROBE_BASE32_ALPHABET.as_bytes();
    let mut prng_state = seed;
    let mut remaining_bytes = byte_count;
    while remaining_bytes > 0 {
        let mut word = next_split_mix64(&mut prng_state);
        let chunk_length = remaining_bytes.min(BASE32_SYMBOLS_PER_WORD);
        for _ in 0..chunk_length {
            let index = (word & BASE32_SYMBOL_MASK) as usize;
            // The mask keeps the index below the 32 symbols of the alphabet.
            if let Some(&symbol) = alphabet.get(index) {
                output.push(char::from(symbol));
            }
            word >>= BASE32_BITS_PER_SYMBOL;
        }
        remaining_bytes -= chunk_length;
    }
}

/// `BuildDeterministicPayload`.
///
/// # Panics
///
/// Panics if `payload_size_bytes` is not positive, as `CHECK_GT` does.
fn build_deterministic_payload(
    probe_id: &str,
    stream_discriminator: u64,
    prefix: &str,
    payload_size_bytes: i32,
) -> String {
    assert!(payload_size_bytes > 0);
    let target_length = payload_size_bytes as usize;
    let mut payload = String::with_capacity(target_length);
    let seed = compute_probe_seed(probe_id, stream_discriminator);
    if target_length >= prefix.len() + MIN_PROBE_ENTROPY_CHARS {
        payload.push_str(prefix);
        append_base32_stream(seed, target_length - prefix.len(), &mut payload);
    } else {
        append_base32_stream(seed, target_length, &mut payload);
    }
    payload
}

/// `ValidateProbeRequest`.
pub fn validate_probe_request(request: &ProbeRequest) -> Result<(), String> {
    validate_max_count(
        request.probe_id().len() as u64,
        MAX_PROBE_ID_BYTES as u64,
        "ProbeRequest probe_id length",
    )?;
    validate_max_count(
        request.payload().len() as u64,
        MAX_PROBE_PAYLOAD_BYTES as u64,
        "ProbeRequest payload size",
    )?;
    validate_max_count(
        request.response_specs_size() as u64,
        MAX_PROBE_RESPONSES as u64,
        "ProbeRequest response_specs count",
    )?;

    let mut total_response_bytes: i64 = 0;
    for index in 0..request.response_specs_size() {
        let Some(spec) = request.response_specs(index) else {
            continue;
        };
        validate_response_spec_field_bounds(
            index,
            "payload_size_bytes",
            i64::from(spec.payload_size_bytes()),
            0,
            i64::from(MAX_PROBE_PAYLOAD_BYTES),
        )?;
        validate_response_spec_field_bounds(
            index,
            "delay_ms",
            i64::from(spec.delay_ms()),
            0,
            i64::from(MAX_PROBE_DELAY_MS),
        )?;
        total_response_bytes =
            total_response_bytes.wrapping_add(i64::from(spec.payload_size_bytes()));
        validate_max_count(
            total_response_bytes as u64,
            MAX_TOTAL_PROBE_RESPONSE_BYTES as u64,
            "ProbeRequest total requested response bytes",
        )?;
    }
    Ok(())
}

/// `GenerateProbeRequestPayload`.
pub fn generate_probe_request_payload(
    probe_id: &str,
    payload_size_bytes: i32,
) -> Result<String, String> {
    validate_max_count(
        probe_id.len() as u64,
        MAX_PROBE_ID_BYTES as u64,
        "ProbeRequest probe_id length",
    )?;
    validate_inclusive_bounds(
        i64::from(payload_size_bytes),
        0,
        i64::from(MAX_PROBE_PAYLOAD_BYTES),
        "ProbeRequest payload_size_bytes",
    )?;
    if payload_size_bytes == 0 {
        return Ok(String::new());
    }
    let prefix = format!(
        "PROBE:{}:req:{}:",
        sanitize_probe_id(probe_id),
        payload_size_bytes
    );
    Ok(build_deterministic_payload(
        probe_id,
        REQUEST_STREAM_DISCRIMINATOR,
        &prefix,
        payload_size_bytes,
    ))
}

/// `GenerateProbeResponsePayload`.
pub fn generate_probe_response_payload(
    probe_id: &str,
    response_index: i32,
    total_responses: i32,
    payload_size_bytes: i32,
) -> Result<String, String> {
    validate_max_count(
        probe_id.len() as u64,
        MAX_PROBE_ID_BYTES as u64,
        "ProbeResponse probe_id length",
    )?;
    validate_inclusive_bounds(
        i64::from(total_responses),
        1,
        i64::from(MAX_PROBE_RESPONSES),
        "ProbeResponse total_responses",
    )?;
    validate_inclusive_bounds(
        i64::from(response_index),
        0,
        i64::from(total_responses) - 1,
        "ProbeResponse response_index",
    )?;
    validate_inclusive_bounds(
        i64::from(payload_size_bytes),
        0,
        i64::from(MAX_PROBE_PAYLOAD_BYTES),
        "ProbeResponse payload_size_bytes",
    )?;
    if payload_size_bytes == 0 {
        return Ok(String::new());
    }
    let prefix = format!(
        "PROBE:{}:{}/{}:{}:",
        sanitize_probe_id(probe_id),
        response_index,
        total_responses,
        payload_size_bytes
    );
    Ok(build_deterministic_payload(
        probe_id,
        response_index as u64,
        &prefix,
        payload_size_bytes,
    ))
}

/// `BuildProbeRequest`: the request with its payload and response specs. The
/// request is validated before it is returned.
pub fn build_probe_request(
    probe_id: &str,
    request_payload_size_bytes: i32,
    response_specs: &[ProbeResponseSpecInput],
) -> Result<ProbeRequest, String> {
    let payload = generate_probe_request_payload(probe_id, request_payload_size_bytes)?;
    let mut request = ProbeRequest::default();
    request.set_probe_id(probe_id);
    request.set_payload(&payload);
    for spec_input in response_specs {
        let spec: &mut ProbeRequestResponseSpec = request.add_response_specs();
        spec.set_payload_size_bytes(spec_input.payload_size_bytes);
        spec.set_delay_ms(spec_input.delay_ms);
    }
    validate_probe_request(&request)?;
    Ok(request)
}

/// `VerifyProbeRequestPayload`: whether `actual_payload` is the payload that
/// `probe_id` and `expected_payload_size_bytes` generate.
pub fn verify_probe_request_payload(
    probe_id: &str,
    expected_payload_size_bytes: i32,
    actual_payload: &str,
) -> bool {
    if expected_payload_size_bytes < 0
        || actual_payload.len() != expected_payload_size_bytes as usize
    {
        return false;
    }
    match generate_probe_request_payload(probe_id, expected_payload_size_bytes) {
        Ok(expected_payload) => expected_payload == actual_payload,
        Err(_) => false,
    }
}

/// `VerifyProbeResponsePayload`: whether `response` is the response that
/// `request` asks for.
pub fn verify_probe_response_payload(request: &ProbeRequest, response: &ProbeResponse) -> bool {
    if response.probe_id() != request.probe_id() {
        return false;
    }
    let total_responses = request.response_specs_size() as i32;
    if total_responses <= 0 || response.total_responses() != total_responses {
        return false;
    }
    let index = response.response_index();
    if index < 0 || index >= total_responses {
        return false;
    }
    let Some(spec) = request.response_specs(index as usize) else {
        return false;
    };
    let expected_size = spec.payload_size_bytes();
    if expected_size < 0 || response.payload().len() != expected_size as usize {
        return false;
    }
    match generate_probe_response_payload(request.probe_id(), index, total_responses, expected_size)
    {
        Ok(expected_payload) => expected_payload == response.payload(),
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `UsesOnlyUnambiguousBase32Alphabet`.
    fn uses_only_unambiguous_base32_alphabet(characters: &str) -> bool {
        characters
            .chars()
            .all(|character| PROBE_BASE32_ALPHABET.contains(character))
    }

    #[test]
    fn zero_byte_request_and_response_payloads_are_empty() {
        assert_eq!(generate_probe_request_payload("p-42", 0).as_deref(), Ok(""));
        assert_eq!(
            generate_probe_response_payload("p-42", 0, 2, 0).as_deref(),
            Ok("")
        );
    }

    #[test]
    fn omits_prefix_when_payload_cannot_fit_header_plus_eight_chars() {
        // For probe_id "p-42", index 0/2, size 25:
        // Prefix "PROBE:p-42:0/2:25:" is 18 bytes; 18 + 8 = 26 > 25, so the prefix
        // must be omitted in favor of pure Base32 characters.
        let tiny_one_byte = generate_probe_response_payload("p-42", 0, 2, 1);
        let Ok(tiny_one_byte) = tiny_one_byte else {
            panic!("valid payload");
        };
        assert_eq!(tiny_one_byte.len(), 1);
        assert!(uses_only_unambiguous_base32_alphabet(&tiny_one_byte));

        let just_below_threshold = generate_probe_response_payload("p-42", 0, 2, 25);
        let Ok(just_below_threshold) = just_below_threshold else {
            panic!("valid payload");
        };
        assert_eq!(just_below_threshold.len(), 25);
        assert!(!just_below_threshold.starts_with("PROBE:"));
        assert!(uses_only_unambiguous_base32_alphabet(&just_below_threshold));
    }

    #[test]
    fn prepends_self_describing_prefix_at_exact_fit_boundary() {
        // At size 26, prefix "PROBE:p-42:0/2:26:" is 18 bytes and 18 + 8 == 26.
        let at_threshold = generate_probe_response_payload("p-42", 0, 2, 26);
        let Ok(at_threshold) = at_threshold else {
            panic!("valid payload");
        };
        assert_eq!(at_threshold.len(), 26);
        assert!(at_threshold.starts_with("PROBE:p-42:0/2:26:"));
        assert!(uses_only_unambiguous_base32_alphabet(
            &at_threshold["PROBE:p-42:0/2:26:".len()..]
        ));

        let request_below = generate_probe_request_payload("p-42", 25);
        let Ok(request_below) = request_below else {
            panic!("valid payload");
        };
        assert_eq!(request_below.len(), 25);
        assert!(!request_below.starts_with("PROBE:"));

        let request_at_threshold = generate_probe_request_payload("p-42", 26);
        let Ok(request_at_threshold) = request_at_threshold else {
            panic!("valid payload");
        };
        assert_eq!(request_at_threshold.len(), 26);
        assert!(request_at_threshold.starts_with("PROBE:p-42:req:26:"));
    }

    #[test]
    fn sanitizes_colons_spaces_and_long_ids_in_prefix_only() {
        let raw_id_a = "id:with spaces/and\tcontrol\nchars_plus_extra_tail_beyond_32_bytes_A";
        let raw_id_b = "id:with spaces/and\tcontrol\nchars_plus_extra_tail_beyond_32_bytes_B";
        let payload_a = generate_probe_response_payload(raw_id_a, 0, 1, 96);
        let payload_b = generate_probe_response_payload(raw_id_b, 0, 1, 96);
        let (Ok(payload_a), Ok(payload_b)) = (payload_a, payload_b) else {
            panic!("valid payloads");
        };
        let expected_prefix = "PROBE:id_with_spaces/and_control_chars:0/1:96:";
        assert!(payload_a.starts_with(expected_prefix));
        assert!(payload_b.starts_with(expected_prefix));
        assert_ne!(payload_a, payload_b);
    }

    #[test]
    fn matches_cross_repository_golden_vectors() {
        // Pinned identically in the server-side transport's `probe_payload_test.cc`
        // so both endpoints never drift in seed derivation or Base32 framing.
        assert_eq!(
            generate_probe_request_payload("p-42", 64).as_deref(),
            Ok("PROBE:p-42:req:64:83BKGWJRGRX6QEMKCLRHR6DBJ4A743T9EMJXGSVZVAGEED")
        );
        assert_eq!(
            generate_probe_response_payload("p-42", 0, 2, 64).as_deref(),
            Ok("PROBE:p-42:0/2:64:FMLGM6T5AZEDFDKRNX5VV7TB4BTSSHZ36VZUJPYMPAU8S9")
        );
        assert_eq!(
            generate_probe_response_payload("p-42", 1, 2, 64).as_deref(),
            Ok("PROBE:p-42:1/2:64:UFC3AHSHL4PY8E6B39RNQP9MGW53SK83HL9LDF96TZWRMM")
        );
        assert_eq!(
            generate_probe_response_payload("p-42", 0, 2, 16).as_deref(),
            Ok("FMLGM6T5AZEDFDKR")
        );
    }

    #[test]
    fn generates_exact_ten_megabyte_payload_within_cap() {
        let max_payload =
            generate_probe_response_payload("load-test", 0, 1, MAX_PROBE_PAYLOAD_BYTES);
        let Ok(max_payload) = max_payload else {
            panic!("valid payload");
        };
        assert_eq!(max_payload.len(), MAX_PROBE_PAYLOAD_BYTES as usize);
        assert!(max_payload.starts_with("PROBE:load-test:0/1:10000000:"));
    }

    #[test]
    fn build_and_verify_round_trip_succeeds_and_detects_corruption() {
        let specs = [
            ProbeResponseSpecInput {
                payload_size_bytes: 0,
                delay_ms: 0,
            },
            ProbeResponseSpecInput {
                payload_size_bytes: 4096,
                delay_ms: 25,
            },
        ];
        let request = build_probe_request("probe-rtt-1", 128, &specs);
        let Ok(request) = request else {
            panic!("valid request");
        };
        assert!(verify_probe_request_payload(
            "probe-rtt-1",
            128,
            request.payload()
        ));
        assert!(!verify_probe_request_payload(
            "wrong-id",
            128,
            request.payload()
        ));
        assert!(!verify_probe_request_payload(
            "probe-rtt-1",
            -1,
            request.payload()
        ));
        assert!(!verify_probe_request_payload(
            "probe-rtt-1",
            64,
            request.payload()
        ));

        let mut response_0 = ProbeResponse::default();
        response_0.set_probe_id("probe-rtt-1");
        response_0.set_response_index(0);
        response_0.set_total_responses(2);
        response_0.set_payload("");
        assert!(verify_probe_response_payload(&request, &response_0));

        let payload_1 = generate_probe_response_payload("probe-rtt-1", 1, 2, 4096);
        let Ok(payload_1) = payload_1 else {
            panic!("valid payload");
        };
        let mut response_1 = ProbeResponse::default();
        response_1.set_probe_id("probe-rtt-1");
        response_1.set_response_index(1);
        response_1.set_total_responses(2);
        response_1.set_payload(&payload_1);
        assert!(verify_probe_response_payload(&request, &response_1));

        let mut corrupted = payload_1.clone();
        let last = if corrupted.ends_with('Z') { '2' } else { 'Z' };
        corrupted.pop();
        corrupted.push(last);
        response_1.set_payload(&corrupted);
        assert!(!verify_probe_response_payload(&request, &response_1));
        response_1.set_payload(&payload_1);

        let mut wrong_id = response_1.clone();
        wrong_id.set_probe_id("other-id");
        assert!(!verify_probe_response_payload(&request, &wrong_id));

        let mut wrong_total = response_1.clone();
        wrong_total.set_total_responses(3);
        assert!(!verify_probe_response_payload(&request, &wrong_total));

        let mut negative_index = response_1.clone();
        negative_index.set_response_index(-1);
        assert!(!verify_probe_response_payload(&request, &negative_index));

        let mut out_of_range = response_1.clone();
        out_of_range.set_response_index(2);
        assert!(!verify_probe_response_payload(&request, &out_of_range));

        let mut truncated = response_1.clone();
        truncated.mutable_payload().pop();
        assert!(!verify_probe_response_payload(&request, &truncated));
    }

    #[test]
    fn generate_probe_payload_rejects_out_of_bounds_inputs() {
        let oversized_id = "a".repeat(MAX_PROBE_ID_BYTES + 1);
        assert!(generate_probe_request_payload(&oversized_id, 16).is_err());
        assert!(build_probe_request("neg-req", -1, &[]).is_err());
        assert!(generate_probe_request_payload("over-req", MAX_PROBE_PAYLOAD_BYTES + 1).is_err());
        assert!(generate_probe_response_payload(&oversized_id, 0, 1, 16).is_err());
        assert!(generate_probe_response_payload("p-42", 0, 0, 16).is_err());
        assert!(generate_probe_response_payload("p-42", 0, MAX_PROBE_RESPONSES + 1, 16).is_err());
        assert!(generate_probe_response_payload("p-42", -1, 2, 16).is_err());
        assert!(generate_probe_response_payload("p-42", 2, 2, 16).is_err());
        assert!(generate_probe_response_payload("p-42", 0, 1, -1).is_err());
        assert!(
            generate_probe_response_payload("p-42", 0, 1, MAX_PROBE_PAYLOAD_BYTES + 1).is_err()
        );
    }

    #[test]
    fn validate_probe_request_enforces_all_safety_bounds() {
        let empty_valid = ProbeRequest::default();
        assert!(validate_probe_request(&empty_valid).is_ok());

        let mut oversized_id = ProbeRequest::default();
        oversized_id.set_probe_id(&"a".repeat(MAX_PROBE_ID_BYTES + 1));
        assert!(validate_probe_request(&oversized_id).is_err());

        let mut oversized_payload = ProbeRequest::default();
        oversized_payload.set_payload(&"A".repeat(MAX_PROBE_PAYLOAD_BYTES as usize + 1));
        assert!(validate_probe_request(&oversized_payload).is_err());

        let neg_spec = [ProbeResponseSpecInput {
            payload_size_bytes: -1,
            ..Default::default()
        }];
        assert!(build_probe_request("neg", 0, &neg_spec).is_err());

        let over_spec = [ProbeResponseSpecInput {
            payload_size_bytes: MAX_PROBE_PAYLOAD_BYTES + 1,
            ..Default::default()
        }];
        assert!(build_probe_request("over", 0, &over_spec).is_err());

        let mut too_many_specs = ProbeRequest::default();
        for _ in 0..MAX_PROBE_RESPONSES + 1 {
            too_many_specs
                .add_response_specs()
                .set_payload_size_bytes(0);
        }
        assert!(validate_probe_request(&too_many_specs).is_err());

        let sum_ok_specs = [
            ProbeResponseSpecInput {
                payload_size_bytes: MAX_PROBE_PAYLOAD_BYTES,
                ..Default::default()
            },
            ProbeResponseSpecInput {
                payload_size_bytes: MAX_PROBE_PAYLOAD_BYTES,
                ..Default::default()
            },
        ];
        assert!(build_probe_request("sum-20mb-ok", 0, &sum_ok_specs).is_ok());

        let sum_over_specs = [
            ProbeResponseSpecInput {
                payload_size_bytes: MAX_PROBE_PAYLOAD_BYTES,
                ..Default::default()
            },
            ProbeResponseSpecInput {
                payload_size_bytes: MAX_PROBE_PAYLOAD_BYTES,
                ..Default::default()
            },
            ProbeResponseSpecInput {
                payload_size_bytes: 1,
                ..Default::default()
            },
        ];
        assert!(build_probe_request("sum-over-20mb", 0, &sum_over_specs).is_err());

        let neg_delay = [ProbeResponseSpecInput {
            delay_ms: -1,
            ..Default::default()
        }];
        assert!(build_probe_request("neg-delay", 0, &neg_delay).is_err());

        let over_delay = [ProbeResponseSpecInput {
            delay_ms: MAX_PROBE_DELAY_MS + 1,
            ..Default::default()
        }];
        assert!(build_probe_request("over-delay", 0, &over_delay).is_err());
    }
}
