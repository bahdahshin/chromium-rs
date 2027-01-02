// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/text_selection/selection_span_selector.{h,cc}`.
//!
//! The text is UTF-16, as `std::u16string_view` is in C++.

use chrome_browser_s18::text_selection_selection_classifier::{
    ClassifiedSelection, DetectedSpan, SelectionPayload,
};
use ui_gfx_s1::range::Range;

/// `kMaxBoundarySnapCodeUnits`: how far a candidate may extend past each edge
/// of the selection.
const MAX_BOUNDARY_SNAP_CODE_UNITS: usize = 2;

/// `kLabelPrefixes`: whole-word labels that may precede an entity.
const LABEL_PREFIXES: [&str; 7] = [
    "temp",
    "temperature",
    "weight",
    "addr",
    "address",
    "location",
    "time",
];

/// `kMaxLabelPrefixLen`: the length of the longest label prefix.
const MAX_LABEL_PREFIX_LEN: usize = {
    let mut max_len = 0;
    let mut i = 0;
    while i < LABEL_PREFIXES.len() {
        let len = LABEL_PREFIXES[i].len();
        if len > max_len {
            max_len = len;
        }
        i += 1;
    }
    max_len
};

/// `base::IsUnicodeWhitespace` for UTF-16: the ASCII whitespace of HTML5, and
/// the Unicode space characters of `whitespace_constants.h`.
fn is_unicode_whitespace(c: u16) -> bool {
    matches!(
        c,
        0x0009..=0x000D
            | 0x0020
            | 0x0085
            | 0x00A0
            | 0x1680
            | 0x2000..=0x200A
            | 0x2028
            | 0x2029
            | 0x202F
            | 0x205F
            | 0x3000
    )
}

/// `base::IsAsciiPunctuation`.
fn is_ascii_punctuation(c: u16) -> bool {
    c > 0x20 && c < 0x7F && !(c as u8).is_ascii_alphanumeric()
}

/// `IsIgnoredFillerChar`: whitespace, ASCII punctuation, and the dashes and
/// quotation marks that are ignored when counting highlighted characters.
fn is_ignored_filler_char(c: u16) -> bool {
    if is_unicode_whitespace(c) || is_ascii_punctuation(c) {
        return true;
    }
    matches!(
        c,
        0x2013  // En dash
            | 0x2014  // Em dash
            | 0x2018  // Left single quotation mark
            | 0x2019  // Right single quotation mark
            | 0x201C  // Left double quotation mark
            | 0x201D // Right double quotation mark
    )
}

/// `base::EqualsCaseInsensitiveASCII(u16string_view, string_view)`. Only ASCII
/// letters fold case, so a non-ASCII unit never matches.
fn equals_case_insensitive_ascii(word: &[u16], label: &str) -> bool {
    word.len() == label.len()
        && word
            .iter()
            .zip(label.bytes())
            .all(|(&unit, byte)| unit < 0x80 && (unit as u8).eq_ignore_ascii_case(&byte))
}

/// `IsLabelPrefix`.
fn is_label_prefix(word: &[u16]) -> bool {
    LABEL_PREFIXES
        .iter()
        .any(|label| equals_case_insensitive_ascii(word, label))
}

/// `CountExtraPrefixChars`: counts the non-filler units that are highlighted
/// before the entity, without a whole-word label prefix such as
/// "Temperature: ". Stops early once the count is over the budget.
fn count_extra_prefix_chars(
    surrounding_text: &[u16],
    sel_start: usize,
    ent_start: usize,
    max_extra_chars: usize,
) -> usize {
    if sel_start >= ent_start {
        return 0;
    }
    let Some(prefix) = surrounding_text.get(sel_start..ent_start) else {
        return 0;
    };
    let max_prefix_budget = max_extra_chars.saturating_add(MAX_LABEL_PREFIX_LEN);

    let mut total_chars: usize = 0;
    let mut last_word_start: usize = 0;
    let mut last_word_end: usize = 0;
    let mut i: usize = 0;
    while i < prefix.len() {
        while i < prefix.len() && is_ignored_filler_char(prefix[i]) {
            i += 1;
        }
        let word_start = i;
        while i < prefix.len() && !is_ignored_filler_char(prefix[i]) {
            i += 1;
            total_chars += 1;
            if total_chars > max_prefix_budget {
                return total_chars;
            }
        }
        if i > word_start {
            last_word_start = word_start;
            last_word_end = i;
        }
    }

    if last_word_end > last_word_start {
        let has_left_boundary = last_word_start > 0
            || sel_start == 0
            || surrounding_text
                .get(sel_start - 1)
                .is_some_and(|&unit| is_ignored_filler_char(unit));
        let has_right_boundary = last_word_end < prefix.len()
            || surrounding_text
                .get(ent_start)
                .is_some_and(|&unit| is_ignored_filler_char(unit));
        let Some(last_word) = prefix.get(last_word_start..last_word_end) else {
            return total_chars;
        };
        if has_left_boundary && has_right_boundary && is_label_prefix(last_word) {
            total_chars -= last_word.len();
        }
    }
    total_chars
}

/// `CountExtraSuffixChars`: counts the non-filler units that are highlighted
/// after the entity. Stops as soon as the count is over the budget.
fn count_extra_suffix_chars(
    surrounding_text: &[u16],
    ent_end: usize,
    sel_end: usize,
    max_extra_chars: usize,
) -> usize {
    if ent_end >= sel_end {
        return 0;
    }
    let Some(suffix) = surrounding_text.get(ent_end..sel_end) else {
        return 0;
    };
    let mut count: usize = 0;
    for &unit in suffix {
        if !is_ignored_filler_char(unit) {
            count += 1;
            if count > max_extra_chars {
                return count;
            }
        }
    }
    count
}

