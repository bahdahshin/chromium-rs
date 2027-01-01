// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/views/controls/button/button_controller_delegate.h`: the interface that
//! a button controller uses to call back into its button.
//!
//! `views::Button`, `views::InkDrop` and `ui::Event` are not in any slice that
//! is ported. They are the associated types of [`ButtonControllerDelegate`].

use ui_gfx_s1::geometry::point::Point;

/// The button that a delegate holds: `raw_ptr<Button> button_`.
pub struct ButtonControllerDelegateBase<B> {
    button: B,
}

impl<B> ButtonControllerDelegateBase<B> {
    /// `ButtonControllerDelegate(Button* button)`.
    pub fn new(button: B) -> Self {
        Self { button }
    }

    /// `ButtonControllerDelegate::button()`.
    pub fn button(&self) -> &B {
        &self.button
    }
}

/// `views::ButtonControllerDelegate`. The methods parallel those of
/// `views::Button`, `views::InkDropEventHandler` and `views::View`.
pub trait ButtonControllerDelegate {
    /// `views::Button`.
    type Button;
    /// `ui::Event`.
    type Event: ?Sized;
    /// `views::InkDrop`.
    type InkDrop: ?Sized;

    /// The base that holds the button.
    fn base(&self) -> &ButtonControllerDelegateBase<Self::Button>;

    /// The button, from the base.
    fn button(&self) -> &Self::Button {
        self.base().button()
    }

    fn request_focus_from_event(&mut self);

    fn notify_click(&mut self, event: &Self::Event);

    fn on_click_canceled(&mut self, event: &Self::Event);

    fn is_triggerable_event(&mut self, event: &Self::Event) -> bool;

    fn should_enter_pushed_state(&mut self, event: &Self::Event) -> bool;

    fn should_enter_hovered_state(&mut self) -> bool;

    /// The ink drop, or `None` if there is none.
    fn get_ink_drop(&mut self) -> Option<&mut Self::InkDrop>;

    fn get_drag_operations(&mut self, press_pt: &Point) -> i32;

    fn in_drag(&mut self) -> bool;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A button that is just a number, for the test.
    struct FakeDelegate {
        base: ButtonControllerDelegateBase<u32>,
        clicks: u32,
    }

    impl ButtonControllerDelegate for FakeDelegate {
        type Button = u32;
        type Event = u32;
        type InkDrop = u32;

        fn base(&self) -> &ButtonControllerDelegateBase<u32> {
            &self.base
        }

        fn request_focus_from_event(&mut self) {}

        fn notify_click(&mut self, event: &u32) {
            self.clicks += *event;
        }

        fn on_click_canceled(&mut self, _event: &u32) {}

        fn is_triggerable_event(&mut self, _event: &u32) -> bool {
            true
        }

        fn should_enter_pushed_state(&mut self, _event: &u32) -> bool {
            false
        }

        fn should_enter_hovered_state(&mut self) -> bool {
            true
        }

        fn get_ink_drop(&mut self) -> Option<&mut u32> {
            None
        }

        fn get_drag_operations(&mut self, press_pt: &Point) -> i32 {
            press_pt.x()
        }

        fn in_drag(&mut self) -> bool {
            false
        }
    }

    #[test]
    fn the_button_comes_from_the_base() {
        let mut delegate = FakeDelegate {
            base: ButtonControllerDelegateBase::new(42),
            clicks: 0,
        };
        assert_eq!(42, *delegate.button());
        delegate.notify_click(&3);
        assert_eq!(3, delegate.clicks);
        assert_eq!(7, delegate.get_drag_operations(&Point::new(7, 0)));
        assert!(delegate.get_ink_drop().is_none());
    }
}
