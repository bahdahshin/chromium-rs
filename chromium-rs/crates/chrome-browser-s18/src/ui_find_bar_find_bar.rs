// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/find_bar/find_bar.h`.
//!
//! [`FindBar`] is the interface of the platform find bar, which the
//! `FindBarController` owns. [`FindBarTesting`] is the interface that the UI
//! tests use. The implementations are in other files. The controller, the
//! find-in-page notification, and the host widget belong to other slices, so
//! they are associated types.
//!
//! The C++ `std::u16string` and `std::u16string_view` are `Vec<u16>` and
//! `&[u16]` here.

use std::rc::{Rc, Weak};

use ui_gfx_s1::geometry::point::Point;
use ui_gfx_s1::range::Range;

/// `FindBarTesting`: the information that the UI tests read from a find bar.
/// It is object safe, so [`FindBar::get_find_bar_testing`] can return it as a
/// trait object.
pub trait FindBarTesting {
    /// Computes the location of the find bar, and whether it is fully visible
    /// in its parent window. The result is false when the find bar is not
    /// shown. Both out values are optional. When the find bar is not shown they
    /// are `(0, 0)` and false.
    fn get_find_bar_window_info(
        &self,
        position: Option<&mut Point>,
        fully_visible: Option<&mut bool>,
    ) -> bool;

    /// The search text that is selected in the find box.
    fn get_find_selected_text(&self) -> &[u16];

    /// The match count text (for example "1 of 3") in the find box.
    fn get_match_count_text(&self) -> &[u16];

    /// The width of the contents of the find bar, in pixels.
    fn get_contents_width(&self) -> i32;

    /// The number of audible alerts that this bar has given.
    fn get_audible_alert_count(&self) -> usize;
}

/// `FindBar`: the platform find bar. It is owned by the `FindBarController`.
pub trait FindBar {
    /// `FindBarController`, which belongs to another slice.
    type Controller: ?Sized;
    /// `find_in_page::FindNotificationDetails`, which belongs to another slice.
    type FindNotificationDetails: ?Sized;
    /// `views::Widget`, which belongs to another slice.
    type HostWidget: ?Sized;

    /// The controller of this bar, or `None`. The controller owns the bar, so
    /// the bar holds it weakly.
    fn get_find_bar_controller(&self) -> Option<Rc<Self::Controller>>;

    /// Sets the controller of this bar.
    fn set_find_bar_controller(&mut self, find_bar_controller: Option<Weak<Self::Controller>>);

    /// Shows the find bar. The previous search text is shown again. With
    /// `animate`, the bar slides in. With `focus`, the bar takes the keyboard
    /// input.
    fn show(&mut self, animate: bool, focus: bool);

    /// Hides the find bar. With `animate`, the bar slides away.
    fn hide(&mut self, animate: bool);

    /// Restores the selected text in the find box, and focuses it.
    fn set_focus_and_selection(&mut self);

    /// Clears the text in the find box.
    fn clear_results(&mut self, results: &Self::FindNotificationDetails);

    /// Stops the animation.
    fn stop_animation(&mut self);

    /// Paints and lays out the find bar relative to the view layout of the
    /// browser window.
    fn move_window_if_necessary(&mut self);

    /// Sets the text in the find box.
    fn set_find_text_and_selected_range(&mut self, find_text: &[u16], selected_range: Range);

    /// The search text that is visible in the find box.
    fn get_find_text(&self) -> &[u16];

    /// The selection.
    fn get_selected_range(&self) -> Range;

    /// Whether the search is case-sensitive.
    fn is_match_case(&self) -> bool;

    /// Sets whether the search is case-sensitive.
    fn set_match_case(&mut self, match_case: bool);

    /// Updates the bar with the find result in `result`.
    fn update_ui_for_find_result(
        &mut self,
        result: &Self::FindNotificationDetails,
        find_text: &[u16],
    );

    /// No match was found: plays an audible alert.
    fn audible_alert(&mut self);

    /// Whether the find bar is visible.
    fn is_find_bar_visible(&self) -> bool;

    /// When the window is dismissed, restores the focus to the last focused view
    /// that is not the find bar or one of its children.
    fn restore_saved_focus(&mut self);

    /// Whether all tabs use a single find pasteboard.
    fn has_global_find_pasteboard(&self) -> bool;

    /// Called when the web contents of the find bar change.
    fn update_find_bar_for_changed_web_contents(&mut self);

    /// Whether the find bar text can be filled from the selected text.
    fn can_populate_from_selected_text(&mut self) -> bool;

    /// The testing interface of the find bar, or `None`.
    fn get_find_bar_testing(&self) -> Option<&dyn FindBarTesting>;

    /// Whether the find bar has focus.
    fn has_focus(&self) -> bool;

    /// Closes the bubbles that overlap the bar, such as the translate bubble.
    fn close_overlapping_bubbles(&mut self);

    /// The host widget. Immersive fullscreen uses it to find the bar's widget
    /// and reparent it.
    fn get_host_widget(&mut self) -> Option<&mut Self::HostWidget>;
}
