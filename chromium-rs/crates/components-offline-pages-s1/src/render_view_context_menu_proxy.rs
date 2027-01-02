// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/renderer_context_menu/render_view_context_menu_proxy.h`.
//!
//! The C++ interface is implemented by the context menu of the browser. The
//! image, menu, frame, web contents and browser context types belong to other
//! slices, so they are associated types. Titles are `&[u16]`, as
//! `std::u16string` is.

/// `RenderViewContextMenuProxy`: the calls that a context menu proxy takes.
pub trait RenderViewContextMenuProxy {
    /// `ui::ImageModel`.
    type ImageModel;
    /// `ui::MenuModel`.
    type MenuModel;
    /// `content::RenderFrameHost`.
    type RenderFrameHost;
    /// `content::WebContents`.
    type WebContents;
    /// `content::BrowserContext`.
    type BrowserContext;

    /// Adds a menu item to a context menu.
    fn add_menu_item(&mut self, command_id: i32, title: &[u16]);

    /// Adds a menu item with an icon.
    fn add_menu_item_with_icon(&mut self, command_id: i32, title: &[u16], icon: &Self::ImageModel);

    /// Adds a check item.
    fn add_check_item(&mut self, command_id: i32, title: &[u16]);

    /// Adds a separator.
    fn add_separator(&mut self);

    /// Adds a submenu item to a context menu.
    fn add_sub_menu(&mut self, command_id: i32, label: &[u16], model: &Self::MenuModel);

    /// Adds a submenu item, with the label given as a string id, and an icon.
    fn add_sub_menu_with_string_id_and_icon(
        &mut self,
        command_id: i32,
        message_id: i32,
        model: &Self::MenuModel,
        icon: &Self::ImageModel,
    );

    /// Updates the status and text of the specified context-menu item.
    fn update_menu_item(&mut self, command_id: i32, enabled: bool, hidden: bool, title: &[u16]);

    /// Updates the icon of the specified context-menu item.
    fn update_menu_icon(&mut self, command_id: i32, icon: &Self::ImageModel);

    /// Removes the specified context-menu item.
    fn remove_menu_item(&mut self, command_id: i32);

    /// Removes separators so that any adjacent duplicates are reduced to only
    /// one.
    fn remove_adjacent_separators(&mut self);

    /// Removes the separator, if any, before the specified context menu item.
    fn remove_separator_before_menu_item(&mut self, command_id: i32);

    /// Adds the spell check service item to the context menu.
    fn add_spell_check_service_item(&mut self, is_checked: bool);

    /// Adds the accessibility labels service item to the context menu.
    fn add_accessibility_labels_service_item(&mut self, is_checked: bool);

    /// The frame where the menu was opened.
    fn get_render_frame_host(&self) -> Option<&Self::RenderFrameHost>;

    /// The web contents where the menu was opened.
    fn get_web_contents(&self) -> Option<&Self::WebContents>;

    /// The browser context of the menu.
    fn get_browser_context(&self) -> Option<&Self::BrowserContext>;

    /// Whether the menu can send an editing command.
    ///
    /// Returns true only if the document the menu was opened on is still the
    /// focused frame. Returns false if another frame has taken focus, or if
    /// that document has navigated away or been removed.
    fn can_send_edit_command_to_source_frame(&self) -> bool;
}
