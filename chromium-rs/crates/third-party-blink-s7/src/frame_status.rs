// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/platform/scheduler/public/frame_status.h`
//! and of `GetFrameStatus`, which is defined in
//! `third_party/blink/renderer/platform/scheduler/main_thread/frame_status.cc`.
//!
//! The `FrameScheduler` and `PageScheduler` classes are in no slice. Their
//! methods that `GetFrameStatus` calls are the traits [`FrameScheduler`] and
//! [`PageScheduler`] here.
//!
//! In C++ the count of special cases is also 2, the same value as
//! `kMainFrameVisible`. Rust enum variants must have distinct values, so the
//! count is the constant [`SPECIAL_CASES_COUNT`], and the enum has the 23
//! distinct values 0 to 22.

/// `FrameStatus`: the state of a frame for a histogram. The values must not be
/// renumbered, since they are used in a histogram.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum FrameStatus {
    /// A task queue with no frame (for example the global one).
    None = 0,
    /// The frame was detached, and has no origin or visibility status any more.
    Detached = 1,
    MainFrameVisible = 2,
    MainFrameVisibleService = 3,
    MainFrameHidden = 4,
    MainFrameHiddenService = 5,
    MainFrameBackground = 6,
    MainFrameBackgroundExemptSelf = 7,
    MainFrameBackgroundExemptOther = 8,
    SameOriginVisible = 9,
    SameOriginVisibleService = 10,
    SameOriginHidden = 11,
    SameOriginHiddenService = 12,
    SameOriginBackground = 13,
    SameOriginBackgroundExemptSelf = 14,
    SameOriginBackgroundExemptOther = 15,
    CrossOriginVisible = 16,
    CrossOriginVisibleService = 17,
    CrossOriginHidden = 18,
    CrossOriginHiddenService = 19,
    CrossOriginBackground = 20,
    CrossOriginBackgroundExemptSelf = 21,
    CrossOriginBackgroundExemptOther = 22,
}

/// `kSpecialCasesCount`: the values below this are the special cases (`None`
/// and `Detached`), and the frame states start here.
pub const SPECIAL_CASES_COUNT: i32 = 2;

/// `kCount`: the number of values of `FrameStatus`.
pub const FRAME_STATUS_COUNT: i32 = 23;

/// Every `FrameStatus`, in the order of their values.
const ALL_FRAME_STATUSES: [FrameStatus; 23] = [
    FrameStatus::None,
    FrameStatus::Detached,
    FrameStatus::MainFrameVisible,
    FrameStatus::MainFrameVisibleService,
    FrameStatus::MainFrameHidden,
    FrameStatus::MainFrameHiddenService,
    FrameStatus::MainFrameBackground,
    FrameStatus::MainFrameBackgroundExemptSelf,
    FrameStatus::MainFrameBackgroundExemptOther,
    FrameStatus::SameOriginVisible,
    FrameStatus::SameOriginVisibleService,
    FrameStatus::SameOriginHidden,
    FrameStatus::SameOriginHiddenService,
    FrameStatus::SameOriginBackground,
    FrameStatus::SameOriginBackgroundExemptSelf,
    FrameStatus::SameOriginBackgroundExemptOther,
    FrameStatus::CrossOriginVisible,
    FrameStatus::CrossOriginVisibleService,
    FrameStatus::CrossOriginHidden,
    FrameStatus::CrossOriginHiddenService,
    FrameStatus::CrossOriginBackground,
    FrameStatus::CrossOriginBackgroundExemptSelf,
    FrameStatus::CrossOriginBackgroundExemptOther,
];

impl FrameStatus {
    /// The value of the status, as in the C++ enum.
    pub fn value(self) -> i32 {
        self as i32
    }

    /// The status with the value `value`, if there is one.
    fn from_value(value: i32) -> Option<Self> {
        ALL_FRAME_STATUSES
            .iter()
            .copied()
            .find(|status| status.value() == value)
    }
}

