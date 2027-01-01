// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/accessibility/platform/inspect/ax_inspect_utils_auralinux.h`
//! and `.cc`.
//!
//! The C++ calls ATK, AT-SPI and GLib directly. Here those calls are the
//! methods of [`AtspiBackend`], with exactly the calls this file makes. The
//! logic of the functions is ported on top of it, so a test can run it with a
//! fake backend.
//!
//! The enum values of ATSPI and ATK are C enum values, so they are `i32` here.
//! The tables map each value to its name, in the order of the C++ tables,
//! which follow the order of the enums. The value of a name is its position in
//! the table. The headers of ATK and AT-SPI are not in the source tree, so
//! these values were not compared with them.

use crate::ax_inspect::AXTreeSelector;
use chromium_base::strings::match_pattern;

/// `AtspiStateType`, a value of the AT-SPI state enum.
pub type AtspiStateType = i32;
/// `AtspiRelationType`, a value of the AT-SPI relation enum.
pub type AtspiRelationType = i32;
/// `AtspiRole`, a value of the AT-SPI role enum.
pub type AtspiRole = i32;
/// `AtkRole`, a value of the ATK role enum.
pub type AtkRole = i32;

/// `ATSPI_ROLE_FRAME`: the position of the name in [`ATSPI_ROLE_NAMES`].
pub const ATSPI_ROLE_FRAME: AtspiRole = 23;
/// `ATSPI_RELATION_EMBEDS`: the position of the name in
/// [`ATSPI_RELATION_NAMES`].
pub const ATSPI_RELATION_EMBEDS: AtspiRelationType = 13;

const CHROME_TITLE: &str = "Google Chrome";
const CHROMIUM_TITLE: &str = "Chromium";
const FIREFOX_TITLE: &str = "Firefox";

