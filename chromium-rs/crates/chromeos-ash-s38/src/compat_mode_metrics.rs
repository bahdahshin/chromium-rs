// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chromeos/ash/experiences/arc/compat_mode/metrics.h` and `.cc`.

use crate::uma::{record_action, uma_histogram_enumeration};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ResizeLockActionType {
    ResizeToPhone,
    ResizeToTablet,
    TurnOnResizeLock,
    TurnOffResizeLock,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ResizeLockStateHistogramType {
    InitialState,
}

fn get_action_name(action_type: ResizeLockActionType) -> &'static str {
    match action_type {
        ResizeLockActionType::ResizeToPhone => "ArcResizeLock_ResizeToPhone",
        ResizeLockActionType::ResizeToTablet => "ArcResizeLock_ResizeToTablet",
        ResizeLockActionType::TurnOnResizeLock => "ArcResizeLock_TurnOnResizeLock",
        ResizeLockActionType::TurnOffResizeLock => "ArcResizeLock_TurnOffResizeLock",
    }
}

fn get_state_histogram_name(histogram_type: ResizeLockStateHistogramType) -> &'static str {
    match histogram_type {
        ResizeLockStateHistogramType::InitialState => "Arc.CompatMode.InitialResizeLockState",
    }
}

/// `RecordResizeLockAction`: records a user action.
pub fn record_resize_lock_action(action_type: ResizeLockActionType) {
    record_action(get_action_name(action_type));
}

/// `RecordResizeLockStateHistogram`. `state` is the number of the
/// `mojom::ArcResizeLockState` value, which the enumeration histogram records.
pub fn record_resize_lock_state_histogram(
    histogram_type: ResizeLockStateHistogramType,
    state: i64,
) {
    uma_histogram_enumeration(get_state_histogram_name(histogram_type), state);
}

/// `GetResizeLockActionNameForTesting`.
pub fn get_resize_lock_action_name_for_testing(action_type: ResizeLockActionType) -> &'static str {
    get_action_name(action_type)
}

/// `GetResizeLockStateHistogramNameForTesting`.
pub fn get_resize_lock_state_histogram_name_for_testing(
    histogram_type: ResizeLockStateHistogramType,
) -> &'static str {
    get_state_histogram_name(histogram_type)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_names() {
        assert_eq!(
            get_resize_lock_action_name_for_testing(ResizeLockActionType::ResizeToPhone),
            "ArcResizeLock_ResizeToPhone"
        );
        assert_eq!(
            get_resize_lock_action_name_for_testing(ResizeLockActionType::ResizeToTablet),
            "ArcResizeLock_ResizeToTablet"
        );
        assert_eq!(
            get_resize_lock_action_name_for_testing(ResizeLockActionType::TurnOnResizeLock),
            "ArcResizeLock_TurnOnResizeLock"
        );
        assert_eq!(
            get_resize_lock_action_name_for_testing(ResizeLockActionType::TurnOffResizeLock),
            "ArcResizeLock_TurnOffResizeLock"
        );
    }

    #[test]
    fn state_histogram_name() {
        assert_eq!(
            get_resize_lock_state_histogram_name_for_testing(
                ResizeLockStateHistogramType::InitialState
            ),
            "Arc.CompatMode.InitialResizeLockState"
        );
    }

    #[test]
    fn records_actions_and_samples() {
        record_resize_lock_action(ResizeLockActionType::TurnOnResizeLock);
        record_resize_lock_state_histogram(ResizeLockStateHistogramType::InitialState, 2);

        assert_eq!(
            crate::uma::user_actions().last().map(String::as_str),
            Some("ArcResizeLock_TurnOnResizeLock")
        );
        assert_eq!(
            crate::uma::histograms().count("Arc.CompatMode.InitialResizeLockState", 2),
            1
        );
    }
}