/// `IsPayloadLess`: a deterministic order of payloads. Payloads of different
/// alternatives are ordered by alternative, as `std::variant::index()` is.
fn is_payload_less(lhs: &SelectionPayload, rhs: &SelectionPayload) -> bool {
    match (lhs, rhs) {
        (SelectionPayload::ForeignTimezone(a), SelectionPayload::ForeignTimezone(b)) => {
            (a.utc_time, a.local_day_offset) < (b.utc_time, b.local_day_offset)
        }
        (SelectionPayload::MeasurementUnit(a), SelectionPayload::MeasurementUnit(b)) => {
            a.converted_display_text < b.converted_display_text
        }
        (SelectionPayload::StreetAddress(a), SelectionPayload::StreetAddress(b)) => {
            a.normalized_address < b.normalized_address
        }
        _ => payload_index(lhs) < payload_index(rhs),
    }
}

/// `std::variant::index()` of a payload.
fn payload_index(payload: &SelectionPayload) -> usize {
    match payload {
        SelectionPayload::ForeignTimezone(_) => 0,
        SelectionPayload::MeasurementUnit(_) => 1,
        SelectionPayload::StreetAddress(_) => 2,
    }
}

/// `text_selection::IsValidNonEmptyRange`: true when `range` is valid, forward,
/// non-empty, and within `[0, text_length]`.
pub fn is_valid_non_empty_range(range: Range, text_length: usize) -> bool {
    range.is_valid() && !range.is_reversed() && !range.is_empty() && range.end() <= text_length
}

/// The candidate that is the best so far, with its ranking values.
#[derive(Clone, Copy, Debug)]
struct BestMatch {
    index: usize,
    overlap: usize,
    clipped_units: usize,
    extra_chars: usize,
}

/// `text_selection::SelectBestSpan`: selects the single winning candidate that
/// matches `selection_range` inside `surrounding_text`.
///
/// Returns `None` when `selection_range` is not a valid, non-empty, forward
/// range inside the text, or when no candidate qualifies. Malformed candidate
/// ranges are ignored.
pub fn select_best_span(
    surrounding_text: &[u16],
    selection_range: Range,
    candidates: &[DetectedSpan],
    max_extra_selection_chars: usize,
) -> Option<ClassifiedSelection> {
    if candidates.is_empty() || !is_valid_non_empty_range(selection_range, surrounding_text.len()) {
        return None;
    }

    let sel_start = selection_range.start();
    let sel_end = selection_range.end();

    let mut best: Option<BestMatch> = None;

    for (i, candidate) in candidates.iter().enumerate() {
        if !is_valid_non_empty_range(candidate.utf16_range, surrounding_text.len()) {
            continue;
        }

        let ent_start = candidate.utf16_range.start();
        let ent_end = candidate.utf16_range.end();
        if ent_start >= sel_end || ent_end <= sel_start {
            continue;
        }

        if sel_start > ent_start + MAX_BOUNDARY_SNAP_CODE_UNITS
            || ent_end > sel_end + MAX_BOUNDARY_SNAP_CODE_UNITS
        {
            continue;
        }

        let prefix_extra = count_extra_prefix_chars(
            surrounding_text,
            sel_start,
            ent_start,
            max_extra_selection_chars,
        );
        if prefix_extra > max_extra_selection_chars {
            continue;
        }
        let remaining_budget = max_extra_selection_chars - prefix_extra;
        let suffix_extra =
            count_extra_suffix_chars(surrounding_text, ent_end, sel_end, remaining_budget);
        if suffix_extra > remaining_budget {
            continue;
        }
        let extra_chars = prefix_extra + suffix_extra;

        let overlap = sel_end.min(ent_end) - sel_start.max(ent_start);
        let clipped_units = (ent_end - ent_start) - overlap;

        // Equal overlap, clipped units and start imply equal end and equal
        // matched text, so they are left out of the tie-break tuple.
        let base_rank = |span: &DetectedSpan, clipped: usize, extra: usize| {
            (span.category(), clipped, extra, span.utf16_range.start())
        };

        let mut is_better = match best {
            None => true,
            Some(current) => overlap > current.overlap,
        };
        if let Some(current) = best {
            if !is_better && overlap == current.overlap {
                let Some(best_candidate) = candidates.get(current.index) else {
                    continue;
                };
                let candidate_rank = base_rank(candidate, clipped_units, extra_chars);
                let best_rank =
                    base_rank(best_candidate, current.clipped_units, current.extra_chars);
                is_better = candidate_rank < best_rank
                    || (candidate_rank == best_rank
                        && is_payload_less(&candidate.payload, &best_candidate.payload));
            }
        }
        if is_better {
            best = Some(BestMatch {
                index: i,
                overlap,
                clipped_units,
                extra_chars,
            });
        }
    }

    let best = best?;
    let winner = candidates.get(best.index)?;
    let start = winner.utf16_range.start();
    let matched_text = surrounding_text
        .get(start..start + winner.utf16_range.length())?
        .to_vec();
    Some(ClassifiedSelection::new(
        matched_text,
        winner.payload.clone(),
    ))
}
