// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/platform/scheduler/common/throttling/type.h`
//! and `.cc`.
//!
//! `perfetto::StaticString` is a string that lives for the whole program, with
//! a null value. It is `Option<&'static str>` here, where `None` is the null
//! value, which the C++ returns for `kNone`.

/// `ThrottlingType`: the types of throttling that can be applied to a task
/// queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThrottlingType {
    /// No throttling.
    None,
    /// Wake ups aligned to 32 ms.
    ForegroundUnimportant,
    /// Wake ups aligned to a configurable interval while scrolling.
    ForegroundScroll,
    /// Wake ups aligned to 1 second.
    Background,
    /// Wake ups aligned to 1 second or 1 minute, depending on the queue
    /// properties and the page state.
    BackgroundIntensive,
}

/// `ThrottlingTypeToString`: the name of the throttling type in traces, or
/// `None` for no throttling.
pub fn throttling_type_to_string(throttling_type: ThrottlingType) -> Option<&'static str> {
    match throttling_type {
        ThrottlingType::None => None,
        ThrottlingType::ForegroundUnimportant => Some("foreground-unimportant"),
        ThrottlingType::ForegroundScroll => Some("foreground-scroll"),
        ThrottlingType::Background => Some("background"),
        ThrottlingType::BackgroundIntensive => Some("background-intensive"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_throttling_types() {
        assert_eq!(throttling_type_to_string(ThrottlingType::None), None);
        assert_eq!(
            throttling_type_to_string(ThrottlingType::ForegroundUnimportant),
            Some("foreground-unimportant")
        );
        assert_eq!(
            throttling_type_to_string(ThrottlingType::ForegroundScroll),
            Some("foreground-scroll")
        );
        assert_eq!(
            throttling_type_to_string(ThrottlingType::Background),
            Some("background")
        );
        assert_eq!(
            throttling_type_to_string(ThrottlingType::BackgroundIntensive),
            Some("background-intensive")
        );
    }
}
