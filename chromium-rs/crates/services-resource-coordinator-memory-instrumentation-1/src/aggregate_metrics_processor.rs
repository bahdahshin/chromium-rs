// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Computes the resident native library code size from the per-process page
//! bitmaps. Port of `aggregate_metrics_processor.{h,cc}`.
//!
//! The C++ function also reads the Android code-ordering anchors, the page
//! size and a command line switch, and writes a trace event. Here those are
//! inputs, and the trace event and the file write are left to the caller. See
//! the crate documentation.

use std::collections::BTreeMap;
use std::num::NonZeroUsize;

use crate::graph::ProcessId;

/// `GlobalMemoryDump::AggregatedMetrics::kInvalid`. A value is invalid when it
/// is this, and when it could not be measured.
pub const INVALID: i32 = -1;

/// The command line switch that turns on the residency log in the C++ code.
/// The caller reads it, and passes a log callback only when it is set.
pub const LOG_NATIVE_LIBRARY_RESIDENCY_SWITCH: &str = "log-native-library-residency";

/// Receives the accessed page numbers when residency logging is on.
pub type ResidentPagesLog<'a> = &'a mut dyn FnMut(&[usize]);

/// The values of `mojom::AggregatedMetrics`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AggregatedMetrics {
    pub native_library_resident_kb: i32,
    pub native_library_resident_not_ordered_kb: i32,
}

/// Code-ordering anchors of the native library, from
/// `base::android::kStartOfText`, `kStartOfOrderedText` and
/// `kEndOfOrderedText`, and `IsOrderingSane()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CodeOrderingAnchors {
    pub start_of_text: usize,
    pub start_of_ordered_text: usize,
    pub end_of_ordered_text: usize,
    pub ordering_sane: bool,
}

/// Rounds `value` up to a multiple of `alignment`, as `base::bits::AlignUp`
/// does. The arithmetic wraps as the C++ unsigned arithmetic does.
fn align_up(value: usize, alignment: usize) -> usize {
    let mask = alignment.wrapping_sub(1);
    value.wrapping_add(mask) & !mask
}

