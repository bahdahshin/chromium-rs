// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/input/main_thread_scrolling_reason.h` and
//! `cc/input/main_thread_scrolling_reason.cc`.
//!
//! The C++ `base::EnumSet` is the generic `EnumSet` of this file, which holds
//! its members in one `u32` bit per enumerator. The C++ `base::trace_event`
//! classes are replaced by the `TracedValue` trait, which has the three calls
//! the C++ makes.
//!
//! `AsText` builds the JSON of the traced value and then cuts the array out of
//! it. The reason strings have no quotes or commas, so the result is the names
//! joined with `", "`. That is what the Rust code returns.
//!
//! The `PrintTo` functions are defined in `cc/test/test_types.cc`. They write
//! the result of `AsText` to an `ostream`, so here they return the same `String`.

use std::marker::PhantomData;

/// A value of an enum that can be a member of an `EnumSet`. The values are
/// numbered from 0 to `COUNT - 1`, as the C++ enumerators from `kMinValue` to
/// `kMaxValue`.
pub trait EnumSetItem: Copy {
    /// The number of values.
    const COUNT: u32;
    /// The position of the value, from 0.
    fn index(self) -> u32;
}

/// `base::EnumSet<E>`: a set of enum values, with one bit for each value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnumSet<E> {
    bits: u32,
    marker: PhantomData<E>,
}

impl<E> Default for EnumSet<E> {
    /// The empty set.
    fn default() -> Self {
        EnumSet {
            bits: 0,
            marker: PhantomData,
        }
    }
}

impl<E: EnumSetItem> EnumSet<E> {
    /// `EnumSet::All()`: the set with every value of `E`.
    pub fn all() -> Self {
        EnumSet {
            bits: (1u32 << E::COUNT) - 1,
            marker: PhantomData,
        }
    }

    /// `EnumSet::empty()`.
    pub fn is_empty(&self) -> bool {
        self.bits == 0
    }

    /// `EnumSet::Has()`.
    pub fn has(&self, value: E) -> bool {
        self.bits & (1u32 << value.index()) != 0
    }

    /// `EnumSet::Remove()`.
    pub fn remove(&mut self, value: E) {
        self.bits &= !(1u32 << value.index());
    }
}

/// `base::trace_event::TracedValue`, with the calls that this file makes.
pub trait TracedValue {
    /// `BeginArray(name)`.
    fn begin_array(&mut self, name: &str);
    /// `AppendString(value)`.
    fn append_string(&mut self, value: &str);
    /// `EndArray()`.
    fn end_array(&mut self);
}

/// `cc::MainThreadRepaintReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MainThreadRepaintReason {
    HasBackgroundAttachmentFixedObjects = 0,
    /// Subpixel (LCD) text rendering requires blending glyphs with an opaque
    /// background.
    NotOpaqueForTextAndLCDText = 1,
    PreferNonCompositedScrolling = 2,
    BackgroundNeedsRepaintOnScroll = 3,
}

impl MainThreadRepaintReason {
    /// `kMinValue`.
    pub const MIN_VALUE: MainThreadRepaintReason =
        MainThreadRepaintReason::HasBackgroundAttachmentFixedObjects;
    /// `kMaxValue`.
    pub const MAX_VALUE: MainThreadRepaintReason =
        MainThreadRepaintReason::BackgroundNeedsRepaintOnScroll;
}

impl EnumSetItem for MainThreadRepaintReason {
    const COUNT: u32 = 4;
    fn index(self) -> u32 {
        self as u32
    }
}

/// `cc::MainThreadRepaintReasons`.
pub type MainThreadRepaintReasons = EnumSet<MainThreadRepaintReason>;

/// `cc::MainThreadHitTestReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MainThreadHitTestReason {
    ScrollbarScrolling = 0,
    MainThreadScrollHitTestRegion = 1,
    FailedHitTest = 2,
}

impl MainThreadHitTestReason {
    /// `kMinValue`.
    pub const MIN_VALUE: MainThreadHitTestReason = MainThreadHitTestReason::ScrollbarScrolling;
    /// `kMaxValue`.
    pub const MAX_VALUE: MainThreadHitTestReason = MainThreadHitTestReason::FailedHitTest;
}

impl EnumSetItem for MainThreadHitTestReason {
    const COUNT: u32 = 3;
    fn index(self) -> u32 {
        self as u32
    }
}

/// `cc::MainThreadHitTestReasons`.
pub type MainThreadHitTestReasons = EnumSet<MainThreadHitTestReason>;

/// `cc::MainThreadScrollingOtherReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MainThreadScrollingOtherReason {
    /// Popup scrolling needs main thread scrolling because it has no threaded
    /// input handler. This flag is for metrics only.
    PopupNoThreadedInput = 0,
    /// Scrolling may be blocked on the main thread waiting for non-passive wheel
    /// event handlers.
    WheelEventHandlerRegion = 1,
    /// Scrolling may be blocked on the main thread waiting for non-passive touch
    /// event handlers.
    TouchEventHandlerRegion = 2,
}

impl MainThreadScrollingOtherReason {
    /// `kMinValue`.
    pub const MIN_VALUE: MainThreadScrollingOtherReason =
        MainThreadScrollingOtherReason::PopupNoThreadedInput;
    /// `kMaxValue`.
    pub const MAX_VALUE: MainThreadScrollingOtherReason =
        MainThreadScrollingOtherReason::TouchEventHandlerRegion;
}

impl EnumSetItem for MainThreadScrollingOtherReason {
    const COUNT: u32 = 3;
    fn index(self) -> u32 {
        self as u32
    }
}

/// `cc::MainThreadScrollingOtherReasons`.
pub type MainThreadScrollingOtherReasons = EnumSet<MainThreadScrollingOtherReason>;

/// `cc::MainThreadScrollingReason`. The C++ constructor is deleted, so this
/// enum has no values.
pub enum MainThreadScrollingReason {}

/// The `TracedValue` that `AsText` reads back: it keeps the strings.
#[derive(Default)]
struct ReasonNames {
    names: Vec<String>,
}

impl TracedValue for ReasonNames {
    fn begin_array(&mut self, _name: &str) {}
    fn append_string(&mut self, value: &str) {
        self.names.push(value.to_owned());
    }
    fn end_array(&mut self) {}
}

/// `ADD_REASON`: if `reason` is in `reasons`, appends its text and removes it.
fn add_reason<E: EnumSetItem>(
    reasons: &mut EnumSet<E>,
    reason: E,
    text: &str,
    traced_value: &mut dyn TracedValue,
) {
    if reasons.has(reason) {
        traced_value.append_string(text);
        reasons.remove(reason);
    }
}

/// `AsTextImpl`: the names of the reasons, joined with `", "`.
fn as_text_from_names(traced: impl FnOnce(&mut ReasonNames)) -> String {
    let mut names = ReasonNames::default();
    traced(&mut names);
    names.names.join(", ")
}

impl MainThreadScrollingReason {
    /// `MainThreadScrollingReason::AsText(MainThreadRepaintReasons)`.
    pub fn as_text_repaint(reasons: MainThreadRepaintReasons) -> String {
        as_text_from_names(|names| {
            MainThreadScrollingReason::add_to_traced_value_repaint(reasons, names)
        })
    }

    /// `MainThreadScrollingReason::AsText(MainThreadHitTestReasons)`.
    pub fn as_text_hit_test(reasons: MainThreadHitTestReasons) -> String {
        as_text_from_names(|names| {
            MainThreadScrollingReason::add_to_traced_value_hit_test(reasons, names)
        })
    }

    /// `MainThreadScrollingReason::AsText(MainThreadScrollingOtherReasons)`.
    pub fn as_text_other(reasons: MainThreadScrollingOtherReasons) -> String {
        as_text_from_names(|names| {
            MainThreadScrollingReason::add_to_traced_value_other(reasons, names)
        })
    }

    /// `MainThreadScrollingReason::AddToTracedValue(MainThreadRepaintReasons, ...)`.
    pub fn add_to_traced_value_repaint(
        mut reasons: MainThreadRepaintReasons,
        traced_value: &mut dyn TracedValue,
    ) {
        traced_value.begin_array("main_thread_scrolling_reasons");
        add_reason(
            &mut reasons,
            MainThreadRepaintReason::HasBackgroundAttachmentFixedObjects,
            "Has background-attachment:fixed",
            traced_value,
        );
        add_reason(
            &mut reasons,
            MainThreadRepaintReason::NotOpaqueForTextAndLCDText,
            "Not opaque for text and LCD text",
            traced_value,
        );
        add_reason(
            &mut reasons,
            MainThreadRepaintReason::PreferNonCompositedScrolling,
            "Prefer non-composited scrolling",
            traced_value,
        );
        add_reason(
            &mut reasons,
            MainThreadRepaintReason::BackgroundNeedsRepaintOnScroll,
            "Background needs repaint on scroll",
            traced_value,
        );
        debug_assert!(reasons.is_empty());
        traced_value.end_array();
    }

