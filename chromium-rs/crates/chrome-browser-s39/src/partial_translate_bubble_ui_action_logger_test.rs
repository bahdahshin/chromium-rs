// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `partial_translate_bubble_ui_action_logger.rs`. The C++ has no unit
//! test for it. These check the recorded sample and the enum values, which
//! `enums.xml` relies on.

use chromium_base::metrics::Histograms;

use crate::partial_translate_bubble_ui_action_logger::{
    report_partial_translate_bubble_ui_action, PartialTranslateBubbleUiEvent,
    PARTIAL_TRANSLATE_BUBBLE_UI_EVENT_HISTOGRAM_NAME, PARTIAL_TRANSLATE_BUBBLE_UI_EVENT_MAX_VALUE,
};

#[test]
fn records_the_enum_value() {
    let histograms = Histograms::default();
    report_partial_translate_bubble_ui_action(
        &histograms,
        PartialTranslateBubbleUiEvent::CloseButtonClicked,
    );
    assert_eq!(
        histograms.samples(PARTIAL_TRANSLATE_BUBBLE_UI_EVENT_HISTOGRAM_NAME),
        vec![4]
    );
}

#[test]
fn max_value_is_the_last_value() {
    assert_eq!(PARTIAL_TRANSLATE_BUBBLE_UI_EVENT_MAX_VALUE as i32, 15);
}
