// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/core/css/container_state.h`.

/// Whether a scroll container is stuck, in logical directions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ContainerStuckLogical {
    /// Not stuck.
    No,
    /// Stuck to inline-start, or block-start.
    Start,
    /// Stuck to inline-end, or block-end.
    End,
}

/// Whether a scroll container is stuck, in physical directions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ContainerStuckPhysical {
    No,
    Left,
    Right,
    Top,
    Bottom,
}

/// Returns the opposite of `stuck`.
pub fn flip_container_stuck_logical(stuck: ContainerStuckLogical) -> ContainerStuckLogical {
    match stuck {
        ContainerStuckLogical::No => ContainerStuckLogical::No,
        ContainerStuckLogical::Start => ContainerStuckLogical::End,
        ContainerStuckLogical::End => ContainerStuckLogical::Start,
    }
}

/// Whether a container is snapped on an axis, as bit flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum ContainerSnapped {
    None = 0,
    X = 1 << 0,
    Y = 1 << 1,
}

/// A set of [`ContainerSnapped`] flags.
pub type ContainerSnappedFlags = u32;

/// Whether a container can scroll in a direction, as bit flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum ContainerScrollable {
    None = 0,
    Start = 1 << 0,
    End = 1 << 1,
}

/// A set of [`ContainerScrollable`] flags.
pub type ContainerScrollableFlags = u32;

/// Swaps the start and end flags of `scrollable`.
pub fn flip_container_scrollable_flags(
    scrollable: ContainerScrollableFlags,
) -> ContainerScrollableFlags {
    if scrollable == ContainerScrollable::None as u32 {
        return scrollable;
    }
    let mut flipped = ContainerScrollable::None as u32;
    if scrollable & ContainerScrollable::Start as u32 != 0 {
        flipped |= ContainerScrollable::End as u32;
    }
    if scrollable & ContainerScrollable::End as u32 != 0 {
        flipped |= ContainerScrollable::Start as u32;
    }
    flipped
}

/// Whether a container has been scrolled, in one direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum ContainerScrolled {
    None = 0,
    Start = 1 << 0,
    End = 1 << 1,
}

/// Returns the opposite of `scroll_direction`.
pub fn flip_container_scrolled(scroll_direction: ContainerScrolled) -> ContainerScrolled {
    match scroll_direction {
        ContainerScrolled::None => ContainerScrolled::None,
        ContainerScrolled::Start => ContainerScrolled::End,
        ContainerScrolled::End => ContainerScrolled::Start,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flip_stuck_logical() {
        assert_eq!(
            flip_container_stuck_logical(ContainerStuckLogical::No),
            ContainerStuckLogical::No
        );
        assert_eq!(
            flip_container_stuck_logical(ContainerStuckLogical::Start),
            ContainerStuckLogical::End
        );
        assert_eq!(
            flip_container_stuck_logical(ContainerStuckLogical::End),
            ContainerStuckLogical::Start
        );
    }

    #[test]
    fn flip_scrollable_flags() {
        assert_eq!(flip_container_scrollable_flags(0), 0);
        assert_eq!(flip_container_scrollable_flags(1), 2);
        assert_eq!(flip_container_scrollable_flags(2), 1);
        assert_eq!(flip_container_scrollable_flags(3), 3);
    }

    #[test]
    fn flip_scrolled() {
        assert_eq!(
            flip_container_scrolled(ContainerScrolled::None),
            ContainerScrolled::None
        );
        assert_eq!(
            flip_container_scrolled(ContainerScrolled::Start),
            ContainerScrolled::End
        );
        assert_eq!(
            flip_container_scrolled(ContainerScrolled::End),
            ContainerScrolled::Start
        );
    }
}
