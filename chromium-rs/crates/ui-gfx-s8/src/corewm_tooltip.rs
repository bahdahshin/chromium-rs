// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/views/corewm/tooltip.h`: the interface of a tooltip in the window
//! manager core.
//!
//! `aura::Window` and `wm::TooltipObserver` are not in any slice that is
//! ported. They are the associated types [`Tooltip::Window`] and
//! [`Tooltip::Observer`].

use std::rc::Weak;

use ui_gfx_s1::geometry::point::Point;

/// `views::corewm::TooltipTrigger`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TooltipTrigger {
    Cursor,
    Keyboard,
}

/// `views::corewm::Tooltip`.
///
/// The observers are not owned by the tooltip, so they are held as `Weak`
/// references, which play the part of the raw pointers of C++.
pub trait Tooltip {
    /// `aura::Window`.
    type Window: ?Sized;
    /// `wm::TooltipObserver`.
    type Observer: ?Sized;

    fn add_observer(&mut self, observer: Weak<Self::Observer>);

    fn remove_observer(&mut self, observer: &Weak<Self::Observer>);

    /// The maximum width of the tooltip when it is shown at `location`.
    fn get_max_width(&self, location: &Point) -> i32;

    /// Sets the maximum width. Empty by default, as in the C++ code.
    fn set_max_width(&mut self, _width: i32) {}

    /// Updates the text on the tooltip and resizes it to fit. `position` is
    /// relative to `window`, in its coordinate space. The text is UTF-16.
    fn update(
        &mut self,
        window: &Self::Window,
        tooltip_text: &[u16],
        position: &Point,
        trigger: TooltipTrigger,
    );

    /// Shows the tooltip.
    fn show(&mut self);

    /// Hides the tooltip.
    fn hide(&mut self);

    /// Whether the tooltip is visible.
    fn is_visible(&mut self) -> bool;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tooltip that records its state.
    struct FakeTooltip {
        max_width: i32,
        visible: bool,
        text: Vec<u16>,
    }

    impl Tooltip for FakeTooltip {
        type Window = u32;
        type Observer = u32;

        fn add_observer(&mut self, _observer: Weak<u32>) {}

        fn remove_observer(&mut self, _observer: &Weak<u32>) {}

        fn get_max_width(&self, _location: &Point) -> i32 {
            self.max_width
        }

        fn set_max_width(&mut self, width: i32) {
            self.max_width = width;
        }

        fn update(
            &mut self,
            _window: &u32,
            tooltip_text: &[u16],
            _position: &Point,
            _trigger: TooltipTrigger,
        ) {
            self.text = tooltip_text.to_vec();
        }

        fn show(&mut self) {
            self.visible = true;
        }

        fn hide(&mut self) {
            self.visible = false;
        }

        fn is_visible(&mut self) -> bool {
            self.visible
        }
    }

    #[test]
    fn show_hide_and_update() {
        let mut tooltip = FakeTooltip {
            max_width: 0,
            visible: false,
            text: Vec::new(),
        };
        tooltip.set_max_width(120);
        assert_eq!(120, tooltip.get_max_width(&Point::new(0, 0)));
        let text: Vec<u16> = "hi".encode_utf16().collect();
        tooltip.update(&1, &text, &Point::new(1, 2), TooltipTrigger::Keyboard);
        assert_eq!(text, tooltip.text);
        tooltip.show();
        assert!(tooltip.is_visible());
        tooltip.hide();
        assert!(!tooltip.is_visible());
    }
}