/// `GetNameForPlatformConstant`: the name of the first entry with `value`, or
/// "<unknown>".
fn get_name_for_platform_constant(table: &[(i32, &'static str)], value: i32) -> &'static str {
    table
        .iter()
        .find(|(entry_value, _)| *entry_value == value)
        .map_or("<unknown>", |(_, name)| *name)
}

const ATSPI_STATE_NAMES: &[(i32, &str)] = &[
    (0, "ATSPI_STATE_INVALID"),
    (1, "ATSPI_STATE_ACTIVE"),
    (2, "ATSPI_STATE_ARMED"),
    (3, "ATSPI_STATE_BUSY"),
    (4, "ATSPI_STATE_CHECKED"),
    (5, "ATSPI_STATE_COLLAPSED"),
    (6, "ATSPI_STATE_DEFUNCT"),
    (7, "ATSPI_STATE_EDITABLE"),
    (8, "ATSPI_STATE_ENABLED"),
    (9, "ATSPI_STATE_EXPANDABLE"),
    (10, "ATSPI_STATE_EXPANDED"),
    (11, "ATSPI_STATE_FOCUSABLE"),
    (12, "ATSPI_STATE_FOCUSED"),
    (13, "ATSPI_STATE_HAS_TOOLTIP"),
    (14, "ATSPI_STATE_HORIZONTAL"),
    (15, "ATSPI_STATE_ICONIFIED"),
    (16, "ATSPI_STATE_MODAL"),
    (17, "ATSPI_STATE_MULTI_LINE"),
    (18, "ATSPI_STATE_MULTISELECTABLE"),
    (19, "ATSPI_STATE_OPAQUE"),
    (20, "ATSPI_STATE_PRESSED"),
    (21, "ATSPI_STATE_RESIZABLE"),
    (22, "ATSPI_STATE_SELECTABLE"),
    (23, "ATSPI_STATE_SELECTED"),
    (24, "ATSPI_STATE_SENSITIVE"),
    (25, "ATSPI_STATE_SHOWING"),
    (26, "ATSPI_STATE_SINGLE_LINE"),
    (27, "ATSPI_STATE_STALE"),
    (28, "ATSPI_STATE_TRANSIENT"),
    (29, "ATSPI_STATE_VERTICAL"),
    (30, "ATSPI_STATE_VISIBLE"),
    (31, "ATSPI_STATE_MANAGES_DESCENDANTS"),
    (32, "ATSPI_STATE_INDETERMINATE"),
    (33, "ATSPI_STATE_REQUIRED"),
    (34, "ATSPI_STATE_TRUNCATED"),
    (35, "ATSPI_STATE_ANIMATED"),
    (36, "ATSPI_STATE_INVALID_ENTRY"),
    (37, "ATSPI_STATE_SUPPORTS_AUTOCOMPLETION"),
    (38, "ATSPI_STATE_SELECTABLE_TEXT"),
    (39, "ATSPI_STATE_IS_DEFAULT"),
    (40, "ATSPI_STATE_VISITED"),
    (41, "ATSPI_STATE_CHECKABLE"),
    (42, "ATSPI_STATE_HAS_POPUP"),
    (43, "ATSPI_STATE_READ_ONLY"),
];

const ATSPI_RELATION_NAMES: &[(i32, &str)] = &[
    (0, "ATSPI_RELATION_NULL"),
    (1, "ATSPI_RELATION_LABEL_FOR"),
    (2, "ATSPI_RELATION_LABELLED_BY"),
    (3, "ATSPI_RELATION_CONTROLLER_FOR"),
    (4, "ATSPI_RELATION_CONTROLLED_BY"),
    (5, "ATSPI_RELATION_MEMBER_OF"),
    (6, "ATSPI_RELATION_TOOLTIP_FOR"),
    (7, "ATSPI_RELATION_NODE_CHILD_OF"),
    (8, "ATSPI_RELATION_NODE_PARENT_OF"),
    (9, "ATSPI_RELATION_EXTENDED"),
    (10, "ATSPI_RELATION_FLOWS_TO"),
    (11, "ATSPI_RELATION_FLOWS_FROM"),
    (12, "ATSPI_RELATION_SUBWINDOW_OF"),
    (13, "ATSPI_RELATION_EMBEDS"),
    (14, "ATSPI_RELATION_EMBEDDED_BY"),
    (15, "ATSPI_RELATION_POPUP_FOR"),
    (16, "ATSPI_RELATION_PARENT_WINDOW_OF"),
    (17, "ATSPI_RELATION_DESCRIPTION_FOR"),
    (18, "ATSPI_RELATION_DESCRIBED_BY"),
    (19, "ATSPI_RELATION_LAST_DEFINED"),
];

const ATSPI_ROLE_NAMES: &[(i32, &str)] = &[
    (0, "ATSPI_ROLE_INVALID"),
    (1, "ATSPI_ROLE_ACCELERATOR_LABEL"),
    (2, "ATSPI_ROLE_ALERT"),
    (3, "ATSPI_ROLE_ANIMATION"),
    (4, "ATSPI_ROLE_ARROW"),
    (5, "ATSPI_ROLE_CALENDAR"),
    (6, "ATSPI_ROLE_CANVAS"),
    (7, "ATSPI_ROLE_CHECK_BOX"),
    (8, "ATSPI_ROLE_CHECK_MENU_ITEM"),
    (9, "ATSPI_ROLE_COLOR_CHOOSER"),
    (10, "ATSPI_ROLE_COLUMN_HEADER"),
    (11, "ATSPI_ROLE_COMBO_BOX"),
    (12, "ATSPI_ROLE_DATE_EDITOR"),
    (13, "ATSPI_ROLE_DESKTOP_ICON"),
    (14, "ATSPI_ROLE_DESKTOP_FRAME"),
    (15, "ATSPI_ROLE_DIAL"),
    (16, "ATSPI_ROLE_DIALOG"),
    (17, "ATSPI_ROLE_DIRECTORY_PANE"),
    (18, "ATSPI_ROLE_DRAWING_AREA"),
    (19, "ATSPI_ROLE_FILE_CHOOSER"),
    (20, "ATSPI_ROLE_FILLER"),
    (21, "ATSPI_ROLE_FOCUS_TRAVERSABLE"),
    (22, "ATSPI_ROLE_FONT_CHOOSER"),
    (23, "ATSPI_ROLE_FRAME"),
    (24, "ATSPI_ROLE_GLASS_PANE"),
    (25, "ATSPI_ROLE_HTML_CONTAINER"),
    (26, "ATSPI_ROLE_ICON"),
    (27, "ATSPI_ROLE_IMAGE"),
    (28, "ATSPI_ROLE_INTERNAL_FRAME"),
    (29, "ATSPI_ROLE_LABEL"),
    (30, "ATSPI_ROLE_LAYERED_PANE"),
    (31, "ATSPI_ROLE_LIST"),
    (32, "ATSPI_ROLE_LIST_ITEM"),
    (33, "ATSPI_ROLE_MENU"),
    (34, "ATSPI_ROLE_MENU_BAR"),
    (35, "ATSPI_ROLE_MENU_ITEM"),
    (36, "ATSPI_ROLE_OPTION_PANE"),
    (37, "ATSPI_ROLE_PAGE_TAB"),
    (38, "ATSPI_ROLE_PAGE_TAB_LIST"),
    (39, "ATSPI_ROLE_PANEL"),
    (40, "ATSPI_ROLE_PASSWORD_TEXT"),
    (41, "ATSPI_ROLE_POPUP_MENU"),
    (42, "ATSPI_ROLE_PROGRESS_BAR"),
    (43, "ATSPI_ROLE_PUSH_BUTTON"),
    (44, "ATSPI_ROLE_RADIO_BUTTON"),
    (45, "ATSPI_ROLE_RADIO_MENU_ITEM"),
    (46, "ATSPI_ROLE_ROOT_PANE"),
    (47, "ATSPI_ROLE_ROW_HEADER"),
    (48, "ATSPI_ROLE_SCROLL_BAR"),
    (49, "ATSPI_ROLE_SCROLL_PANE"),
    (50, "ATSPI_ROLE_SEPARATOR"),
    (51, "ATSPI_ROLE_SLIDER"),
    (52, "ATSPI_ROLE_SPIN_BUTTON"),
    (53, "ATSPI_ROLE_SPLIT_PANE"),
    (54, "ATSPI_ROLE_STATUS_BAR"),
    (55, "ATSPI_ROLE_TABLE"),
    (56, "ATSPI_ROLE_TABLE_CELL"),
    (57, "ATSPI_ROLE_TABLE_COLUMN_HEADER"),
    (58, "ATSPI_ROLE_TABLE_ROW_HEADER"),
    (59, "ATSPI_ROLE_TEAROFF_MENU_ITEM"),
    (60, "ATSPI_ROLE_TERMINAL"),
    (61, "ATSPI_ROLE_TEXT"),
    (62, "ATSPI_ROLE_TOGGLE_BUTTON"),
    (63, "ATSPI_ROLE_TOOL_BAR"),
    (64, "ATSPI_ROLE_TOOL_TIP"),
    (65, "ATSPI_ROLE_TREE"),
    (66, "ATSPI_ROLE_TREE_TABLE"),
    (67, "ATSPI_ROLE_UNKNOWN"),
    (68, "ATSPI_ROLE_VIEWPORT"),
    (69, "ATSPI_ROLE_WINDOW"),
    (70, "ATSPI_ROLE_EXTENDED"),
    (71, "ATSPI_ROLE_HEADER"),
    (72, "ATSPI_ROLE_FOOTER"),
    (73, "ATSPI_ROLE_PARAGRAPH"),
    (74, "ATSPI_ROLE_RULER"),
    (75, "ATSPI_ROLE_APPLICATION"),
    (76, "ATSPI_ROLE_AUTOCOMPLETE"),
    (77, "ATSPI_ROLE_EDITBAR"),
    (78, "ATSPI_ROLE_EMBEDDED"),
    (79, "ATSPI_ROLE_ENTRY"),
    (80, "ATSPI_ROLE_CHART"),
    (81, "ATSPI_ROLE_CAPTION"),
    (82, "ATSPI_ROLE_DOCUMENT_FRAME"),
    (83, "ATSPI_ROLE_HEADING"),
    (84, "ATSPI_ROLE_PAGE"),
    (85, "ATSPI_ROLE_SECTION"),
    (86, "ATSPI_ROLE_REDUNDANT_OBJECT"),
    (87, "ATSPI_ROLE_FORM"),
    (88, "ATSPI_ROLE_LINK"),
    (89, "ATSPI_ROLE_INPUT_METHOD_WINDOW"),
    (90, "ATSPI_ROLE_TABLE_ROW"),
    (91, "ATSPI_ROLE_TREE_ITEM"),
    (92, "ATSPI_ROLE_DOCUMENT_SPREADSHEET"),
    (93, "ATSPI_ROLE_DOCUMENT_PRESENTATION"),
    (94, "ATSPI_ROLE_DOCUMENT_TEXT"),
    (95, "ATSPI_ROLE_DOCUMENT_WEB"),
    (96, "ATSPI_ROLE_DOCUMENT_EMAIL"),
    (97, "ATSPI_ROLE_COMMENT"),
    (98, "ATSPI_ROLE_LIST_BOX"),
    (99, "ATSPI_ROLE_GROUPING"),
    (100, "ATSPI_ROLE_IMAGE_MAP"),
    (101, "ATSPI_ROLE_NOTIFICATION"),
    (102, "ATSPI_ROLE_INFO_BAR"),
    (103, "ATSPI_ROLE_LEVEL_BAR"),
    (104, "ATSPI_ROLE_TITLE_BAR"),
    (105, "ATSPI_ROLE_BLOCK_QUOTE"),
    (106, "ATSPI_ROLE_AUDIO"),
    (107, "ATSPI_ROLE_VIDEO"),
    (108, "ATSPI_ROLE_DEFINITION"),
    (109, "ATSPI_ROLE_ARTICLE"),
    (110, "ATSPI_ROLE_LANDMARK"),
    (111, "ATSPI_ROLE_LOG"),
    (112, "ATSPI_ROLE_MARQUEE"),
    (113, "ATSPI_ROLE_MATH"),
    (114, "ATSPI_ROLE_RATING"),
    (115, "ATSPI_ROLE_TIMER"),
    (116, "ATSPI_ROLE_STATIC"),
    (117, "ATSPI_ROLE_MATH_FRACTION"),
    (118, "ATSPI_ROLE_MATH_ROOT"),
    (119, "ATSPI_ROLE_SUBSCRIPT"),
    (120, "ATSPI_ROLE_SUPERSCRIPT"),
    (121, "ATSPI_ROLE_DESCRIPTION_LIST"),
    (122, "ATSPI_ROLE_DESCRIPTION_TERM"),
    (123, "ATSPI_ROLE_DESCRIPTION_VALUE"),
    (124, "ATSPI_ROLE_FOOTNOTE"),
];

const ATK_ROLE_NAMES: [&str; 125] = [
    "invalid",
    "accelerator label",
    "alert",
    "animation",
    "arrow",
    "calendar",
    "canvas",
    "check box",
    "check menu item",
    "color chooser",
    "column header",
    "combo box",
    "dateeditor",
    "desktop icon",
    "desktop frame",
    "dial",
    "dialog",
    "directory pane",
    "drawing area",
    "file chooser",
    "filler",
    "fontchooser",
    "frame",
    "glass pane",
    "html container",
    "icon",
    "image",
    "internal frame",
    "label",
    "layered pane",
    "list",
    "list item",
    "menu",
    "menu bar",
    "menu item",
    "option pane",
    "page tab",
    "page tab list",
    "panel",
    "password text",
    "popup menu",
    "progress bar",
    "push button",
    "radio button",
    "radio menu item",
    "root pane",
    "row header",
    "scroll bar",
    "scroll pane",
    "separator",
    "slider",
    "split pane",
    "spin button",
    "statusbar",
    "table",
    "table cell",
    "table column header",
    "table row header",
    "tear off menu item",
    "terminal",
    "text",
    "toggle button",
    "tool bar",
    "tool tip",
    "tree",
    "tree table",
    "unknown",
    "viewport",
    "window",
    "header",
    "footer",
    "paragraph",
    "ruler",
    "application",
    "autocomplete",
    "edit bar",
    "embedded component",
    "entry",
    "chart",
    "caption",
    "document frame",
    "heading",
    "page",
    "section",
    "redundant object",
    "form",
    "link",
    "input method window",
    "table row",
    "tree item",
    "document spreadsheet",
    "document presentation",
    "document text",
    "document web",
    "document email",
    "comment",
    "list box",
    "grouping",
    "image map",
    "notification",
    "info bar",
    "level bar",
    "title bar",
    "block quote",
    "audio",
    "video",
    "definition",
    "article",
    "landmark",
    "log",
    "marquee",
    "math",
    "rating",
    "timer",
    "description list",
    "description term",
    "description value",
    "static",
    "math fraction",
    "math root",
    "subscript",
    "superscript",
    "footnote",
    "content deletion",
    "content insertion",
];

/// `ATSPIStateToString`. The version checks of the C++ are not ported: the
/// table has all the states, as when the C++ is compiled against atspi2 2.16.0
/// or newer.
pub fn atspi_state_to_string(state: AtspiStateType) -> &'static str {
    get_name_for_platform_constant(ATSPI_STATE_NAMES, state)
}

/// `ATSPIRelationToString`.
pub fn atspi_relation_to_string(relation: AtspiRelationType) -> &'static str {
    get_name_for_platform_constant(ATSPI_RELATION_NAMES, relation)
}

/// `ATSPIRoleToString`. The version checks of the C++ are not ported: the
/// table has all the roles, as when the C++ is compiled against atspi2 2.26.0
/// or newer.
pub fn atspi_role_to_string(role: AtspiRole) -> &'static str {
    get_name_for_platform_constant(ATSPI_ROLE_NAMES, role)
}