/// The page scheduler methods that `GetFrameStatus` uses.
pub trait PageScheduler {
    /// `IsAudioPlaying()`.
    fn is_audio_playing(&self) -> bool;

    /// `IsExemptFromBudgetBasedThrottling()`.
    fn is_exempt_from_budget_based_throttling(&self) -> bool;
}

/// The type of a frame: `FrameScheduler::FrameType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameType {
    MainFrame,
    Subframe,
}

/// The frame scheduler methods that `GetFrameStatus` uses.
pub trait FrameScheduler {
    /// `IsPageVisible()`.
    fn is_page_visible(&self) -> bool;

    /// `IsFrameVisible()`.
    fn is_frame_visible(&self) -> bool;

    /// `GetPageScheduler()`: `None` when there is no page scheduler.
    fn page_scheduler(&self) -> Option<&dyn PageScheduler>;

    /// `IsExemptFromBudgetBasedThrottling()`.
    fn is_exempt_from_budget_based_throttling(&self) -> bool;

    /// `GetFrameType()`.
    fn frame_type(&self) -> FrameType;

    /// `IsCrossOriginToNearestMainFrame()`.
    fn is_cross_origin_to_nearest_main_frame(&self) -> bool;
}

/// `FrameThrottlingState` of `frame_status.cc`: the throttling of a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FrameThrottlingState {
    Visible = 0,
    VisibleService = 1,
    Hidden = 2,
    HiddenService = 3,
    Background = 4,
    BackgroundExemptSelf = 5,
    BackgroundExemptOther = 6,
}

/// The number of `FrameThrottlingState` values, `kCount`.
const FRAME_THROTTLING_STATE_COUNT: i32 = 7;

/// `FrameOriginState` of `frame_status.cc`: where the frame is in the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FrameOriginState {
    Main = 0,
    SameOrigin = 1,
    CrossOrigin = 2,
}

fn get_frame_throttling_state(frame_scheduler: &dyn FrameScheduler) -> FrameThrottlingState {
    if frame_scheduler.is_page_visible() {
        if frame_scheduler.is_frame_visible() {
            return FrameThrottlingState::Visible;
        }
        return FrameThrottlingState::Hidden;
    }

    let page_scheduler = frame_scheduler.page_scheduler();
    if let Some(page) = page_scheduler {
        if page.is_audio_playing() {
            if frame_scheduler.is_frame_visible() {
                return FrameThrottlingState::VisibleService;
            }
            return FrameThrottlingState::HiddenService;
        }
    }

    if frame_scheduler.is_exempt_from_budget_based_throttling() {
        return FrameThrottlingState::BackgroundExemptSelf;
    }

    if let Some(page) = page_scheduler {
        if page.is_exempt_from_budget_based_throttling() {
            return FrameThrottlingState::BackgroundExemptOther;
        }
    }

    FrameThrottlingState::Background
}

fn get_frame_origin_state(frame_scheduler: &dyn FrameScheduler) -> FrameOriginState {
    if frame_scheduler.frame_type() == FrameType::MainFrame {
        return FrameOriginState::Main;
    }
    if frame_scheduler.is_cross_origin_to_nearest_main_frame() {
        return FrameOriginState::CrossOrigin;
    }
    FrameOriginState::SameOrigin
}

