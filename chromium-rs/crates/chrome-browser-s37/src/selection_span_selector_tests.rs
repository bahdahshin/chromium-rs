// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `selection_span_selector.rs`. They port
//! `chrome/browser/text_selection/selection_span_selector_unittest.cc`.

use chrome_browser_s18::text_selection_selection_classifier::{
    ClassifiedSelection, DetectedSpan, ForeignTimezoneData, MeasurementUnitData, SelectionCategory,
    SelectionPayload, StreetAddressData,
};
use chromium_base::time::Time;
use ui_gfx_s1::range::Range;

use crate::selection_span_selector::select_best_span;

const DEFAULT_MAX_EXTRA_CHARS: usize = 15;

fn u16s(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn find(text: &[u16], needle: &[u16]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    text.windows(needle.len())
        .position(|window| window == needle)
}

fn range(start: usize, end: usize) -> Range {
    Range::try_new(start, end).expect("test ranges fit in 32 bits")
}

fn unit(display: &str) -> SelectionPayload {
    SelectionPayload::MeasurementUnit(MeasurementUnitData {
        converted_display_text: u16s(display),
    })
}

fn street(address: &str) -> SelectionPayload {
    SelectionPayload::StreetAddress(StreetAddressData {
        normalized_address: address.to_string(),
    })
}

/// `MakeSpan()`: the span of the first occurrence of `substring`.
fn make_span(surrounding_text: &str, substring: &str, payload: SelectionPayload) -> DetectedSpan {
    let text = u16s(surrounding_text);
    let needle = u16s(substring);
    let pos = find(&text, &needle).expect("the substring is in the text");
    DetectedSpan::new(range(pos, pos + needle.len()), payload)
}

fn classified(matched: &str, payload: SelectionPayload) -> ClassifiedSelection {
    ClassifiedSelection::new(u16s(matched), payload)
}

#[test]
fn select_best_span_snaps_clipped_boundaries_within_two_code_units() {
    let text = u16s("Preheat to 180\u{00B0}C now");
    let ent_start = find(&text, &u16s("180\u{00B0}C")).expect("entity is in the text");
    let ent_end = ent_start + 5;
    let candidates = vec![make_span(
        "Preheat to 180\u{00B0}C now",
        "180\u{00B0}C",
        unit("356\u{00B0}F"),
    )];

    struct TestCase {
        name: &'static str,
        sel_start: usize,
        sel_end: usize,
        should_match: bool,
    }
    let cases = [
        TestCase {
            name: "ExactMatch",
            sel_start: ent_start,
            sel_end: ent_end,
            should_match: true,
        },
        TestCase {
            name: "Clipped1Trailing",
            sel_start: ent_start,
            sel_end: ent_end - 1,
            should_match: true,
        },
        TestCase {
            name: "Clipped2Trailing",
            sel_start: ent_start,
            sel_end: ent_end - 2,
            should_match: true,
        },
        TestCase {
            name: "Clipped1Leading",
            sel_start: ent_start + 1,
            sel_end: ent_end,
            should_match: true,
        },
        TestCase {
            name: "Clipped2Leading",
            sel_start: ent_start + 2,
            sel_end: ent_end,
            should_match: true,
        },
        TestCase {
            name: "Clipped2BothEnds",
            sel_start: ent_start + 2,
            sel_end: ent_end - 2,
            should_match: true,
        },
        TestCase {
            name: "Clipped3TrailingRejected",
            sel_start: ent_start,
            sel_end: ent_end - 3,
            should_match: false,
        },
        TestCase {
            name: "Clipped3LeadingRejected",
            sel_start: ent_start + 3,
            sel_end: ent_end,
            should_match: false,
        },
        TestCase {
            name: "NonOverlappingNearbyRejected",
            sel_start: 0,
            sel_end: 7,
            should_match: false,
        },
    ];

    for tc in &cases {
        let result = select_best_span(
            &text,
            range(tc.sel_start, tc.sel_end),
            &candidates,
            DEFAULT_MAX_EXTRA_CHARS,
        );
        if tc.should_match {
            assert_eq!(
                result,
                Some(classified("180\u{00B0}C", unit("356\u{00B0}F"))),
                "case {}",
                tc.name
            );
        } else {
            assert_eq!(result, None, "case {}", tc.name);
        }
    }
}

#[test]
fn select_best_span_enforces_leeway_and_whole_word_label_prefix() {
    struct TestCase {
        name: &'static str,
        surrounding: &'static str,
        selection: &'static str,
        entity: &'static str,
        max_extra: usize,
        should_match: bool,
    }
    let cases = [
        TestCase {
            name: "DefaultLimitAtBoundaryPasses",
            surrounding: "abcdefghijklmno 180\u{00B0}C",
            selection: "abcdefghijklmno 180\u{00B0}C",
            entity: "180\u{00B0}C",
            max_extra: 15,
            should_match: true,
        },
        TestCase {
            name: "DefaultLimitOverBoundaryRejected",
            surrounding: "abcdefghijklmnop 180\u{00B0}C",
            selection: "abcdefghijklmnop 180\u{00B0}C",
            entity: "180\u{00B0}C",
            max_extra: 15,
            should_match: false,
        },
        TestCase {
            name: "ExactLabelPrefixStripped",
            surrounding: "Temperature: 180\u{00B0}C",
            selection: "Temperature: 180\u{00B0}C",
            entity: "180\u{00B0}C",
            max_extra: 0,
            should_match: true,
        },
        TestCase {
            name: "NonZeroSelStartWithLeftFillerBoundaryStripped",
            surrounding: "foo time: 3pm",
            selection: "time: 3pm",
            entity: "3pm",
            max_extra: 0,
            should_match: true,
        },
        TestCase {
            name: "UnicodeDashAndQuotesIgnored",
            surrounding: "Temp \u{2014} \u{201C}180\u{00B0}C\u{201D}",
            selection: "Temp \u{2014} \u{201C}180\u{00B0}C\u{201D}",
            entity: "180\u{00B0}C",
            max_extra: 0,
            should_match: true,
        },
        TestCase {
            name: "UnicodeEnDashAndSingleQuotesIgnored",
            surrounding: "Temp \u{2013} \u{2018}180\u{00B0}C\u{2019}",
            selection: "Temp \u{2013} \u{2018}180\u{00B0}C\u{2019}",
            entity: "180\u{00B0}C",
            max_extra: 0,
            should_match: true,
        },
        TestCase {
            name: "LabelBeforeNegativeEntityStripped",
            surrounding: "temp-10\u{00B0}C",
            selection: "temp-10\u{00B0}C",
            entity: "-10\u{00B0}C",
            max_extra: 0,
            should_match: true,
        },
        TestCase {
            name: "GluedLabelWithoutBoundaryNotStripped",
            surrounding: "temp180\u{00B0}C",
            selection: "temp180\u{00B0}C",
            entity: "180\u{00B0}C",
            max_extra: 0,
            should_match: false,
        },
        TestCase {
            name: "MidWordSelectionLeftBoundaryNotStripped",
            surrounding: "overtime 180\u{00B0}C",
            selection: "time 180\u{00B0}C",
            entity: "180\u{00B0}C",
            max_extra: 0,
            should_match: false,
        },
        TestCase {
            name: "WholeWordBoundaryPreventsPartialStrip",
            surrounding: "Temporary: 180\u{00B0}C",
            selection: "Temporary: 180\u{00B0}C",
            entity: "180\u{00B0}C",
            max_extra: 5,
            should_match: false,
        },
        TestCase {
            name: "EarlierLabelWordInSentenceNotStripped",
            surrounding: "Time to bake at 180\u{00B0}C",
            selection: "Time to bake at 180\u{00B0}C",
            entity: "180\u{00B0}C",
            max_extra: 5,
            should_match: false,
        },
        TestCase {
            name: "PrefixAtExactLimitPasses",
            surrounding: "Bake 180\u{00B0}C!",
            selection: "Bake 180\u{00B0}C!",
            entity: "180\u{00B0}C",
            max_extra: 4,
            should_match: true,
        },
        TestCase {
            name: "PrefixOverLimitRejected",
            surrounding: "Baked 180\u{00B0}C!",
            selection: "Baked 180\u{00B0}C!",
            entity: "180\u{00B0}C",
            max_extra: 4,
            should_match: false,
        },
        TestCase {
            name: "SuffixAtExactLimitPasses",
            surrounding: "180\u{00B0}C bake",
            selection: "180\u{00B0}C bake",
            entity: "180\u{00B0}C",
            max_extra: 4,
            should_match: true,
        },
        TestCase {
            name: "SuffixOverLimitRejected",
            surrounding: "180\u{00B0}C baked",
            selection: "180\u{00B0}C baked",
            entity: "180\u{00B0}C",
            max_extra: 4,
            should_match: false,
        },
        TestCase {
            name: "CombinedPrefixAndSuffixAtExactLimitPasses",
            surrounding: "Bake 180\u{00B0}C now",
            selection: "Bake 180\u{00B0}C now",
            entity: "180\u{00B0}C",
            max_extra: 7,
            should_match: true,
        },
        TestCase {
            name: "CombinedPrefixAndSuffixOverLimitRejected",
            surrounding: "Bake 180\u{00B0}C now",
            selection: "Bake 180\u{00B0}C now",
            entity: "180\u{00B0}C",
            max_extra: 6,
            should_match: false,
        },
        TestCase {
            name: "SuffixLabelNotStripped",
            surrounding: "180\u{00B0}C Temperature",
            selection: "180\u{00B0}C Temperature",
            entity: "180\u{00B0}C",
            max_extra: 5,
            should_match: false,
        },
        TestCase {
            name: "PrecedingWordPlusMaxLengthLabelAtExactLimitPasses",
            surrounding: "Bake Temperature: 180\u{00B0}C",
            selection: "Bake Temperature: 180\u{00B0}C",
            entity: "180\u{00B0}C",
            max_extra: 4,
            should_match: true,
        },
        TestCase {
            name: "PrecedingWordPlusMaxLengthLabelOverLimitRejected",
            surrounding: "Baked Temperature: 180\u{00B0}C",
            selection: "Baked Temperature: 180\u{00B0}C",
            entity: "180\u{00B0}C",
            max_extra: 4,
            should_match: false,
        },
        TestCase {
            name: "PrecedingWordPlusLabelCountsPrecedingWordOnly",
            surrounding: "Oven Temp: 180\u{00B0}C",
            selection: "Oven Temp: 180\u{00B0}C",
            entity: "180\u{00B0}C",
            max_extra: 4,
            should_match: true,
        },
        TestCase {
            name: "LongSentenceRejected",
            surrounding: "Please preheat the oven to 180\u{00B0}C before baking",
            selection: "Please preheat the oven to 180\u{00B0}C before baking",
            entity: "180\u{00B0}C",
            max_extra: 15,
            should_match: false,
        },
        TestCase {
            name: "MaxSizeTBudgetDoesNotOverflow",
            surrounding: "Bake 180\u{00B0}C",
            selection: "Bake 180\u{00B0}C",
            entity: "180\u{00B0}C",
            max_extra: usize::MAX,
            should_match: true,
        },
    ];

    for tc in &cases {
        let surrounding = u16s(tc.surrounding);
        let selection = u16s(tc.selection);
        let sel_start = find(&surrounding, &selection).expect("selection is in the text");
        let candidates = vec![make_span(tc.surrounding, tc.entity, unit("356\u{00B0}F"))];
        let result = select_best_span(
            &surrounding,
            range(sel_start, sel_start + selection.len()),
            &candidates,
            tc.max_extra,
        );
        if tc.should_match {
            assert_eq!(
                result,
                Some(classified(tc.entity, unit("356\u{00B0}F"))),
                "case {}",
                tc.name
            );
        } else {
            assert_eq!(result, None, "case {}", tc.name);
        }
    }
}

#[test]
fn select_best_span_tie_breaks_deterministically_regardless_of_order() {
    let text = u16s("100 Main St!!");
    let sel = range(0, 11);
    let test_utc = Time::from_time_t(1_768_485_600);
    let tz = |utc| {
        SelectionPayload::ForeignTimezone(ForeignTimezoneData {
            utc_time: utc,
            local_day_offset: 0,
        })
    };

    // Larger overlap wins regardless of input ordering.
    let short_tz = DetectedSpan::new(range(0, 6), tz(test_utc));
    let long_addr = DetectedSpan::new(range(0, 11), street("addr"));
    let expected_addr = classified("100 Main St", street("addr"));
    assert_eq!(expected_addr.category(), SelectionCategory::StreetAddress);
    assert_eq!(
        select_best_span(
            &text,
            sel,
            &[short_tz.clone(), long_addr.clone()],
            DEFAULT_MAX_EXTRA_CHARS
        ),
        Some(expected_addr.clone())
    );
    assert_eq!(
        select_best_span(
            &text,
            sel,
            &[long_addr.clone(), short_tz.clone()],
            DEFAULT_MAX_EXTRA_CHARS
        ),
        Some(expected_addr.clone())
    );

    // Equal overlap breaks ties by enum priority:
    // kForeignTimezone > kMeasurementUnit > kStreetAddress.
    let equal_addr = DetectedSpan::new(range(0, 11), street("addr"));
    let equal_unit = DetectedSpan::new(range(0, 11), unit("unit"));
    let equal_tz = DetectedSpan::new(range(0, 11), tz(test_utc));
    let expected_unit = classified("100 Main St", unit("unit"));
    let expected_tz = classified("100 Main St", tz(test_utc));
    assert_eq!(expected_unit.category(), SelectionCategory::MeasurementUnit);
    assert_eq!(expected_tz.category(), SelectionCategory::ForeignTimezone);

    assert_eq!(
        select_best_span(
            &text,
            sel,
            &[equal_addr.clone(), equal_unit.clone()],
            DEFAULT_MAX_EXTRA_CHARS
        ),
        Some(expected_unit.clone())
    );
    assert_eq!(
        select_best_span(
            &text,
            sel,
            &[equal_unit.clone(), equal_addr.clone()],
            DEFAULT_MAX_EXTRA_CHARS
        ),
        Some(expected_unit.clone())
    );
    assert_eq!(
        select_best_span(
            &text,
            sel,
            &[equal_tz.clone(), equal_unit.clone(), equal_addr.clone()],
            DEFAULT_MAX_EXTRA_CHARS
        ),
        Some(expected_tz.clone())
    );
    assert_eq!(
        select_best_span(
            &text,
            sel,
            &[equal_addr.clone(), equal_unit.clone(), equal_tz.clone()],
            DEFAULT_MAX_EXTRA_CHARS
        ),
        Some(expected_tz.clone())
    );

    // Equal overlap and same category prefers fewer clipped code units (exact
    // match [0, 11) beats clipped [0, 13) regardless of candidate order).
    let clipped_addr = DetectedSpan::new(range(0, 13), street("clipped"));
    assert_eq!(
        select_best_span(
            &text,
            sel,
            &[clipped_addr.clone(), equal_addr.clone()],
            DEFAULT_MAX_EXTRA_CHARS
        ),
        Some(expected_addr.clone())
    );
    assert_eq!(
        select_best_span(
            &text,
            sel,
            &[equal_addr.clone(), clipped_addr.clone()],
            DEFAULT_MAX_EXTRA_CHARS
        ),
        Some(expected_addr.clone())
    );

    // Tie-breaker 4 (fewer extra non-filler chars) beats tie-breaker 5 (start):
    // in "180°C Temp: 200°C", "200°C" strips "Temp" (5 extra chars) while
    // "180°C" keeps "Temp" + "200°C" (9 extra chars), so "200°C" wins despite
    // its larger start offset.
    {
        let multi_text = "180\u{00B0}C Temp: 200\u{00B0}C";
        let multi = u16s(multi_text);
        let full_sel = range(0, multi.len());
        let first_temp = make_span(multi_text, "180\u{00B0}C", unit("356\u{00B0}F"));
        let second_temp = make_span(multi_text, "200\u{00B0}C", unit("392\u{00B0}F"));
        let expected_second = classified("200\u{00B0}C", unit("392\u{00B0}F"));
        assert_eq!(
            select_best_span(
                &multi,
                full_sel,
                &[first_temp.clone(), second_temp.clone()],
                DEFAULT_MAX_EXTRA_CHARS
            ),
            Some(expected_second.clone())
        );
        assert_eq!(
            select_best_span(
                &multi,
                full_sel,
                &[second_temp.clone(), first_temp.clone()],
                DEFAULT_MAX_EXTRA_CHARS
            ),
            Some(expected_second.clone())
        );
    }

    // Tie-breaker 5: lexicographically smaller (start, payload) regardless of
    // candidate order.
    {
        let pair_text = "180\u{00B0}C 200\u{00B0}C";
        let pair = u16s(pair_text);
        let pair_sel = range(0, pair.len());
        let left = make_span(pair_text, "180\u{00B0}C", unit("356\u{00B0}F"));
        let right = make_span(pair_text, "200\u{00B0}C", unit("392\u{00B0}F"));
        let expected_left = classified("180\u{00B0}C", unit("356\u{00B0}F"));
        assert_eq!(
            select_best_span(
                &pair,
                pair_sel,
                &[right.clone(), left.clone()],
                DEFAULT_MAX_EXTRA_CHARS
            ),
            Some(expected_left.clone())
        );
        assert_eq!(
            select_best_span(
                &pair,
                pair_sel,
                &[left.clone(), right.clone()],
                DEFAULT_MAX_EXTRA_CHARS
            ),
            Some(expected_left.clone())
        );

        let norm_a = DetectedSpan::new(range(0, 5), unit("356\u{00B0}F"));
        let norm_b = DetectedSpan::new(range(0, 5), unit("357\u{00B0}F"));
        assert_eq!(
            select_best_span(
                &pair,
                range(0, 5),
                &[norm_b.clone(), norm_a.clone()],
                DEFAULT_MAX_EXTRA_CHARS
            ),
            Some(expected_left.clone())
        );
        assert_eq!(
            select_best_span(
                &pair,
                range(0, 5),
                &[norm_a.clone(), norm_b.clone()],
                DEFAULT_MAX_EXTRA_CHARS
            ),
            Some(expected_left.clone())
        );
    }
}

#[test]
fn select_best_span_rejects_malformed_ranges() {
    let text = u16s("180\u{00B0}C");
    let valid_candidate = make_span("180\u{00B0}C", "180\u{00B0}C", unit("356\u{00B0}F"));
    let expected_valid = classified("180\u{00B0}C", unit("356\u{00B0}F"));

    assert_eq!(
        select_best_span(
            &text,
            Range::invalid_range(),
            std::slice::from_ref(&valid_candidate),
            DEFAULT_MAX_EXTRA_CHARS
        ),
        None
    );
    assert_eq!(
        select_best_span(
            &text,
            range(2, 2),
            std::slice::from_ref(&valid_candidate),
            DEFAULT_MAX_EXTRA_CHARS
        ),
        None
    );
    assert_eq!(
        select_best_span(
            &text,
            range(4, 1),
            std::slice::from_ref(&valid_candidate),
            DEFAULT_MAX_EXTRA_CHARS
        ),
        None
    );
    assert_eq!(
        select_best_span(
            &text,
            range(0, text.len() + 1),
            std::slice::from_ref(&valid_candidate),
            DEFAULT_MAX_EXTRA_CHARS
        ),
        None
    );

    let candidates = vec![
        DetectedSpan::new(Range::invalid_range(), valid_candidate.payload.clone()),
        DetectedSpan::new(range(1, 1), valid_candidate.payload.clone()),
        DetectedSpan::new(range(4, 1), valid_candidate.payload.clone()),
        DetectedSpan::new(range(0, text.len() + 5), valid_candidate.payload.clone()),
        valid_candidate.clone(),
    ];
    assert_eq!(
        select_best_span(
            &text,
            range(0, text.len()),
            &candidates,
            DEFAULT_MAX_EXTRA_CHARS
        ),
        Some(expected_valid)
    );
}