/// `AtkRoleToString`. The names are fixed, so the output of a tree dump does
/// not depend on the ATK version. A role outside the table, or a negative one,
/// gives "<unknown AtkRole>".
pub fn atk_role_to_string(role: AtkRole) -> &'static str {
    usize::try_from(role)
        .ok()
        .and_then(|index| ATK_ROLE_NAMES.get(index))
        .copied()
        .unwrap_or("<unknown AtkRole>")
}

/// An error that ATK or AT-SPI reports through a `GError`: its message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AtError {
    pub message: String,
}

/// The ATK and AT-SPI calls of this file. `Node` is an `AtspiAccessible*`,
/// and `Relation` is an `AtspiRelation*`. The backend keeps the objects alive.
///
/// A call that sets a `GError` returns `Err`. A pointer that the C++ may
/// receive as null is returned as `None`.
pub trait AtspiBackend {
    type Node: Clone;
    type Relation;

    /// `atspi_get_desktop(0)`.
    fn desktop(&self) -> Option<Self::Node>;
    /// `atspi_accessible_get_child_count`.
    fn child_count(&self, node: &Self::Node) -> Result<i32, AtError>;
    /// `atspi_accessible_get_child_at_index`.
    fn child_at_index(&self, node: &Self::Node, index: i32) -> Result<Option<Self::Node>, AtError>;
    /// `atspi_accessible_get_role`.
    fn role(&self, node: &Self::Node) -> Result<AtspiRole, AtError>;
    /// `atspi_accessible_get_relation_set`. `Ok(None)` is a null array.
    fn relation_set(&self, node: &Self::Node) -> Result<Option<Vec<Self::Relation>>, AtError>;
    /// `atspi_relation_get_relation_type`.
    fn relation_type(&self, relation: &Self::Relation) -> AtspiRelationType;
    /// `atspi_relation_get_n_targets`.
    fn relation_target_count(&self, relation: &Self::Relation) -> i32;
    /// `atspi_relation_get_target`.
    fn relation_target(&self, relation: &Self::Relation, index: i32) -> Option<Self::Node>;
    /// `atspi_accessible_get_process_id`.
    fn process_id(&self, node: &Self::Node) -> Result<u32, AtError>;
    /// `atspi_accessible_get_name`. `Ok(None)` is a null name.
    fn name(&self, node: &Self::Node) -> Result<Option<String>, AtError>;
    /// `atspi_accessible_get_attributes`: the keys and values, in the order
    /// the table gives them.
    fn attributes(&self, node: &Self::Node) -> Result<Vec<(String, String)>, AtError>;
}