/// Computes the native code resident size from the page bitmaps of all
/// processes.
///
/// `pid_to_bitmap` gives each process's `native_library_pages_bitmap`. `None`
/// models a null dump, and an empty bitmap also counts as missing. If either
/// is found, the result is the default metrics.
///
/// `code_ordering` is `None` when the build does not support code ordering.
/// The result is then the default metrics, and nothing is logged.
///
/// `log_sink` receives the accessed page numbers when residency logging is
/// on. The C++ code writes them to a file, one per line, which is left to the
/// caller.
pub fn compute_global_native_code_resident_memory_kb(
    pid_to_bitmap: &BTreeMap<ProcessId, Option<&[u8]>>,
    page_size: NonZeroUsize,
    code_ordering: Option<&CodeOrderingAnchors>,
    log_sink: Option<ResidentPagesLog<'_>>,
) -> AggregatedMetrics {
    let Some(ordering) = code_ordering else {
        return AggregatedMetrics::default();
    };

    // The bitmaps of all processes are OR-ed together. A missing or empty
    // bitmap makes the whole result invalid, and the result is returned early.
    let mut common_map: Vec<u8> = Vec::new();
    for bitmap in pid_to_bitmap.values() {
        let Some(bitmap) = *bitmap else {
            return AggregatedMetrics::default();
        };
        if bitmap.is_empty() {
            return AggregatedMetrics::default();
        }
        if common_map.len() < bitmap.len() {
            common_map.resize(bitmap.len(), 0);
        }
        for (dst, src) in common_map.iter_mut().zip(bitmap.iter()) {
            *dst |= *src;
        }
    }

    // A set bit i*8+j means page i*8+j was resident.
    let mut accessed_pages_set: Vec<usize> = Vec::with_capacity(10240);
    for (i, byte) in common_map.iter().enumerate() {
        for j in 0..8u8 {
            if byte & (1u8 << j) != 0 {
                accessed_pages_set.push(i.wrapping_mul(8).wrapping_add(usize::from(j)));
            }
        }
    }

    if let Some(log) = log_sink {
        log(&accessed_pages_set);
    }

    let page = page_size.get();
    let kb_per_page = page / 1024;

    let mut native_library_resident_not_ordered_kb = INVALID;
    let native_library_resident_kb = accessed_pages_set.len().wrapping_mul(kb_per_page) as i32;

    // Only IsOrderingSane() is needed for the not-ordered number. The
    // resident number needs only the anchors to be sane.
    if ordering.ordering_sane {
        // The start and end markers are not always on page boundaries. The
        // ordered section is [start, end) in page numbers relative to the
        // start of the text.
        let start_of_text_page_index = ordering.start_of_text / page;
        let start_of_ordered_section_page_offset =
            (ordering.start_of_ordered_text / page).wrapping_sub(start_of_text_page_index);
        let end_of_ordered_section_page_offset = (align_up(ordering.end_of_ordered_text, page)
            / page)
            .wrapping_sub(start_of_text_page_index);

        let resident_pages_outside_ordered_section = accessed_pages_set
            .iter()
            .filter(|&&page_number| {
                page_number < start_of_ordered_section_page_offset
                    || page_number >= end_of_ordered_section_page_offset
            })
            .count();

        native_library_resident_not_ordered_kb =
            resident_pages_outside_ordered_section.wrapping_mul(kb_per_page) as i32;
    }

    let mut metrics = AggregatedMetrics {
        native_library_resident_kb,
        native_library_resident_not_ordered_kb,
    };

    // Zero is not a valid value: at least the page with the code of this
    // function is resident.
    if native_library_resident_kb == 0 {
        metrics.native_library_resident_kb = INVALID;
    }

    metrics
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page_size() -> NonZeroUsize {
        NonZeroUsize::new(4096).expect("4096 is not zero")
    }

    fn sane(start: usize, ordered_start: usize, ordered_end: usize) -> CodeOrderingAnchors {
        CodeOrderingAnchors {
            start_of_text: start,
            start_of_ordered_text: ordered_start,
            end_of_ordered_text: ordered_end,
            ordering_sane: true,
        }
    }

    #[test]
    fn unsupported_build_returns_default_without_logging() {
        let bitmap: &[u8] = &[0xff];
        let input = BTreeMap::from([(1, Some(bitmap))]);
        let mut logged = false;
        let mut log = |_: &[usize]| logged = true;

        let metrics = compute_global_native_code_resident_memory_kb(
            &input,
            page_size(),
            None,
            Some(&mut log),
        );

        assert_eq!(metrics, AggregatedMetrics::default());
        assert!(!logged);
    }

    #[test]
    fn null_dump_returns_default() {
        let bitmap: &[u8] = &[0xff];
        let input = BTreeMap::from([(1, Some(bitmap)), (2, None)]);
        let anchors = sane(0, 0, 8192);

        let metrics = compute_global_native_code_resident_memory_kb(
            &input,
            page_size(),
            Some(&anchors),
            None,
        );

        assert_eq!(metrics, AggregatedMetrics::default());
    }

    #[test]
    fn empty_bitmap_returns_default() {
        let empty: &[u8] = &[];
        let input = BTreeMap::from([(1, Some(empty))]);
        let anchors = sane(0, 0, 8192);

        let metrics = compute_global_native_code_resident_memory_kb(
            &input,
            page_size(),
            Some(&anchors),
            None,
        );

        assert_eq!(metrics, AggregatedMetrics::default());
    }

    #[test]
    fn bitmaps_are_or_ed_and_outside_pages_counted() {
        // Pages 0, 2 and 15 are resident in the OR of the two bitmaps.
        let first: &[u8] = &[0b0000_0101, 0b1000_0000];
        let second: &[u8] = &[0b0000_0001];
        let input = BTreeMap::from([(1, Some(first)), (2, Some(second))]);
        // The ordered section is pages [0, 2).
        let anchors = sane(0, 0, 8192);

        let metrics = compute_global_native_code_resident_memory_kb(
            &input,
            page_size(),
            Some(&anchors),
            None,
        );

        // Three pages of 4 KB are resident. Pages 2 and 15 are outside the
        // ordered section.
        assert_eq!(metrics.native_library_resident_kb, 12);
        assert_eq!(metrics.native_library_resident_not_ordered_kb, 8);
    }

    #[test]
    fn unsane_ordering_leaves_not_ordered_invalid() {
        let bitmap: &[u8] = &[0b0000_0101, 0b1000_0000];
        let input = BTreeMap::from([(1, Some(bitmap))]);
        let anchors = CodeOrderingAnchors {
            ordering_sane: false,
            ..sane(0, 0, 8192)
        };

        let metrics = compute_global_native_code_resident_memory_kb(
            &input,
            page_size(),
            Some(&anchors),
            None,
        );

        assert_eq!(metrics.native_library_resident_kb, 12);
        assert_eq!(metrics.native_library_resident_not_ordered_kb, INVALID);
    }

    #[test]
    fn zero_resident_pages_is_invalid() {
        let bitmap: &[u8] = &[0];
        let input = BTreeMap::from([(1, Some(bitmap))]);
        let anchors = sane(0, 0, 8192);

        let metrics = compute_global_native_code_resident_memory_kb(
            &input,
            page_size(),
            Some(&anchors),
            None,
        );

        // No page is resident, so the resident number is invalid. No page is
        // outside the ordered section either, so that number is 0.
        assert_eq!(metrics.native_library_resident_kb, INVALID);
        assert_eq!(metrics.native_library_resident_not_ordered_kb, 0);
    }

    #[test]
    fn ordered_section_with_non_zero_start() {
        // The text starts at page 2. The ordered section starts at page 3 and
        // ends at 17288 bytes, which aligns up to page 5. Relative to the
        // text start, that is the page range [1, 3).
        let bitmap: &[u8] = &[0b1111_1111];
        let input = BTreeMap::from([(1, Some(bitmap))]);
        let anchors = sane(8192, 12288, 12288 + 5000);

        let metrics = compute_global_native_code_resident_memory_kb(
            &input,
            page_size(),
            Some(&anchors),
            None,
        );

        // Pages 0 to 7 are resident, which is 8 * 4 KB. The section is
        // [1, 3) in page numbers relative to the text, so pages 0, 3, 4, 5,
        // 6 and 7 are outside it.
        assert_eq!(metrics.native_library_resident_kb, 32);
        assert_eq!(metrics.native_library_resident_not_ordered_kb, 24);
    }

    #[test]
    fn log_sink_receives_accessed_pages() {
        let bitmap: &[u8] = &[0b0000_0101, 0b1000_0000];
        let input = BTreeMap::from([(1, Some(bitmap))]);
        let anchors = sane(0, 0, 8192);
        let mut logged: Vec<usize> = Vec::new();
        let mut log = |pages: &[usize]| logged.extend_from_slice(pages);

        compute_global_native_code_resident_memory_kb(
            &input,
            page_size(),
            Some(&anchors),
            Some(&mut log),
        );

        assert_eq!(logged, vec![0, 2, 15]);
    }
}
