// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/web_contents_based_canceller.h`.
//!
//! The class is a `WebContentsObserver`. The observer callbacks are declared in
//! the header and defined in a `.cc` file outside this slice, so they are not
//! ported here. The decision logic depends on the `CancelState` trait, which the
//! embedder implements from the web contents.

use ui_gfx_s1::geometry::size::Size;

/// `content::Visibility`.
pub use content_public_s2::visibility::Visibility;

/// `WebContentsBasedCanceller::CancelCondition`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CancelCondition {
    /// `kActiveState`.
    ActiveState,
    /// `kVisibility`.
    Visibility,
    /// `kWindowSize`.
    WindowSize,
}

/// The web contents state that the canceller reads.
pub trait CancelState {
    /// The visibility of the web contents.
    fn visibility(&self) -> Visibility;
    /// Whether the render frame host is in the active state.
    fn render_frame_host_is_active(&self) -> bool;
    /// Whether the tab is in a state that allows showing.
    fn tab_state_allows_show(&self) -> bool;
    /// The size of the top level window.
    fn top_level_window_size(&self) -> Size;
}

/// `WebContentsBasedCanceller::IsWindowTooSmall(web_contents, min_window_size)`.
pub fn is_window_too_small(top_level_window_size: Size, min_window_size: Size) -> bool {
    top_level_window_size.width() < min_window_size.width()
        || top_level_window_size.height() < min_window_size.height()
}

/// `content::WebContentsBasedCanceller`. The cancel callback is a
/// `base::OnceCallback<void()>`.
pub struct WebContentsBasedCanceller {
    condition: CancelCondition,
    min_window_size: Size,
    cancel_callback: Option<Box<dyn FnOnce()>>,
}

impl WebContentsBasedCanceller {
    /// The private constructor of the C++ class.
    pub fn new(condition: CancelCondition, min_window_size: Size) -> Self {
        Self {
            condition,
            min_window_size,
            cancel_callback: None,
        }
    }

    /// `SetCancelCallback(cancel_callback)`.
    pub fn set_cancel_callback(&mut self, cancel_callback: Box<dyn FnOnce()>) {
        self.cancel_callback = Some(cancel_callback);
    }

    /// `CanShow()`: whether the canceller does not cancel the show under the
    /// configured condition.
    pub fn can_show(&self, state: &dyn CancelState) -> bool {
        match self.condition {
            CancelCondition::ActiveState => {
                state.render_frame_host_is_active() && state.tab_state_allows_show()
            }
            CancelCondition::Visibility => state.visibility() == Visibility::VISIBLE,
            CancelCondition::WindowSize => {
                !is_window_too_small(state.top_level_window_size(), self.min_window_size)
            }
        }
    }

    /// The minimum window size, as set by `Create`.
    pub fn min_window_size(&self) -> Size {
        self.min_window_size
    }

    /// The condition, as set by `Create`.
    pub fn condition(&self) -> CancelCondition {
        self.condition
    }

    /// Runs the cancel callback once, as the C++ class does when it cancels.
    pub fn run_cancel_callback(&mut self) {
        if let Some(callback) = self.cancel_callback.take() {
            callback();
        }
    }
}
