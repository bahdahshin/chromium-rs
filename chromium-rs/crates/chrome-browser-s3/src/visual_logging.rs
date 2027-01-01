// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/devtools/visual_logging.h` and `.cc`: the records
//! of visual logging. A field that the C++ sets to -1 by default is -1 here.

/// `VisualElementImpression`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VisualElementImpression {
    pub id: i64,
    pub r#type: i32,
    pub parent: i64,
    pub context: i32,
    pub width: i32,
    pub height: i32,
}

impl Default for VisualElementImpression {
    fn default() -> Self {
        Self {
            id: -1,
            r#type: -1,
            parent: -1,
            context: -1,
            width: -1,
            height: -1,
        }
    }
}

/// `ImpressionEvent`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImpressionEvent {
    pub impressions: Vec<VisualElementImpression>,
}

/// `ResizeEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResizeEvent {
    pub veid: i64,
    pub width: i32,
    pub height: i32,
}

impl Default for ResizeEvent {
    fn default() -> Self {
        Self {
            veid: -1,
            width: -1,
            height: -1,
        }
    }
}

/// `ClickEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClickEvent {
    pub veid: i64,
    pub mouse_button: i32,
    pub context: i32,
    pub double_click: i32,
}

impl Default for ClickEvent {
    fn default() -> Self {
        Self {
            veid: -1,
            mouse_button: -1,
            context: -1,
            double_click: -1,
        }
    }
}

/// `HoverEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HoverEvent {
    pub veid: i64,
    pub time: i32,
    pub context: i32,
}

impl Default for HoverEvent {
    fn default() -> Self {
        Self {
            veid: -1,
            time: -1,
            context: -1,
        }
    }
}

/// `DragEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DragEvent {
    pub veid: i64,
    pub distance: i32,
    pub context: i32,
}

impl Default for DragEvent {
    fn default() -> Self {
        Self {
            veid: -1,
            distance: -1,
            context: -1,
        }
    }
}

/// `ChangeEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChangeEvent {
    pub veid: i64,
    pub context: i32,
}

impl Default for ChangeEvent {
    fn default() -> Self {
        Self {
            veid: -1,
            context: -1,
        }
    }
}

/// `KeyDownEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyDownEvent {
    pub veid: i64,
    pub context: i32,
}

impl Default for KeyDownEvent {
    fn default() -> Self {
        Self {
            veid: -1,
            context: -1,
        }
    }
}

/// `SettingAccessEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SettingAccessEvent {
    pub name: i32,
    pub numeric_value: i32,
    pub string_value: i32,
}

impl Default for SettingAccessEvent {
    fn default() -> Self {
        Self {
            name: -1,
            numeric_value: -1,
            string_value: -1,
        }
    }
}

/// `FunctionCallEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FunctionCallEvent {
    pub name: i32,
    pub context: i32,
}

impl Default for FunctionCallEvent {
    fn default() -> Self {
        Self {
            name: -1,
            context: -1,
        }
    }
}

/// `SessionTags`: flags for a session, as bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum SessionTag {
    UserSignedIn = 1 << 0,
    DevToolsGetAiEnterprisePolicyDisabled = 1 << 1,
    DevToolsGetAiEnterprisePolicyAllowWithoutLogging = 1 << 2,
    DevToolsRemoteDebuggingDisabled = 1 << 3,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_minus_one() {
        let impression = VisualElementImpression::default();
        assert_eq!(impression.id, -1);
        assert_eq!(impression.r#type, -1);
        assert_eq!(ResizeEvent::default().veid, -1);
        assert_eq!(ClickEvent::default().double_click, -1);
        assert!(ImpressionEvent::default().impressions.is_empty());
    }

    #[test]
    fn session_tags_are_bits() {
        assert_eq!(SessionTag::UserSignedIn as u32, 1);
        assert_eq!(SessionTag::DevToolsRemoteDebuggingDisabled as u32, 8);
    }
}