    /// `MainThreadScrollingReason::AddToTracedValue(MainThreadHitTestReasons, ...)`.
    pub fn add_to_traced_value_hit_test(
        mut reasons: MainThreadHitTestReasons,
        traced_value: &mut dyn TracedValue,
    ) {
        traced_value.begin_array("main_thread_scrolling_reasons");
        add_reason(
            &mut reasons,
            MainThreadHitTestReason::ScrollbarScrolling,
            "Scrollbar scrolling",
            traced_value,
        );
        add_reason(
            &mut reasons,
            MainThreadHitTestReason::MainThreadScrollHitTestRegion,
            "Main thread scroll hit test region",
            traced_value,
        );
        add_reason(
            &mut reasons,
            MainThreadHitTestReason::FailedHitTest,
            "Failed hit test",
            traced_value,
        );
        debug_assert!(reasons.is_empty());
        traced_value.end_array();
    }

    /// `MainThreadScrollingReason::AddToTracedValue(MainThreadScrollingOtherReasons, ...)`.
    pub fn add_to_traced_value_other(
        mut reasons: MainThreadScrollingOtherReasons,
        traced_value: &mut dyn TracedValue,
    ) {
        traced_value.begin_array("main_thread_scrolling_reasons");
        add_reason(
            &mut reasons,
            MainThreadScrollingOtherReason::PopupNoThreadedInput,
            "Popup scrolling (no threaded input handler)",
            traced_value,
        );
        add_reason(
            &mut reasons,
            MainThreadScrollingOtherReason::WheelEventHandlerRegion,
            "Wheel event handler region",
            traced_value,
        );
        add_reason(
            &mut reasons,
            MainThreadScrollingOtherReason::TouchEventHandlerRegion,
            "Touch event handler region",
            traced_value,
        );
        debug_assert!(reasons.is_empty());
        traced_value.end_array();
    }
}

/// `PrintTo(MainThreadRepaintReasons, std::ostream*)` from `cc/test/test_types.cc`.
pub fn print_to_repaint_reasons(reasons: MainThreadRepaintReasons) -> String {
    MainThreadScrollingReason::as_text_repaint(reasons)
}

/// `PrintTo(MainThreadHitTestReasons, std::ostream*)` from `cc/test/test_types.cc`.
pub fn print_to_hit_test_reasons(reasons: MainThreadHitTestReasons) -> String {
    MainThreadScrollingReason::as_text_hit_test(reasons)
}

/// `PrintTo(MainThreadScrollingOtherReasons, std::ostream*)` from `cc/test/test_types.cc`.
pub fn print_to_other_reasons(reasons: MainThreadScrollingOtherReasons) -> String {
    MainThreadScrollingReason::as_text_other(reasons)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `MainThreadScrollingReasonTest.AsText`.
    #[test]
    fn as_text() {
        assert_eq!(
            "",
            MainThreadScrollingReason::as_text_repaint(MainThreadRepaintReasons::default())
        );
        assert_eq!(
            "Has background-attachment:fixed, \
             Not opaque for text and LCD text, \
             Prefer non-composited scrolling, \
             Background needs repaint on scroll",
            MainThreadScrollingReason::as_text_repaint(MainThreadRepaintReasons::all())
        );
        assert_eq!(
            "Scrollbar scrolling, \
             Main thread scroll hit test region, \
             Failed hit test",
            MainThreadScrollingReason::as_text_hit_test(MainThreadHitTestReasons::all())
        );
        assert_eq!(
            "Popup scrolling (no threaded input handler), \
             Wheel event handler region, \
             Touch event handler region",
            MainThreadScrollingReason::as_text_other(MainThreadScrollingOtherReasons::all())
        );
    }

    #[test]
    fn as_text_follows_the_order_of_the_calls_not_the_values() {
        let mut reasons = MainThreadRepaintReasons::default();
        reasons.insert_for_test(MainThreadRepaintReason::BackgroundNeedsRepaintOnScroll);
        reasons.insert_for_test(MainThreadRepaintReason::HasBackgroundAttachmentFixedObjects);
        assert_eq!(
            "Has background-attachment:fixed, Background needs repaint on scroll",
            MainThreadScrollingReason::as_text_repaint(reasons)
        );
        assert_eq!(
            "Has background-attachment:fixed, Background needs repaint on scroll",
            print_to_repaint_reasons(reasons)
        );
    }

    #[test]
    fn enum_bounds() {
        assert_eq!(MainThreadRepaintReason::MIN_VALUE.index(), 0);
        assert_eq!(MainThreadRepaintReason::MAX_VALUE.index(), 3);
        assert_eq!(MainThreadHitTestReason::MAX_VALUE.index(), 2);
        assert_eq!(MainThreadScrollingOtherReason::MAX_VALUE.index(), 2);
    }

    impl<E: EnumSetItem> EnumSet<E> {
        /// Adds a value, for the tests only.
        fn insert_for_test(&mut self, value: E) {
            self.bits |= 1u32 << value.index();
        }
    }
}
