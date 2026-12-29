// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `base/metrics/metrics_hashes.h`: the hashes of metric and field trial names.
//!
//! C++ takes MD5 and SHA-1 from BoringSSL. The two are written out here, only for
//! these names. They are not for anything that needs a secure hash.

/// The 64-byte blocks of `data` with the padding of MD5 and SHA-1. `length` turns
/// the number of bits into the last eight bytes.
fn padded(data: &[u8], length: fn(u64) -> [u8; 8]) -> Vec<u8> {
    let mut out = data.to_vec();
    out.push(0x80);
    while out.len() % 64 != 56 {
        out.push(0);
    }
    out.extend(length((data.len() as u64).wrapping_mul(8)));
    out
}

/// The words of one block.
fn words(block: &[u8], word: fn([u8; 4]) -> u32) -> impl Iterator<Item = u32> + '_ {
    block
        .chunks_exact(4)
        .filter_map(move |bytes| bytes.try_into().ok().map(word))
}

fn md5(data: &[u8]) -> [u8; 16] {
    const SHIFTS: [[u32; 4]; 4] = [
        [7, 12, 17, 22],
        [5, 9, 14, 20],
        [4, 11, 16, 23],
        [6, 10, 15, 21],
    ];
    let mut state = [0x6745_2301_u32, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476];
    for block in padded(data, u64::to_le_bytes).chunks_exact(64) {
        let message: Vec<u32> = words(block, u32::from_le_bytes).collect();
        let [mut a, mut b, mut c, mut d] = state;
        for i in 0..64_usize {
            let (mix, index) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            // The constant is floor(2^32 * abs(sin(i + 1))).
            let constant = (((i + 1) as f64).sin().abs() * 4_294_967_296.0) as u32;
            let sum = a
                .wrapping_add(mix)
                .wrapping_add(constant)
                .wrapping_add(message.get(index).copied().unwrap_or(0));
            let shift = SHIFTS
                .get(i / 16)
                .and_then(|row| row.get(i % 4))
                .copied()
                .unwrap_or(0);
            (a, d, c, b) = (d, c, b, b.wrapping_add(sum.rotate_left(shift)));
        }
        for (value, add) in state.iter_mut().zip([a, b, c, d]) {
            *value = value.wrapping_add(add);
        }
    }
    let mut out = [0; 16];
    for (bytes, value) in out.chunks_exact_mut(4).zip(state) {
        bytes.copy_from_slice(&value.to_le_bytes());
    }
    out
}

fn sha1(data: &[u8]) -> [u8; 20] {
    let mut state = [
        0x6745_2301_u32,
        0xefcd_ab89,
        0x98ba_dcfe,
        0x1032_5476,
        0xc3d2_e1f0,
    ];
    for block in padded(data, u64::to_be_bytes).chunks_exact(64) {
        let mut schedule: Vec<u32> = words(block, u32::from_be_bytes).collect();
        while schedule.len() < 80 {
            let back = |n: usize| {
                let at = schedule.len().checked_sub(n);
                at.and_then(|at| schedule.get(at)).copied().unwrap_or(0)
            };
            let next = (back(3) ^ back(8) ^ back(14) ^ back(16)).rotate_left(1);
            schedule.push(next);
        }
        let [mut a, mut b, mut c, mut d, mut e] = state;
        for (i, word) in schedule.iter().enumerate() {
            let (mix, constant) = match i / 20 {
                0 => ((b & c) | (!b & d), 0x5a82_7999),
                1 => (b ^ c ^ d, 0x6ed9_eba1),
                2 => ((b & c) | (b & d) | (c & d), 0x8f1b_bcdc),
                _ => (b ^ c ^ d, 0xca62_c1d6_u32),
            };
            let sum = a
                .rotate_left(5)
                .wrapping_add(mix)
                .wrapping_add(e)
                .wrapping_add(constant)
                .wrapping_add(*word);
            (e, d, c, b, a) = (d, c, b.rotate_left(30), a, sum);
        }
        for (value, add) in state.iter_mut().zip([a, b, c, d, e]) {
            *value = value.wrapping_add(add);
        }
    }
    let mut out = [0; 20];
    for (bytes, value) in out.chunks_exact_mut(4).zip(state) {
        bytes.copy_from_slice(&value.to_be_bytes());
    }
    out
}

/// `base::HashMetricName`: the first eight bytes of the MD5 of the name.
pub fn hash_metric_name(name: &str) -> u64 {
    let [a, b, c, d, e, f, g, h, ..] = md5(name.as_bytes());
    u64::from_be_bytes([a, b, c, d, e, f, g, h])
}

/// `base::HashMetricNameAs32Bits`: the first four bytes of the MD5 of the name.
pub fn hash_metric_name_as_32_bits(name: &str) -> u32 {
    let [a, b, c, d, ..] = md5(name.as_bytes());
    u32::from_be_bytes([a, b, c, d])
}

/// `base::ParseMetricHashTo32Bits`: the 32-bit hash that belongs to a 64-bit one.
pub fn parse_metric_hash_to_32_bits(hash: u64) -> u32 {
    (hash >> 32) as u32
}

/// `base::HashFieldTrialName`: the first four bytes of the SHA-1 of the name.
pub fn hash_field_trial_name(name: &str) -> u32 {
    let [a, b, c, d, ..] = sha1(name.as_bytes());
    u32::from_le_bytes([a, b, c, d])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `MetricsHashesTest.HashMetricName`.
    #[test]
    fn metric_names() {
        assert_eq!(0x0557_fa92_3dce_e4d0, hash_metric_name("Back"));
        assert_eq!(0x290e_b683_f965_72f1, hash_metric_name("NewTab"));
        assert_eq!(0x67d2_f674_0a8e_aebf, hash_metric_name("Forward"));
    }

    /// `MetricsHashesTest.HashMetricNameAs32Bits` and `ParseMetricHashTo32Bits`.
    #[test]
    fn metric_names_as_32_bits() {
        for (name, hash) in [
            ("Back", 0x0557_fa92),
            ("NewTab", 0x290e_b683),
            ("Forward", 0x67d2_f674),
        ] {
            assert_eq!(hash, hash_metric_name_as_32_bits(name));
            assert_eq!(hash, parse_metric_hash_to_32_bits(hash_metric_name(name)));
        }
    }

    /// `MetricsHashesTest.HashFieldTrialName`.
    #[test]
    fn field_trial_names() {
        assert_eq!(0xb736_2bb5, hash_field_trial_name("Back"));
        assert_eq!(0x3f66_c0bc, hash_field_trial_name("NewTab"));
        assert_eq!(0x2672_4eba, hash_field_trial_name("Forward"));
    }

    /// Texts of one, one and two blocks, with the known hashes of their digits.
    #[test]
    fn padding_at_the_block_limits() {
        let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert_eq!("d41d8cd98f00b204e9800998ecf8427e", hex(&md5(b"")));
        assert_eq!("da39a3ee5e6b4b0d3255bfef95601890afd80709", hex(&sha1(b"")));
        let digits = "1234567890".repeat(8);
        assert_eq!(
            "57edf4a22be3c955ac49da2e2107b67a",
            hex(&md5(digits.as_bytes()))
        );
        assert_eq!(
            "50abf5706a150990a08b2c5ea40fa0e585554732",
            hex(&sha1(digits.as_bytes()))
        );
    }
}
