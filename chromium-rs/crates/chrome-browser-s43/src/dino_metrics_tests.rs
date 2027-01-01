// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use super::dino_metrics::*;
use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;
use ui_base_s1::page_transition_types::{page_transition_from_int, PageTransition};

#[test]
fn test_record_dino_bookmark_prompt_eligible() {
    let histograms = Histograms::default();
    record_dino_bookmark_prompt_eligible(&histograms);
    assert_eq!(
        1,
        histograms.count(DINO_BOOKMARK_PROMPT_ELIGIBLE_HISTOGRAM, 1)
    );
    assert_eq!(1, histograms.total(DINO_BOOKMARK_PROMPT_ELIGIBLE_HISTOGRAM));
}

#[test]
fn test_record_dino_has_bookmark() {
    let histograms = Histograms::default();
    record_dino_has_bookmark(&histograms, true);
    record_dino_has_bookmark(&histograms, false);
    assert_eq!(1, histograms.count(DINO_HAS_BOOKMARK_HISTOGRAM, 1));
    assert_eq!(1, histograms.count(DINO_HAS_BOOKMARK_HISTOGRAM, 0));
    assert_eq!(2, histograms.total(DINO_HAS_BOOKMARK_HISTOGRAM));
}

#[test]
fn test_record_dino_impression_source() {
    let histograms = Histograms::default();
    record_dino_impression_source(&histograms, DinoImpressionSource::Typed);
    record_dino_impression_source(&histograms, DinoImpressionSource::NetworkErrorPage);
    record_dino_impression_source(&histograms, DinoImpressionSource::Bookmark);
    record_dino_impression_source(&histograms, DinoImpressionSource::BookmarkSavedViaPromo);
    let name = DINO_IMPRESSION_SOURCE_HISTOGRAM;
    assert_eq!(
        1,
        histograms.count(name, DinoImpressionSource::Typed.value())
    );
    assert_eq!(
        1,
        histograms.count(name, DinoImpressionSource::NetworkErrorPage.value())
    );
    assert_eq!(
        1,
        histograms.count(name, DinoImpressionSource::Bookmark.value())
    );
    assert_eq!(
        1,
        histograms.count(name, DinoImpressionSource::BookmarkSavedViaPromo.value())
    );
    assert_eq!(4, histograms.total(name));
}

#[test]
fn test_get_dino_impression_source_from_transition() {
    let from = |t: PageTransition| get_dino_impression_source_from_transition(t, false);
    assert_eq!(
        DinoImpressionSource::Bookmark,
        from(PageTransition::AUTO_BOOKMARK)
    );
    assert_eq!(DinoImpressionSource::Typed, from(PageTransition::TYPED));
    let typed_from_bar = page_transition_from_int(
        PageTransition::TYPED.bits() | PageTransition::FROM_ADDRESS_BAR.bits(),
    )
    .expect("valid transition");
    assert_eq!(DinoImpressionSource::Typed, from(typed_from_bar));
    assert_eq!(
        DinoImpressionSource::OmniboxGenerated,
        from(PageTransition::GENERATED)
    );
    assert_eq!(DinoImpressionSource::Link, from(PageTransition::LINK));
    assert_eq!(DinoImpressionSource::Other, from(PageTransition::RELOAD));
    assert_eq!(
        DinoImpressionSource::Other,
        from(PageTransition::AUTO_TOPLEVEL)
    );
}

#[test]
fn test_get_dino_impression_source_from_transition_for_iph_saver() {
    let saver = |t: PageTransition| get_dino_impression_source_from_transition(t, true);
    assert_eq!(
        DinoImpressionSource::BookmarkSavedViaPromo,
        saver(PageTransition::AUTO_BOOKMARK)
    );
    let bookmark_from_bar = page_transition_from_int(
        PageTransition::AUTO_BOOKMARK.bits() | PageTransition::FROM_ADDRESS_BAR.bits(),
    )
    .expect("valid transition");
    assert_eq!(
        DinoImpressionSource::BookmarkSavedViaPromo,
        saver(bookmark_from_bar)
    );
    assert_eq!(DinoImpressionSource::Typed, saver(PageTransition::TYPED));
}

