// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/renderer_context_menu/render_view_context_menu_observer.h` and
//! `render_view_context_menu_observer.cc`.
//!
//! `RenderViewContextMenuObserver` is a class with virtual methods that the
//! menu calls. The `IsCommandId*` methods are defined in the .cc file and
//! return false, so they are the defaults of the trait.

use ui_gfx_s2::geometry::rect::Rect;

/// `RenderViewContextMenuObserver`. `ContextMenuParams` is the
/// `content::ContextMenuParams` of the menu, which is not in a crate yet.
pub trait RenderViewContextMenuObserver {
    /// `content::ContextMenuParams`.
    type ContextMenuParams: ?Sized;

    /// `InitMenu(const content::ContextMenuParams& params)`: does nothing
    /// unless the observer overrides it.
    fn init_menu(&mut self, _params: &Self::ContextMenuParams) {}

    /// `IsCommandIdSupported(int command_id)`: false unless overridden.
    fn is_command_id_supported(&mut self, _command_id: i32) -> bool {
        false
    }

    /// `IsCommandIdChecked(int command_id)`: false unless overridden.
    fn is_command_id_checked(&mut self, _command_id: i32) -> bool {
        false
    }

    /// `IsCommandIdEnabled(int command_id)`: false unless overridden.
    fn is_command_id_enabled(&mut self, _command_id: i32) -> bool {
        false
    }

    /// `ExecuteCommand(int command_id)`.
    fn execute_command(&mut self, _command_id: i32) {}

    /// `CommandWillBeExecuted(int command_id)`.
    fn command_will_be_executed(&mut self, _command_id: i32) {}

    /// `CommandBlocked(int command_id)`.
    fn command_blocked(&mut self, _command_id: i32) {}

    /// `OnMenuClosed()`.
    fn on_menu_closed(&mut self) {}

    /// `OnContextMenuShown(const content::ContextMenuParams& params, const
    /// gfx::Rect& bounds_in_screen)`.
    fn on_context_menu_shown(
        &mut self,
        _params: &Self::ContextMenuParams,
        _bounds_in_screen: &Rect,
    ) {
    }

    /// `OnContextMenuViewBoundsChanged(const gfx::Rect& bounds_in_screen)`.
    fn on_context_menu_view_bounds_changed(&mut self, _bounds_in_screen: &Rect) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Observer;

    impl RenderViewContextMenuObserver for Observer {
        type ContextMenuParams = ();
    }

    #[test]
    fn command_id_queries_are_false_by_default() {
        let mut observer = Observer;
        assert!(!observer.is_command_id_supported(1));
        assert!(!observer.is_command_id_checked(1));
        assert!(!observer.is_command_id_enabled(1));
    }
}