/// Prints the message of an error, like `LOG(ERROR) << error->message`.
fn log_error(error: &AtError) {
    eprintln!("{}", error.message);
}

/// `ChildrenOf`: the children of `node`. A child that cannot be read is
/// left out. If the child count cannot be read, the list is empty.
pub fn children_of<B: AtspiBackend>(backend: &B, node: &B::Node) -> Vec<Option<B::Node>> {
    let mut children = Vec::new();
    let child_count = match backend.child_count(node) {
        Ok(count) => count,
        Err(error) => {
            log_error(&error);
            return children;
        }
    };
    for index in 0..child_count {
        match backend.child_at_index(node, index) {
            Ok(child) => children.push(child),
            Err(error) => log_error(&error),
        }
    }
    children
}

/// `FindActiveDocument`: the document that a frame embeds, or the first one
/// found below `node` if `node` is not a frame. An error ends the search with
/// `None`.
///
/// # Panics
///
/// Panics if a child is null, as the `CHECK(child)` of the C++ ends the
/// process.
fn find_active_document<B: AtspiBackend>(backend: &B, node: &B::Node) -> Option<B::Node> {
    let role = match backend.role(node) {
        Ok(role) => role,
        Err(error) => {
            log_error(&error);
            return None;
        }
    };

    // The embeds relation of a frame points to the active web document.
    if role == ATSPI_ROLE_FRAME {
        let relations = match backend.relation_set(node) {
            Ok(Some(relations)) => relations,
            Ok(None) => return None,
            Err(error) => {
                log_error(&error);
                return None;
            }
        };
        for relation in &relations {
            if backend.relation_type(relation) == ATSPI_RELATION_EMBEDS
                && backend.relation_target_count(relation) > 0
            {
                return backend.relation_target(relation, 0);
            }
        }
        return None;
    }

    let child_count = match backend.child_count(node) {
        Ok(count) => count,
        Err(error) => {
            log_error(&error);
            return None;
        }
    };
    for index in 0..child_count {
        let child = match backend.child_at_index(node, index) {
            Ok(child) => child,
            Err(error) => {
                log_error(&error);
                return None;
            }
        };
        let Some(child) = child else {
            panic!("CHECK(child) failed: AT-SPI returned a null child");
        };
        if let Some(found) = find_active_document(backend, &child) {
            return Some(found);
        }
    }
    None
}

