// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/subsample_entry.h` and `subsample_entry.cc`.
//!
//! The C++ functions take `const uint8_t*` pointers into a buffer. Here the
//! pointers are positions (byte offsets) in that buffer, and the ranges are
//! `Ranges<usize>` of positions.

use media_base_s4::ranges::Ranges;

/// `media::SubsampleEntry`: a run of clear bytes followed by encrypted bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SubsampleEntry {
    pub clear_bytes: u32,
    pub cypher_bytes: u32,
}

impl SubsampleEntry {
    /// `SubsampleEntry(uint32_t clear_bytes, uint32_t cypher_bytes)`.
    pub fn new(clear_bytes: u32, cypher_bytes: u32) -> Self {
        Self {
            clear_bytes,
            cypher_bytes,
        }
    }
}

/// `VerifySubsamplesMatchSize`: whether the subsamples add up to `input_size`.
/// A sum that overflows `usize` does not match.
pub fn verify_subsamples_match_size(subsamples: &[SubsampleEntry], input_size: usize) -> bool {
    let mut total: Option<usize> = Some(0);
    for subsample in subsamples {
        // Add each entry separately, as the C++ does.
        total = total.and_then(|sum| sum.checked_add(subsample.clear_bytes as usize));
        total = total.and_then(|sum| sum.checked_add(subsample.cypher_bytes as usize));
    }
    total == Some(input_size)
}

/// `EncryptedRangesToSubsampleEntry`: the subsamples of a buffer from `start`
/// to `end` (positions), where `encrypted_ranges` are the encrypted parts.
/// Bytes between the ranges, and after the last one, are clear.
///
/// The C++ `DCHECK`s are not checked here. A range that starts before the
/// current position gives a wrapped clear size, as the C++ pointer difference
/// does when it is stored in a `uint32_t`.
pub fn encrypted_ranges_to_subsample_entry(
    start: usize,
    end: usize,
    encrypted_ranges: &Ranges<usize>,
) -> Vec<SubsampleEntry> {
    let mut subsamples = Vec::with_capacity(encrypted_ranges.size());
    let mut cur = start;
    for i in 0..encrypted_ranges.size() {
        let (Some(encrypted_start), Some(encrypted_end)) =
            (encrypted_ranges.start(i), encrypted_ranges.end(i))
        else {
            break;
        };
        // DCHECKs of the C++ code.
        debug_assert!(
            encrypted_start >= cur,
            "Encrypted range started before the current buffer pointer."
        );
        debug_assert!(
            encrypted_end <= end,
            "Encrypted range is outside the buffer range."
        );
        let clear_bytes = encrypted_start.wrapping_sub(cur) as u32;
        let cypher_bytes = encrypted_end.wrapping_sub(encrypted_start) as u32;
        subsamples.push(SubsampleEntry::new(clear_bytes, cypher_bytes));
        cur = encrypted_end;
    }
    // Data after the last encrypted range is in the clear.
    if cur < end {
        subsamples.push(SubsampleEntry::new((end - cur) as u32, 0));
    }
    subsamples
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAX: u32 = u32::MAX;

    #[test]
    fn no_entries() {
        assert!(verify_subsamples_match_size(&[], 0));
        assert!(!verify_subsamples_match_size(&[], 100));
    }

    #[test]
    fn one_entry() {
        assert!(verify_subsamples_match_size(
            &[SubsampleEntry::new(0, 50)],
            50
        ));
        assert!(verify_subsamples_match_size(
            &[SubsampleEntry::new(100, 0)],
            100
        ));
        assert!(verify_subsamples_match_size(
            &[SubsampleEntry::new(150, 200)],
            350
        ));
    }

    #[test]
    fn multiple_entries() {
        let entries = [
            SubsampleEntry::new(0, 50),
            SubsampleEntry::new(100, 0),
            SubsampleEntry::new(150, 200),
        ];
        assert!(verify_subsamples_match_size(&entries, 500));
    }

    #[test]
    fn no_overflow() {
        let max = MAX as usize;
        assert!(verify_subsamples_match_size(
            &[SubsampleEntry::new(MAX, 0)],
            max
        ));
        assert!(verify_subsamples_match_size(
            &[SubsampleEntry::new(0, MAX)],
            max
        ));
    }

    #[test]
    fn sum_that_overflows_usize_does_not_match() {
        let entries = [SubsampleEntry::new(MAX, MAX), SubsampleEntry::new(MAX, MAX)];
        assert!(!verify_subsamples_match_size(&entries, usize::MAX));
    }

    #[test]
    fn encrypted_ranges_with_clear_tail() {
        let mut ranges = Ranges::default();
        ranges.add(10, 20);
        ranges.add(30, 35);
        let entries = encrypted_ranges_to_subsample_entry(0, 50, &ranges);
        assert_eq!(
            entries,
            vec![
                SubsampleEntry::new(10, 10),
                SubsampleEntry::new(10, 5),
                SubsampleEntry::new(15, 0),
            ]
        );
    }

    #[test]
    fn encrypted_ranges_without_tail() {
        let mut ranges = Ranges::default();
        ranges.add(0, 8);
        let entries = encrypted_ranges_to_subsample_entry(0, 8, &ranges);
        assert_eq!(entries, vec![SubsampleEntry::new(0, 8)]);
    }

    #[test]
    fn no_encrypted_ranges_is_all_clear() {
        let ranges: Ranges<usize> = Ranges::default();
        let entries = encrypted_ranges_to_subsample_entry(4, 12, &ranges);
        assert_eq!(entries, vec![SubsampleEntry::new(8, 0)]);
    }
}
