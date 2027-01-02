// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The types of the mojom definitions that `UntrustworthyContextMenuParams`
//! uses. Their generated Rust types are not in `chromium-mojom`, so they are
//! written here from the `.mojom` files of the source tree:
//! `third_party/blink/public/mojom/context_menu/context_menu.mojom`,
//! `third_party/blink/public/mojom/annotation/annotation.mojom` and
//! `ui/base/mojom/menu_source_type.mojom`. Also `blink::DOMNodeIdType`, from
//! `third_party/blink/public/common/dom/dom_node_id.h`.

/// `blink::mojom::ContextMenuDataMediaType`. The variants keep the names of the mojom enum.
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ContextMenuDataMediaType {
    /// No special node is in context.
    #[default]
    kNone,
    /// An image node is selected.
    kImage,
    /// A video node is selected.
    kVideo,
    /// An audio node is selected.
    kAudio,
    /// A canvas node is selected.
    kCanvas,
    /// A file node is selected.
    kFile,
    /// A plugin node is selected.
    kPlugin,
}

/// `blink::mojom::CustomContextMenuItemType`. The variants keep the names of the mojom enum.
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CustomContextMenuItemType {
    #[default]
    kOption,
    kCheckableOption,
    kGroup,
    kSeparator,
    kSubMenu,
}

/// `blink::mojom::Accelerator`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Accelerator {
    pub key_code: u16,
    pub modifiers: i32,
}

/// `blink::mojom::CustomContextMenuItem`. The strings are `mojo_base.mojom.String16`,
/// which holds UTF-16 code units.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CustomContextMenuItem {
    pub label: Vec<u16>,
    pub accelerator: Option<Accelerator>,
    pub icon: Vec<u16>,
    pub tool_tip: Vec<u16>,
    pub type_: CustomContextMenuItemType,
    pub action: i32,
    pub feature_name: Vec<u16>,
    pub is_experimental_feature: bool,
    pub rtl: bool,
    pub has_directional_override: bool,
    pub enabled: bool,
    pub checked: bool,
    pub force_show_accelerator_for_item: bool,
    pub submenu: Vec<CustomContextMenuItem>,
}

/// `blink::mojom::AnnotationType`. The variants keep the names of the mojom enum.
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnnotationType {
    kSharedHighlight,
    kTextFinder,
    kGlic,
    kScrollOnly,
}

/// `ui::mojom::MenuSourceType`. The variants keep the names of the mojom enum.
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MenuSourceType {
    #[default]
    kNone = 0,
    kMouse = 1,
    kKeyboard = 2,
    kTouch = 3,
    kTouchEditMenu = 4,
    kLongPress = 5,
    kLongTap = 6,
    kTouchHandle = 7,
    kStylus = 8,
    kAdjustSelection = 9,
    kAdjustSelectionReset = 10,
}

/// `blink::DOMNodeIdType`: `base::IdType32`, an `int32_t` id whose default value
/// is 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DOMNodeIdType(pub i32);