/// `FindAccessible`: the application or widget that `selector` names, or its
/// active document if the selector has the `ActiveTab` type.
///
/// # Panics
///
/// Panics if the desktop is null, as the `CHECK(desktop)` of the C++ ends the
/// process.
pub fn find_accessible<B: AtspiBackend>(backend: &B, selector: &AXTreeSelector) -> Option<B::Node> {
    if selector.empty() {
        eprintln!("No PID or application title provided by selector.");
        return None;
    }

    let title = if selector.types & AXTreeSelector::CHROME != 0 {
        CHROME_TITLE
    } else if selector.types & AXTreeSelector::CHROMIUM != 0 {
        CHROMIUM_TITLE
    } else if selector.types & AXTreeSelector::FIREFOX != 0 {
        FIREFOX_TITLE
    } else {
        ""
    };

    let Some(desktop) = backend.desktop() else {
        panic!("CHECK(desktop) failed: AT-SPI returned no desktop");
    };
    let child_count = match backend.child_count(&desktop) {
        Ok(count) => count,
        Err(error) => {
            log_error(&error);
            return None;
        }
    };

    let mut matched_children: Vec<(String, B::Node)> = Vec::new();
    for index in 0..child_count {
        let child = match backend.child_at_index(&desktop, index) {
            Ok(child) => child,
            Err(error) => {
                log_error(&error);
                return None;
            }
        };
        // The C++ passes a null child on to the calls below. Here it is
        // skipped.
        let Some(child) = child else {
            continue;
        };

        if selector.widget != 0 {
            let application_pid = match backend.process_id(&child) {
                Ok(pid) => pid,
                Err(error) => {
                    log_error(&error);
                    return None;
                }
            };
            if selector.widget == application_pid {
                return Some(child);
            }
        } else if !title.is_empty() {
            // A name that cannot be read is not a match. The error is not
            // carried over to the next call.
            if let Ok(Some(name)) = backend.name(&child) {
                if title == name
                    || (!selector.pattern.is_empty() && match_pattern(&name, &selector.pattern))
                {
                    matched_children.push((name, child));
                }
            }
        }
    }

    if matched_children.is_empty() {
        let selector_type = if selector.widget != 0 {
            "the provided pid."
        } else if !title.is_empty() {
            "the provided browser."
        } else {
            ""
        };
        eprintln!("No application matched {selector_type}");
        return None;
    }

    if matched_children.len() > 1 {
        eprintln!("Matched more than one application. Try to make a more specific pattern.");
        for (name, _) in &matched_children {
            eprintln!("  * {name}");
        }
        return None;
    }

    let (_, mut node) = matched_children.pop()?;

    // Active tab
    if selector.types & AXTreeSelector::ACTIVE_TAB != 0 {
        match find_active_document(backend, &node) {
            Some(document) => node = document,
            None => {
                eprintln!("No active document was found.");
                return None;
            }
        }
    }

    Some(node)
}

