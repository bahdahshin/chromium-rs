// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/system/palette/palette_ids.{h,cc}`.

/// Palette tools are grouped into categories. Each tool corresponds to exactly
/// one group, and at most one tool can be active per group.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PaletteGroup {
    /// Actions the user wants to do, such as taking a screenshot.
    Action,
    /// Modes that change OS behavior, such as a laser pointer instead of a
    /// cursor.
    Mode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PaletteToolId {
    None,
    CreateNote,
    LaserPointer,
    Magnify,
    EnterCaptureMode,
}

/// Usage of each pen palette option. This enum backs an UMA histogram and is
/// append-only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PaletteTrayOptions {
    PaletteClosedNoAction = 0,
    PaletteSettingsButton,
    PaletteHelpButton,
    PaletteCaptureRegion,
    PaletteCaptureScreen,
    PaletteNewNote,
    PaletteMagnify,
    PaletteLaserPointer,
    PaletteMetalayer,
    PaletteEnterCaptureMode,
    /// `PALETTE_OPTIONS_COUNT` in C++: the number of options, and the result
    /// for [`PaletteToolId::None`].
    PaletteOptionsCount,
}

/// Type of palette mode cancellation. This enum backs an UMA histogram and is
/// append-only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PaletteModeCancelType {
    PaletteModeLaserPointerCancelled = 0,
    PaletteModeLaserPointerSwitched,
    PaletteModeMagnifyCancelled,
    PaletteModeMagnifySwitched,
    /// `PALETTE_MODE_CANCEL_TYPE_COUNT` in C++: the result for tools that have
    /// no cancellation type.
    PaletteModeCancelTypeCount,
}

/// Type of palette option invocation method.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PaletteInvocationMethod {
    Menu,
    Shortcut,
}

/// Converts a [`PaletteToolId`] to a [`PaletteTrayOptions`].
pub fn palette_tool_id_to_palette_tray_options(tool_id: PaletteToolId) -> PaletteTrayOptions {
    match tool_id {
        PaletteToolId::None => PaletteTrayOptions::PaletteOptionsCount,
        PaletteToolId::CreateNote => PaletteTrayOptions::PaletteNewNote,
        PaletteToolId::LaserPointer => PaletteTrayOptions::PaletteLaserPointer,
        PaletteToolId::Magnify => PaletteTrayOptions::PaletteMagnify,
        PaletteToolId::EnterCaptureMode => PaletteTrayOptions::PaletteEnterCaptureMode,
    }
}

/// Converts a [`PaletteToolId`] to a [`PaletteModeCancelType`].
pub fn palette_tool_id_to_palette_mode_cancel_type(
    tool_id: PaletteToolId,
    is_switched: bool,
) -> PaletteModeCancelType {
    match (tool_id, is_switched) {
        (PaletteToolId::LaserPointer, true) => {
            PaletteModeCancelType::PaletteModeLaserPointerSwitched
        }
        (PaletteToolId::LaserPointer, false) => {
            PaletteModeCancelType::PaletteModeLaserPointerCancelled
        }
        (PaletteToolId::Magnify, true) => PaletteModeCancelType::PaletteModeMagnifySwitched,
        (PaletteToolId::Magnify, false) => PaletteModeCancelType::PaletteModeMagnifyCancelled,
        _ => PaletteModeCancelType::PaletteModeCancelTypeCount,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_id_to_tray_options() {
        assert_eq!(
            palette_tool_id_to_palette_tray_options(PaletteToolId::None),
            PaletteTrayOptions::PaletteOptionsCount
        );
        assert_eq!(
            palette_tool_id_to_palette_tray_options(PaletteToolId::CreateNote),
            PaletteTrayOptions::PaletteNewNote
        );
        assert_eq!(
            palette_tool_id_to_palette_tray_options(PaletteToolId::LaserPointer),
            PaletteTrayOptions::PaletteLaserPointer
        );
        assert_eq!(
            palette_tool_id_to_palette_tray_options(PaletteToolId::Magnify),
            PaletteTrayOptions::PaletteMagnify
        );
        assert_eq!(
            palette_tool_id_to_palette_tray_options(PaletteToolId::EnterCaptureMode),
            PaletteTrayOptions::PaletteEnterCaptureMode
        );
    }

    #[test]
    fn tool_id_to_mode_cancel_type() {
        assert_eq!(
            palette_tool_id_to_palette_mode_cancel_type(PaletteToolId::LaserPointer, false),
            PaletteModeCancelType::PaletteModeLaserPointerCancelled
        );
        assert_eq!(
            palette_tool_id_to_palette_mode_cancel_type(PaletteToolId::LaserPointer, true),
            PaletteModeCancelType::PaletteModeLaserPointerSwitched
        );
        assert_eq!(
            palette_tool_id_to_palette_mode_cancel_type(PaletteToolId::Magnify, false),
            PaletteModeCancelType::PaletteModeMagnifyCancelled
        );
        assert_eq!(
            palette_tool_id_to_palette_mode_cancel_type(PaletteToolId::Magnify, true),
            PaletteModeCancelType::PaletteModeMagnifySwitched
        );
        assert_eq!(
            palette_tool_id_to_palette_mode_cancel_type(PaletteToolId::CreateNote, true),
            PaletteModeCancelType::PaletteModeCancelTypeCount
        );
        assert_eq!(
            palette_tool_id_to_palette_mode_cancel_type(PaletteToolId::None, false),
            PaletteModeCancelType::PaletteModeCancelTypeCount
        );
    }
}
