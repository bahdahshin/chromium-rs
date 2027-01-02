// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/display/manager/display_id.h` and `.cc`: a display's port ID and its
//! EDID-based ID, and which of the two the display uses.

use std::fmt;

/// `display::kInvalidDisplayId`, from `ui/display/types/display_constants.h`.
pub const K_INVALID_DISPLAY_ID: i64 = -1;

/// `display::internal::DisplayId`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DisplayId {
    /// The ID of the port the display is connected to.
    pub port_id: i64,
    /// The ID that the display's EDID gives, if it has one.
    pub edid_display_id: i64,
    /// True when the display uses the EDID-based ID as its runtime ID.
    pub uses_edid_display_id: bool,
}

impl Default for DisplayId {
    /// The C++ default member values: both IDs are invalid and the EDID ID is
    /// used.
    fn default() -> Self {
        Self {
            port_id: K_INVALID_DISPLAY_ID,
            edid_display_id: K_INVALID_DISPLAY_ID,
            uses_edid_display_id: true,
        }
    }
}

impl DisplayId {
    /// `has_edid_display_id`: true when the EDID-based ID is known.
    pub fn has_edid_display_id(&self) -> bool {
        self.edid_display_id != K_INVALID_DISPLAY_ID
    }

    /// `runtime_id`: the EDID-based ID when it is known and used, else the
    /// port ID.
    pub fn runtime_id(&self) -> i64 {
        if self.has_edid_display_id() && self.uses_edid_display_id {
            self.edid_display_id
        } else {
            self.port_id
        }
    }

    /// `other_id`: the ID that is not the runtime ID, or the invalid ID when
    /// the EDID-based ID is not known.
    pub fn other_id(&self) -> i64 {
        if !self.has_edid_display_id() {
            return K_INVALID_DISPLAY_ID;
        }
        if self.uses_edid_display_id {
            self.port_id
        } else {
            self.edid_display_id
        }
    }
}

/// `operator<<` of `DisplayId`: `{port_id=..., edid_display_id=...,
/// uses_edid_display_id=...}`, where the flag is printed as 0 or 1.
impl fmt::Display for DisplayId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{{port_id={}, edid_display_id={}, uses_edid_display_id={}}}",
            self.port_id, self.edid_display_id, self.uses_edid_display_id as i32
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `kEdidBasedDisplayIdFlag`, which is `1 << 62`.
    const K_EDID_BASED_DISPLAY_ID_FLAG: i64 = 1i64 << 62;
    const K_PORT_ID: i64 = 2200000257;
    const K_EDID_DISPLAY_ID: i64 = K_EDID_BASED_DISPLAY_ID_FLAG | 0x123456789;

    #[test]
    fn runtime_id() {
        let port_only = DisplayId {
            port_id: K_PORT_ID,
            ..Default::default()
        };
        assert!(!port_only.has_edid_display_id());
        assert_eq!(port_only.runtime_id(), K_PORT_ID);
        let with_edid_display_id = DisplayId {
            port_id: K_PORT_ID,
            edid_display_id: K_EDID_DISPLAY_ID,
            ..Default::default()
        };
        assert!(with_edid_display_id.has_edid_display_id());
        assert_eq!(with_edid_display_id.runtime_id(), K_EDID_DISPLAY_ID);
        assert_eq!(DisplayId::default().runtime_id(), K_INVALID_DISPLAY_ID);
    }

    #[test]
    fn other_id() {
        let port_only = DisplayId {
            port_id: K_PORT_ID,
            ..Default::default()
        };
        assert_eq!(port_only.other_id(), K_INVALID_DISPLAY_ID);
        let uses_edid = DisplayId {
            port_id: K_PORT_ID,
            edid_display_id: K_EDID_DISPLAY_ID,
            ..Default::default()
        };
        assert_eq!(uses_edid.other_id(), K_PORT_ID);
        // The EDID-based display ID is known but not used.
        let unused_edid_display_id = DisplayId {
            port_id: K_PORT_ID,
            edid_display_id: K_EDID_DISPLAY_ID,
            uses_edid_display_id: false,
        };
        assert!(unused_edid_display_id.has_edid_display_id());
        assert_eq!(unused_edid_display_id.runtime_id(), K_PORT_ID);
        assert_eq!(unused_edid_display_id.other_id(), K_EDID_DISPLAY_ID);
    }

    #[test]
    fn print() {
        let id = DisplayId {
            port_id: 1,
            edid_display_id: 2,
            ..Default::default()
        };
        assert_eq!(
            id.to_string(),
            "{port_id=1, edid_display_id=2, uses_edid_display_id=1}"
        );
    }
}