/// `GetDOMId`: the value of the `id` attribute of `node`, or "" if there is
/// none or the attributes cannot be read.
pub fn get_dom_id<B: AtspiBackend>(backend: &B, node: &B::Node) -> String {
    match backend.attributes(node) {
        Ok(attributes) => attributes
            .into_iter()
            .find(|(key, _)| key == "id")
            .map(|(_, value)| value)
            .unwrap_or_default(),
        Err(_) => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One object of the fake tree. A `None` child or target is a null pointer.
    #[derive(Clone, Debug, Default)]
    struct FakeNode {
        role: AtspiRole,
        role_error: bool,
        child_count_error: bool,
        children: Vec<Option<usize>>,
        child_error_at: Vec<i32>,
        relations: Option<Vec<FakeRelation>>,
        relation_error: bool,
        pid: u32,
        pid_error: bool,
        name: Option<String>,
        name_error: bool,
        attributes: Vec<(String, String)>,
        attributes_error: bool,
    }

    #[derive(Clone, Debug)]
    struct FakeRelation {
        kind: AtspiRelationType,
        targets: Vec<Option<usize>>,
    }

    #[derive(Default)]
    struct FakeBackend {
        nodes: Vec<FakeNode>,
        desktop: Option<usize>,
    }

    impl FakeBackend {
        fn add(&mut self, node: FakeNode) -> usize {
            self.nodes.push(node);
            self.nodes.len() - 1
        }

        fn node(&self, node: &usize) -> &FakeNode {
            &self.nodes[*node]
        }
    }

    fn error(message: &str) -> AtError {
        AtError {
            message: message.to_string(),
        }
    }

    impl AtspiBackend for FakeBackend {
        type Node = usize;
        type Relation = FakeRelation;

        fn desktop(&self) -> Option<usize> {
            self.desktop
        }

        fn child_count(&self, node: &usize) -> Result<i32, AtError> {
            let fake = self.node(node);
            if fake.child_count_error {
                return Err(error("child count failed"));
            }
            Ok(i32::try_from(fake.children.len()).unwrap())
        }

        fn child_at_index(&self, node: &usize, index: i32) -> Result<Option<usize>, AtError> {
            let fake = self.node(node);
            if fake.child_error_at.contains(&index) {
                return Err(error("child failed"));
            }
            let child = usize::try_from(index)
                .ok()
                .and_then(|i| fake.children.get(i))
                .ok_or_else(|| error("index out of range"))?;
            Ok(*child)
        }

        fn role(&self, node: &usize) -> Result<AtspiRole, AtError> {
            let fake = self.node(node);
            if fake.role_error {
                return Err(error("role failed"));
            }
            Ok(fake.role)
        }

        fn relation_set(&self, node: &usize) -> Result<Option<Vec<FakeRelation>>, AtError> {
            let fake = self.node(node);
            if fake.relation_error {
                return Err(error("relation set failed"));
            }
            Ok(fake.relations.clone())
        }

        fn relation_type(&self, relation: &FakeRelation) -> AtspiRelationType {
            relation.kind
        }

        fn relation_target_count(&self, relation: &FakeRelation) -> i32 {
            i32::try_from(relation.targets.len()).unwrap()
        }

        fn relation_target(&self, relation: &FakeRelation, index: i32) -> Option<usize> {
            usize::try_from(index)
                .ok()
                .and_then(|i| relation.targets.get(i))
                .copied()
                .flatten()
        }

        fn process_id(&self, node: &usize) -> Result<u32, AtError> {
            let fake = self.node(node);
            if fake.pid_error {
                return Err(error("pid failed"));
            }
            Ok(fake.pid)
        }

        fn name(&self, node: &usize) -> Result<Option<String>, AtError> {
            let fake = self.node(node);
            if fake.name_error {
                return Err(error("name failed"));
            }
            Ok(fake.name.clone())
        }

        fn attributes(&self, node: &usize) -> Result<Vec<(String, String)>, AtError> {
            let fake = self.node(node);
            if fake.attributes_error {
                return Err(error("attributes failed"));
            }
            Ok(fake.attributes.clone())
        }
    }

    fn app(name: &str, pid: u32) -> FakeNode {
        FakeNode {
            name: Some(name.to_string()),
            pid,
            ..FakeNode::default()
        }
    }

    fn frame_with_relations(relations: Vec<FakeRelation>) -> FakeNode {
        FakeNode {
            role: ATSPI_ROLE_FRAME,
            relations: Some(relations),
            ..FakeNode::default()
        }
    }

    fn embeds(target: Option<usize>) -> FakeRelation {
        FakeRelation {
            kind: ATSPI_RELATION_EMBEDS,
            targets: vec![target],
        }
    }

    /// A desktop with the given applications as children. Returns the backend
    /// and the indices of the applications, in order.
    fn desktop_with(apps: Vec<FakeNode>) -> (FakeBackend, Vec<usize>) {
        let mut backend = FakeBackend::default();
        let mut indices = Vec::new();
        for node in apps {
            indices.push(backend.add(node));
        }
        let desktop = FakeNode {
            children: indices.iter().map(|i| Some(*i)).collect(),
            ..FakeNode::default()
        };
        backend.desktop = Some(backend.add(desktop));
        (backend, indices)
    }

    #[test]
    fn state_names_follow_the_enum_order() {
        assert_eq!(ATSPI_STATE_NAMES.len(), 44);
        assert_eq!(atspi_state_to_string(0), "ATSPI_STATE_INVALID");
        assert_eq!(atspi_state_to_string(1), "ATSPI_STATE_ACTIVE");
        assert_eq!(atspi_state_to_string(40), "ATSPI_STATE_VISITED");
        assert_eq!(atspi_state_to_string(41), "ATSPI_STATE_CHECKABLE");
        assert_eq!(atspi_state_to_string(43), "ATSPI_STATE_READ_ONLY");
        assert_eq!(atspi_state_to_string(44), "<unknown>");
        assert_eq!(atspi_state_to_string(-1), "<unknown>");
    }

    #[test]
    fn relation_names_follow_the_enum_order() {
        assert_eq!(ATSPI_RELATION_NAMES.len(), 20);
        assert_eq!(atspi_relation_to_string(0), "ATSPI_RELATION_NULL");
        assert_eq!(
            atspi_relation_to_string(ATSPI_RELATION_EMBEDS),
            "ATSPI_RELATION_EMBEDS"
        );
        assert_eq!(atspi_relation_to_string(19), "ATSPI_RELATION_LAST_DEFINED");
        assert_eq!(atspi_relation_to_string(20), "<unknown>");
    }

    #[test]
    fn role_names_follow_the_enum_order() {
        assert_eq!(ATSPI_ROLE_NAMES.len(), 125);
        assert_eq!(atspi_role_to_string(0), "ATSPI_ROLE_INVALID");
        assert_eq!(atspi_role_to_string(ATSPI_ROLE_FRAME), "ATSPI_ROLE_FRAME");
        assert_eq!(atspi_role_to_string(104), "ATSPI_ROLE_TITLE_BAR");
        assert_eq!(atspi_role_to_string(124), "ATSPI_ROLE_FOOTNOTE");
        assert_eq!(atspi_role_to_string(125), "<unknown>");
        assert_eq!(atspi_role_to_string(-1), "<unknown>");
    }

    #[test]
    fn atk_role_names_are_fixed() {
        assert_eq!(ATK_ROLE_NAMES.len(), 125);
        assert_eq!(atk_role_to_string(0), "invalid");
        assert_eq!(atk_role_to_string(2), "alert");
        assert_eq!(atk_role_to_string(7), "check box");
        assert_eq!(atk_role_to_string(122), "footnote");
        assert_eq!(atk_role_to_string(123), "content deletion");
        assert_eq!(atk_role_to_string(124), "content insertion");
        assert_eq!(atk_role_to_string(125), "<unknown AtkRole>");
        assert_eq!(atk_role_to_string(-1), "<unknown AtkRole>");
    }

    #[test]
    fn children_of_skips_a_child_that_fails_and_keeps_null_ones() {
        let mut backend = FakeBackend::default();
        let a = backend.add(app("a", 1));
        let b = backend.add(app("b", 2));
        let node = backend.add(FakeNode {
            children: vec![Some(a), Some(b), None],
            child_error_at: vec![1],
            ..FakeNode::default()
        });
        assert_eq!(children_of(&backend, &node), vec![Some(a), None]);
    }

    #[test]
    fn children_of_is_empty_if_the_count_fails() {
        let mut backend = FakeBackend::default();
        let a = backend.add(app("a", 1));
        let node = backend.add(FakeNode {
            children: vec![Some(a)],
            child_count_error: true,
            ..FakeNode::default()
        });
        assert!(children_of(&backend, &node).is_empty());
    }

    #[test]
    fn find_accessible_matches_the_title_of_the_browser() {
        let (backend, indices) = desktop_with(vec![app("Firefox", 10), app("Google Chrome", 11)]);
        let selector = AXTreeSelector::from_types_and_pattern(AXTreeSelector::CHROME, "");
        assert_eq!(find_accessible(&backend, &selector), Some(indices[1]));
    }

    #[test]
    fn find_accessible_without_a_match_is_none() {
        let (backend, _) = desktop_with(vec![app("Firefox", 10)]);
        let selector = AXTreeSelector::from_types_and_pattern(AXTreeSelector::CHROME, "");
        assert_eq!(find_accessible(&backend, &selector), None);
    }

    #[test]
    fn find_accessible_with_two_matches_is_none() {
        let (backend, _) = desktop_with(vec![app("Google Chrome", 10), app("Google Chrome", 11)]);
        let selector = AXTreeSelector::from_types_and_pattern(AXTreeSelector::CHROME, "");
        assert_eq!(find_accessible(&backend, &selector), None);
    }

    #[test]
    fn find_accessible_matches_the_pattern_of_the_name() {
        let (backend, indices) = desktop_with(vec![app("Firefox", 10), app("Chrome Beta", 11)]);
        let selector = AXTreeSelector::from_types_and_pattern(AXTreeSelector::CHROME, "Chrome*");
        assert_eq!(find_accessible(&backend, &selector), Some(indices[1]));
    }

    #[test]
    fn find_accessible_matches_the_widget_pid_first() {
        let (backend, indices) = desktop_with(vec![app("a", 7), app("b", 42)]);
        let selector = AXTreeSelector::from_widget(42);
        assert_eq!(find_accessible(&backend, &selector), Some(indices[1]));
    }

    #[test]
    fn find_accessible_returns_the_widget_without_the_active_tab() {
        // The widget match returns before the active tab is looked for, so
        // the application is returned even though it has no document.
        let (backend, indices) = desktop_with(vec![app("a", 42)]);
        let selector = AXTreeSelector::from_widget_and_filter(42, AXTreeSelector::ACTIVE_TAB);
        assert_eq!(find_accessible(&backend, &selector), Some(indices[0]));
    }

    #[test]
    fn find_accessible_finds_the_active_document_of_the_frame() {
        let mut backend = FakeBackend::default();
        let document = backend.add(app("document", 1));
        let frame = backend.add(frame_with_relations(vec![embeds(Some(document))]));
        let application = backend.add(FakeNode {
            name: Some("Google Chrome".to_string()),
            children: vec![Some(frame)],
            ..FakeNode::default()
        });
        backend.desktop = Some(backend.add(FakeNode {
            children: vec![Some(application)],
            ..FakeNode::default()
        }));
        let selector = AXTreeSelector::from_types_and_pattern(
            AXTreeSelector::CHROME | AXTreeSelector::ACTIVE_TAB,
            "",
        );
        assert_eq!(find_accessible(&backend, &selector), Some(document));
    }

    #[test]
    fn active_tab_of_a_frame_without_embeds_is_none() {
        // A frame does not search its children: the document below it is
        // not found.
        let mut backend = FakeBackend::default();
        let document = backend.add(app("document", 1));
        let frame = backend.add(FakeNode {
            role: ATSPI_ROLE_FRAME,
            relations: Some(vec![FakeRelation {
                kind: 0,
                targets: vec![Some(document)],
            }]),
            children: vec![Some(document)],
            ..FakeNode::default()
        });
        let application = backend.add(FakeNode {
            name: Some("Google Chrome".to_string()),
            children: vec![Some(frame)],
            ..FakeNode::default()
        });
        backend.desktop = Some(backend.add(FakeNode {
            children: vec![Some(application)],
            ..FakeNode::default()
        }));
        let selector = AXTreeSelector::from_types_and_pattern(
            AXTreeSelector::CHROME | AXTreeSelector::ACTIVE_TAB,
            "",
        );
        assert_eq!(find_accessible(&backend, &selector), None);
    }

    #[test]
    fn active_tab_of_a_frame_with_an_empty_target_is_none() {
        let mut backend = FakeBackend::default();
        let frame = backend.add(frame_with_relations(vec![embeds(None)]));
        let application = backend.add(FakeNode {
            name: Some("Google Chrome".to_string()),
            children: vec![Some(frame)],
            ..FakeNode::default()
        });
        backend.desktop = Some(backend.add(FakeNode {
            children: vec![Some(application)],
            ..FakeNode::default()
        }));
        let selector = AXTreeSelector::from_types_and_pattern(
            AXTreeSelector::CHROME | AXTreeSelector::ACTIVE_TAB,
            "",
        );
        assert_eq!(find_accessible(&backend, &selector), None);
    }

    #[test]
    fn active_tab_is_none_when_the_frame_has_no_relation_set() {
        let mut backend = FakeBackend::default();
        let frame = backend.add(FakeNode {
            role: ATSPI_ROLE_FRAME,
            relations: None,
            ..FakeNode::default()
        });
        let application = backend.add(FakeNode {
            name: Some("Google Chrome".to_string()),
            children: vec![Some(frame)],
            ..FakeNode::default()
        });
        backend.desktop = Some(backend.add(FakeNode {
            children: vec![Some(application)],
            ..FakeNode::default()
        }));
        let selector = AXTreeSelector::from_types_and_pattern(
            AXTreeSelector::CHROME | AXTreeSelector::ACTIVE_TAB,
            "",
        );
        assert_eq!(find_accessible(&backend, &selector), None);
    }

    #[test]
    fn active_tab_is_none_when_the_relation_set_fails() {
        let mut backend = FakeBackend::default();
        let frame = backend.add(FakeNode {
            role: ATSPI_ROLE_FRAME,
            relation_error: true,
            ..FakeNode::default()
        });
        let application = backend.add(FakeNode {
            name: Some("Google Chrome".to_string()),
            children: vec![Some(frame)],
            ..FakeNode::default()
        });
        backend.desktop = Some(backend.add(FakeNode {
            children: vec![Some(application)],
            ..FakeNode::default()
        }));
        let selector = AXTreeSelector::from_types_and_pattern(
            AXTreeSelector::CHROME | AXTreeSelector::ACTIVE_TAB,
            "",
        );
        assert_eq!(find_accessible(&backend, &selector), None);
    }

    #[test]
    fn active_tab_is_none_when_the_role_fails() {
        let mut backend = FakeBackend::default();
        let child = backend.add(FakeNode {
            role_error: true,
            ..FakeNode::default()
        });
        let application = backend.add(FakeNode {
            name: Some("Google Chrome".to_string()),
            children: vec![Some(child)],
            ..FakeNode::default()
        });
        backend.desktop = Some(backend.add(FakeNode {
            children: vec![Some(application)],
            ..FakeNode::default()
        }));
        let selector = AXTreeSelector::from_types_and_pattern(
            AXTreeSelector::CHROME | AXTreeSelector::ACTIVE_TAB,
            "",
        );
        assert_eq!(find_accessible(&backend, &selector), None);
    }

    #[test]
    #[should_panic(expected = "CHECK(child) failed")]
    fn active_tab_panics_on_a_null_child() {
        let mut backend = FakeBackend::default();
        let application = backend.add(FakeNode {
            name: Some("Google Chrome".to_string()),
            children: vec![None],
            ..FakeNode::default()
        });
        backend.desktop = Some(backend.add(FakeNode {
            children: vec![Some(application)],
            ..FakeNode::default()
        }));
        let selector = AXTreeSelector::from_types_and_pattern(
            AXTreeSelector::CHROME | AXTreeSelector::ACTIVE_TAB,
            "",
        );
        let _ = find_accessible(&backend, &selector);
    }

    #[test]
    #[should_panic(expected = "CHECK(desktop) failed")]
    fn find_accessible_panics_without_a_desktop() {
        let backend = FakeBackend::default();
        let selector = AXTreeSelector::from_types_and_pattern(AXTreeSelector::CHROME, "");
        let _ = find_accessible(&backend, &selector);
    }

    #[test]
    fn find_accessible_skips_a_null_application() {
        let mut backend = FakeBackend::default();
        let chrome = backend.add(app("Google Chrome", 11));
        backend.desktop = Some(backend.add(FakeNode {
            children: vec![None, Some(chrome)],
            ..FakeNode::default()
        }));
        let selector = AXTreeSelector::from_types_and_pattern(AXTreeSelector::CHROME, "");
        assert_eq!(find_accessible(&backend, &selector), Some(chrome));
    }

    #[test]
    fn a_name_that_cannot_be_read_is_not_a_match() {
        let mut backend = FakeBackend::default();
        let broken = backend.add(FakeNode {
            name: Some("Google Chrome".to_string()),
            name_error: true,
            ..FakeNode::default()
        });
        let chrome = backend.add(app("Google Chrome", 11));
        backend.desktop = Some(backend.add(FakeNode {
            children: vec![Some(broken), Some(chrome)],
            ..FakeNode::default()
        }));
        let selector = AXTreeSelector::from_types_and_pattern(AXTreeSelector::CHROME, "");
        assert_eq!(find_accessible(&backend, &selector), Some(chrome));
    }

    #[test]
    fn a_pid_that_cannot_be_read_is_none() {
        let mut backend = FakeBackend::default();
        let broken = backend.add(FakeNode {
            pid_error: true,
            ..FakeNode::default()
        });
        let matching = backend.add(app("b", 42));
        backend.desktop = Some(backend.add(FakeNode {
            children: vec![Some(broken), Some(matching)],
            ..FakeNode::default()
        }));
        let selector = AXTreeSelector::from_widget(42);
        assert_eq!(find_accessible(&backend, &selector), None);
    }

    #[test]
    fn an_error_in_the_desktop_children_is_none() {
        let mut backend = FakeBackend::default();
        let chrome = backend.add(app("Google Chrome", 11));
        backend.desktop = Some(backend.add(FakeNode {
            children: vec![Some(chrome)],
            child_error_at: vec![0],
            ..FakeNode::default()
        }));
        let selector = AXTreeSelector::from_types_and_pattern(AXTreeSelector::CHROME, "");
        assert_eq!(find_accessible(&backend, &selector), None);
    }

    #[test]
    fn an_empty_selector_is_none() {
        let (backend, _) = desktop_with(vec![app("Google Chrome", 11)]);
        assert_eq!(find_accessible(&backend, &AXTreeSelector::default()), None);
    }

    #[test]
    fn dom_id_is_the_id_attribute() {
        let mut backend = FakeBackend::default();
        let node = backend.add(FakeNode {
            attributes: vec![
                ("class".to_string(), "button".to_string()),
                ("id".to_string(), "main".to_string()),
            ],
            ..FakeNode::default()
        });
        assert_eq!(get_dom_id(&backend, &node), "main");
    }

    #[test]
    fn dom_id_is_the_first_id_attribute() {
        let mut backend = FakeBackend::default();
        let node = backend.add(FakeNode {
            attributes: vec![
                ("id".to_string(), "first".to_string()),
                ("id".to_string(), "second".to_string()),
            ],
            ..FakeNode::default()
        });
        assert_eq!(get_dom_id(&backend, &node), "first");
    }

    #[test]
    fn dom_id_is_empty_without_an_id_or_on_error() {
        let mut backend = FakeBackend::default();
        let without_id = backend.add(FakeNode {
            attributes: vec![("class".to_string(), "x".to_string())],
            ..FakeNode::default()
        });
        let broken = backend.add(FakeNode {
            attributes: vec![("id".to_string(), "main".to_string())],
            attributes_error: true,
            ..FakeNode::default()
        });
        assert_eq!(get_dom_id(&backend, &without_id), "");
        assert_eq!(get_dom_id(&backend, &broken), "");
    }
}
