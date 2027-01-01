// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Shows the context menu of a view, `views::ContextMenuController`
//! (`ui/views/context_menu_controller.h` and `.cc`).

use ui_gfx_s1::geometry::point::Point;

/// Shows the context menu for a view. A controller is set on a view, and the
/// view invokes [`ContextMenuController::show_context_menu_for_view`] on a
/// user gesture. Implementations override
/// [`ContextMenuController::show_context_menu_for_view_impl`].
///
/// `View` is `views::View` in C++, and `SourceType` is
/// `ui::mojom::MenuSourceType`. Both come from other slices, so they are
/// associated types here.
pub trait ContextMenuController {
    /// The view type the menu is shown for.
    type View: ?Sized;
    /// The kind of input that opened the menu.
    type SourceType: Copy;

    /// The re-entrancy flag, which the C++ keeps as `is_opening_`. It starts
    /// as false.
    fn is_opening_mut(&mut self) -> &mut bool;

    /// The subclass hook, `ShowContextMenuForViewImpl`. `point` is in screen
    /// coordinates.
    fn show_context_menu_for_view_impl(
        &mut self,
        source: &Self::View,
        point: &Point,
        source_type: Self::SourceType,
    );

    /// Shows the context menu for `source`. A call made while a menu is
    /// already opening returns at once.
    fn show_context_menu_for_view(
        &mut self,
        source: &Self::View,
        point: &Point,
        source_type: Self::SourceType,
    ) {
        // The flag stops re-entrant calls while the menu opens.
        if *self.is_opening_mut() {
            return;
        }
        *self.is_opening_mut() = true;
        self.show_context_menu_for_view_impl(source, point, source_type);
        *self.is_opening_mut() = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Recorder {
        is_opening: bool,
        calls: Vec<(String, i32)>,
        // When set, the first call re-enters with this view.
        reenter: Option<String>,
    }

    impl ContextMenuController for Recorder {
        type View = str;
        type SourceType = i32;

        fn is_opening_mut(&mut self) -> &mut bool {
            &mut self.is_opening
        }

        fn show_context_menu_for_view_impl(
            &mut self,
            source: &str,
            point: &Point,
            source_type: i32,
        ) {
            self.calls
                .push((format!("{source}@{},{}", point.x(), point.y()), source_type));
            if let Some(view) = self.reenter.take() {
                self.show_context_menu_for_view(&view, &Point::new(0, 0), 9);
            }
        }
    }

    #[test]
    fn shows_the_menu_and_clears_the_flag() {
        let mut controller = Recorder::default();
        controller.show_context_menu_for_view("view", &Point::new(3, 4), 1);
        assert_eq!(controller.calls, vec![("view@3,4".to_string(), 1)]);
        assert!(!controller.is_opening);
    }

    #[test]
    fn re_entrant_call_returns_at_once() {
        let mut controller = Recorder {
            reenter: Some("inner".to_string()),
            ..Recorder::default()
        };
        controller.show_context_menu_for_view("outer", &Point::new(1, 2), 5);
        // Only the outer call is recorded. The inner call saw the flag.
        assert_eq!(controller.calls, vec![("outer@1,2".to_string(), 5)]);
        assert!(!controller.is_opening);
    }
}
