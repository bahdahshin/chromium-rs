// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/clipboard_history_controller.h` and `.cc`.

use std::rc::Rc;

use chromeos_components_s2::clipboard_history_types::ShowSource;
use ui_gfx_s2::geometry::rect::Rect;

use crate::stand_ins::{ClipboardHistoryItem, ScopedClipboardHistoryPause};

/// `ui::mojom::MenuSourceType`, copied from `ui/base/mojom/menu_source_type.mojom`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuSourceType {
    None = 0,
    Mouse = 1,
    Keyboard = 2,
    Touch = 3,
    TouchEditMenu = 4,
    LongPress = 5,
    LongTap = 6,
    TouchHandle = 7,
    Stylus = 8,
    AdjustSelection = 9,
    AdjustSelectionReset = 10,
}

/// `ClipboardHistoryController::GetHistoryValuesCallback`.
pub type GetHistoryValuesCallback = Box<dyn FnOnce(Vec<Box<dyn ClipboardHistoryItem>>)>;

/// `ClipboardHistoryController::OnMenuClosingCallback`: runs just before the
/// menu closes, with whether a paste from history is imminent.
pub type OnMenuClosingCallback = Box<dyn FnOnce(bool)>;

/// `ClipboardHistoryController::CanPasteCallback`: runs right before a paste
/// is delivered. The paste is dropped unless it returns true.
pub type CanPasteCallback = Rc<dyn Fn() -> bool>;

/// Observes the clipboard history. The default methods do nothing.
pub trait ClipboardHistoryObserver {
    /// Called when the clipboard history menu is shown.
    fn on_clipboard_history_menu_shown(&self, _show_source: ShowSource) {}

    /// Called when the user pastes from the clipboard history menu.
    fn on_clipboard_history_pasted(&self) {}

    /// Called when items are added to, removed from or updated in the
    /// clipboard history, or when its availability changes. Observers are
    /// told once per atomic update, even if it changes several items.
    fn on_clipboard_history_items_updated(&self) {}
}

/// An interface that the Chrome side uses to show the clipboard history menu.
pub trait ClipboardHistoryController {
    fn add_observer(&self, observer: &Rc<dyn ClipboardHistoryObserver>);

    fn remove_observer(&self, observer: &Rc<dyn ClipboardHistoryObserver>);

    /// Whether clipboard history is enabled and not empty.
    fn has_available_history_items(&self) -> bool;

    /// Tries to show the clipboard history menu, at `anchor_rect`, triggered
    /// by `source_type`. Returns whether the menu was shown.
    fn show_menu(
        &self,
        anchor_rect: &Rect,
        source_type: MenuSourceType,
        show_source: ShowSource,
    ) -> bool;

    /// `show_menu`, which also runs `callback` when the menu closes.
    fn show_menu_with_callback(
        &self,
        anchor_rect: &Rect,
        source_type: MenuSourceType,
        show_source: ShowSource,
        callback: OnMenuClosingCallback,
    ) -> bool;

    /// `show_menu_with_callback`, where a paste from the menu is dropped
    /// unless `can_paste` returns true right before the paste.
    fn show_menu_with_can_paste(
        &self,
        anchor_rect: &Rect,
        source_type: MenuSourceType,
        show_source: ShowSource,
        callback: OnMenuClosingCallback,
        can_paste: CanPasteCallback,
    ) -> bool;

    /// Tells the clipboard history that a screenshot notification was created.
    fn on_screenshot_notification_created(&self);

    /// Creates a pause of clipboard history, which lasts as long as the
    /// returned object.
    fn create_scoped_pause(&self) -> Box<dyn ScopedClipboardHistoryPause>;

    /// Calls `callback` with the clipboard history. With clipboard history
    /// disabled in the current mode, the list is empty.
    fn get_history_values(&self, callback: GetHistoryValuesCallback);

    /// The ids of the items in the clipboard history, or an empty list when
    /// it is disabled.
    fn get_history_item_ids(&self) -> Vec<String>;

    /// Pastes the item `item_id` from `paste_source`.
    fn paste_clipboard_item_by_id(
        &self,
        item_id: &str,
        event_flags: i32,
        paste_source: ShowSource,
    ) -> bool;

    /// `paste_clipboard_item_by_id`, where the paste is dropped unless
    /// `can_paste` returns true right before the paste.
    fn paste_clipboard_item_by_id_with_can_paste(
        &self,
        item_id: &str,
        event_flags: i32,
        paste_source: ShowSource,
        can_paste: CanPasteCallback,
    ) -> bool;

    /// Deletes the item `item_id`.
    fn delete_clipboard_item_by_id(&self, item_id: &str) -> bool;
}

interface_singleton!(ClipboardHistoryController, INSTANCE, debug_assert);