#[test]
fn test_record_dino_game_start_entry_point() {
    let histograms = Histograms::default();
    record_dino_game_start_entry_point(&histograms, DinoImpressionSource::BookmarkSavedViaPromo);
    record_dino_game_start_entry_point(&histograms, DinoImpressionSource::NetworkErrorPage);
    let name = DINO_GAME_START_ENTRY_POINT_HISTOGRAM;
    assert_eq!(
        1,
        histograms.count(name, DinoImpressionSource::BookmarkSavedViaPromo.value())
    );
    assert_eq!(
        1,
        histograms.count(name, DinoImpressionSource::NetworkErrorPage.value())
    );
    assert_eq!(2, histograms.total(name));
}

#[test]
fn test_record_dino_visit_iph_state() {
    let histograms = Histograms::default();
    record_dino_visit_iph_state(&histograms, DinoVisitIphState::NotShown);
    record_dino_visit_iph_state(&histograms, DinoVisitIphState::ShownNoAction);
    record_dino_visit_iph_state(&histograms, DinoVisitIphState::Dismissed);
    record_dino_visit_iph_state(&histograms, DinoVisitIphState::Saved);
    let name = DINO_VISIT_IPH_STATE_HISTOGRAM;
    assert_eq!(
        1,
        histograms.count(name, DinoVisitIphState::NotShown.value())
    );
    assert_eq!(
        1,
        histograms.count(name, DinoVisitIphState::ShownNoAction.value())
    );
    assert_eq!(
        1,
        histograms.count(name, DinoVisitIphState::Dismissed.value())
    );
    assert_eq!(1, histograms.count(name, DinoVisitIphState::Saved.value()));
    assert_eq!(4, histograms.total(name));
}

#[test]
fn test_record_dino_saver_days_since_save() {
    let histograms = Histograms::default();
    record_dino_saver_days_since_save(
        &histograms,
        TimeDelta::from_days(7),
        DinoImpressionSource::Typed,
    );
    record_dino_saver_days_since_save(
        &histograms,
        TimeDelta::from_days(14),
        DinoImpressionSource::BookmarkSavedViaPromo,
    );
    record_dino_saver_days_since_save(
        &histograms,
        -TimeDelta::from_days(2),
        DinoImpressionSource::BookmarkSavedViaPromo,
    );
    record_dino_saver_days_since_save(
        &histograms,
        TimeDelta::from_days(90),
        DinoImpressionSource::BookmarkSavedViaPromo,
    );
    record_dino_saver_days_since_save(
        &histograms,
        TimeDelta::from_days(91),
        DinoImpressionSource::BookmarkSavedViaPromo,
    );
    record_dino_saver_days_since_save(
        &histograms,
        TimeDelta::from_days(365),
        DinoImpressionSource::BookmarkSavedViaPromo,
    );

    let any = DINO_SAVER_DAYS_SINCE_SAVE_ANY_ROUTE_HISTOGRAM;
    assert_eq!(1, histograms.count(any, 0));
    assert_eq!(1, histograms.count(any, 7));
    assert_eq!(1, histograms.count(any, 14));
    assert_eq!(1, histograms.count(any, 90));
    assert_eq!(2, histograms.count(any, 91));
    assert_eq!(6, histograms.total(any));

    let bookmark = DINO_SAVER_DAYS_SINCE_SAVE_BOOKMARK_HISTOGRAM;
    assert_eq!(1, histograms.count(bookmark, 0));
    assert_eq!(1, histograms.count(bookmark, 14));
    assert_eq!(1, histograms.count(bookmark, 90));
    assert_eq!(2, histograms.count(bookmark, 91));
    assert_eq!(5, histograms.total(bookmark));
}

#[test]
fn test_record_dino_saver_bookmark_retained_28d() {
    let histograms = Histograms::default();
    record_dino_saver_bookmark_retained_28d(&histograms, true);
    record_dino_saver_bookmark_retained_28d(&histograms, false);
    let name = DINO_SAVER_BOOKMARK_RETAINED_28D_HISTOGRAM;
    assert_eq!(1, histograms.count(name, 1));
    assert_eq!(1, histograms.count(name, 0));
    assert_eq!(2, histograms.total(name));
}