/// `GetFrameStatus(FrameScheduler*)`: the status of a frame, from its origin and
/// its throttling state. `None` when there is no frame scheduler.
pub fn get_frame_status(frame_scheduler: Option<&dyn FrameScheduler>) -> FrameStatus {
    let Some(frame_scheduler) = frame_scheduler else {
        return FrameStatus::None;
    };
    let throttling_state = get_frame_throttling_state(frame_scheduler);
    let origin_state = get_frame_origin_state(frame_scheduler);
    let value = SPECIAL_CASES_COUNT
        + (origin_state as i32) * FRAME_THROTTLING_STATE_COUNT
        + (throttling_state as i32);
    // The origin and throttling values give 2 to 22, which are all variants.
    FrameStatus::from_value(value).unwrap_or(FrameStatus::None)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakePage {
        audio_playing: bool,
        exempt: bool,
    }

    impl PageScheduler for FakePage {
        fn is_audio_playing(&self) -> bool {
            self.audio_playing
        }
        fn is_exempt_from_budget_based_throttling(&self) -> bool {
            self.exempt
        }
    }

    struct FakeFrame {
        page_visible: bool,
        frame_visible: bool,
        page: Option<FakePage>,
        frame_exempt: bool,
        frame_type: FrameType,
        cross_origin: bool,
    }

    impl FrameScheduler for FakeFrame {
        fn is_page_visible(&self) -> bool {
            self.page_visible
        }
        fn is_frame_visible(&self) -> bool {
            self.frame_visible
        }
        fn page_scheduler(&self) -> Option<&dyn PageScheduler> {
            self.page.as_ref().map(|page| page as &dyn PageScheduler)
        }
        fn is_exempt_from_budget_based_throttling(&self) -> bool {
            self.frame_exempt
        }
        fn frame_type(&self) -> FrameType {
            self.frame_type
        }
        fn is_cross_origin_to_nearest_main_frame(&self) -> bool {
            self.cross_origin
        }
    }

    fn frame(page_visible: bool, frame_visible: bool) -> FakeFrame {
        FakeFrame {
            page_visible,
            frame_visible,
            page: None,
            frame_exempt: false,
            frame_type: FrameType::MainFrame,
            cross_origin: false,
        }
    }

    #[test]
    fn no_frame_scheduler_is_none() {
        assert_eq!(get_frame_status(None), FrameStatus::None);
    }

    #[test]
    fn main_frame_visible_and_hidden() {
        assert_eq!(
            get_frame_status(Some(&frame(true, true))),
            FrameStatus::MainFrameVisible
        );
        assert_eq!(
            get_frame_status(Some(&frame(true, false))),
            FrameStatus::MainFrameHidden
        );
    }

    #[test]
    fn background_page_with_audio_is_a_service_state() {
        let mut f = frame(false, true);
        f.page = Some(FakePage {
            audio_playing: true,
            exempt: false,
        });
        assert_eq!(
            get_frame_status(Some(&f)),
            FrameStatus::MainFrameVisibleService
        );
        f.frame_visible = false;
        assert_eq!(
            get_frame_status(Some(&f)),
            FrameStatus::MainFrameHiddenService
        );
    }

    #[test]
    fn background_states_and_exemptions() {
        let plain = frame(false, false);
        assert_eq!(
            get_frame_status(Some(&plain)),
            FrameStatus::MainFrameBackground
        );

        let mut frame_exempt = frame(false, false);
        frame_exempt.frame_exempt = true;
        assert_eq!(
            get_frame_status(Some(&frame_exempt)),
            FrameStatus::MainFrameBackgroundExemptSelf
        );

        let mut page_exempt = frame(false, false);
        page_exempt.page = Some(FakePage {
            audio_playing: false,
            exempt: true,
        });
        assert_eq!(
            get_frame_status(Some(&page_exempt)),
            FrameStatus::MainFrameBackgroundExemptOther
        );
    }

    #[test]
    fn origin_selects_the_block_of_states() {
        let mut same = frame(true, true);
        same.frame_type = FrameType::Subframe;
        assert_eq!(
            get_frame_status(Some(&same)),
            FrameStatus::SameOriginVisible
        );

        let mut cross = frame(true, false);
        cross.frame_type = FrameType::Subframe;
        cross.cross_origin = true;
        assert_eq!(
            get_frame_status(Some(&cross)),
            FrameStatus::CrossOriginHidden
        );
    }

    #[test]
    fn values_are_the_histogram_values() {
        assert_eq!(FrameStatus::None.value(), 0);
        assert_eq!(FrameStatus::Detached.value(), 1);
        assert_eq!(FrameStatus::CrossOriginBackgroundExemptOther.value(), 22);
        assert_eq!(FRAME_STATUS_COUNT, 23);
        assert_eq!(ALL_FRAME_STATUSES.len(), 23);
    }
}
