// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/events/ozone/layout/xkb/xkb_modifier_converter.h` and `.cc`: converts
//! between XKB modifier masks, XKB modifier names and `ui::EventFlags`.
//!
//! libxkbcommon is not in the tree, so the keymap is a trait,
//! [`XkbKeymap`], with the two calls that the converter makes.

use ui_events_s1::event_constants::{
    EF_ALTGR_DOWN, EF_ALT_DOWN, EF_CAPS_LOCK_ON, EF_COMMAND_DOWN, EF_CONTROL_DOWN, EF_MOD3_DOWN,
    EF_NUM_LOCK_ON, EF_SHIFT_DOWN,
};

/// `XKB_MOD_NAME_SHIFT`.
pub const XKB_MOD_NAME_SHIFT: &str = "Shift";
/// `XKB_MOD_NAME_CAPS`.
pub const XKB_MOD_NAME_CAPS: &str = "Lock";
/// `XKB_MOD_NAME_CTRL`.
pub const XKB_MOD_NAME_CTRL: &str = "Control";
/// `XKB_MOD_NAME_ALT`.
pub const XKB_MOD_NAME_ALT: &str = "Mod1";
/// `XKB_MOD_NAME_NUM`.
pub const XKB_MOD_NAME_NUM: &str = "Mod2";
/// `XKB_MOD_NAME_LOGO`.
pub const XKB_MOD_NAME_LOGO: &str = "Mod4";

/// The modifiers of a keymap, as `xkb_keymap_num_mods` and
/// `xkb_keymap_mod_get_name` give them.
pub trait XkbKeymap {
    /// `xkb_keymap_num_mods()`.
    fn num_mods(&self) -> u32;

    /// `xkb_keymap_mod_get_name()`. `None` for a name that the keymap does not
    /// have.
    fn mod_get_name(&self, index: u32) -> Option<&str>;
}

/// Mapping from `ui::EventFlags` to XKB modifier names.
const FLAGS: [(i32, &str); 8] = [
    (EF_SHIFT_DOWN, XKB_MOD_NAME_SHIFT),
    (EF_CONTROL_DOWN, XKB_MOD_NAME_CTRL),
    (EF_ALT_DOWN, XKB_MOD_NAME_ALT),
    (EF_COMMAND_DOWN, XKB_MOD_NAME_LOGO),
    (EF_ALTGR_DOWN, "Mod5"),
    (EF_MOD3_DOWN, "Mod3"),
    (EF_CAPS_LOCK_ON, XKB_MOD_NAME_CAPS),
    (EF_NUM_LOCK_ON, XKB_MOD_NAME_NUM),
];

/// `ui::XkbModifierConverter`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XkbModifierConverter {
    /// The modifier names in the order of the bits. The position of a name is
    /// its bit.
    names: Vec<String>,
}

impl XkbModifierConverter {
    /// `XkbModifierConverter(std::vector<std::string> names)`. The names are
    /// in the order of the bits, so that `{SHIFT, CAPS}` makes the least
    /// significant bit SHIFT and the next bit CAPS.
    pub fn new(names: Vec<String>) -> Self {
        Self { names }
    }

    /// `CreateFromKeymap()`: the names of the modifiers of `keymap`.
    ///
    /// # Panics
    ///
    /// If the keymap has no name for one of its modifiers. This is the
    /// `CHECK(name)` of the C++ code.
    pub fn create_from_keymap(keymap: &dyn XkbKeymap) -> Self {
        let num_mods = keymap.num_mods();
        let mut names = Vec::with_capacity(usize::try_from(num_mods).unwrap_or(0));
        for index in 0..num_mods {
            let Some(name) = keymap.mod_get_name(index) else {
                panic!("the keymap has no name for modifier {index}");
            };
            names.push(name.to_owned());
        }
        Self { names }
    }

    /// `MaskFromNames()`: the bit-or of the masks of `names`.
    pub fn mask_from_names(&self, names: &[&str]) -> u32 {
        names
            .iter()
            .fold(0, |mask, name| mask | self.mask_from_name(name))
    }

    /// `MaskFromUiFlags()`: the mask of the modifier flags in `flags`. Other
    /// bits are ignored.
    pub fn mask_from_ui_flags(&self, flags: i32) -> u32 {
        FLAGS
            .iter()
            .filter(|(ui_flag, _)| flags & ui_flag != 0)
            .fold(0, |mask, (_, name)| mask | self.mask_from_name(name))
    }

    /// `UiFlagsFromMask()`: the modifier flags of `mask`. Unknown bits are
    /// ignored.
    pub fn ui_flags_from_mask(&self, mask: u32) -> i32 {
        FLAGS
            .iter()
            .filter(|(_, name)| mask & self.mask_from_name(name) != 0)
            .fold(0, |flags, (ui_flag, _)| flags | ui_flag)
    }

    /// `MaskFromName()`: the bit of the name, or 0 if the name is not known.
    fn mask_from_name(&self, name: &str) -> u32 {
        match self.names.iter().position(|known| known == name) {
            Some(index) => u32::try_from(index)
                .ok()
                .and_then(|bit| 1u32.checked_shl(bit))
                .unwrap_or(0),
            None => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A keymap with the modifier names in the bit order of the X protocol
    /// (Shift, Lock, Control, Mod1 to Mod5). The order was not compared with
    /// libxkbcommon, which is not in the tree. The real keymap is not loaded.
    struct FakeKeymap(Vec<&'static str>);

    impl XkbKeymap for FakeKeymap {
        fn num_mods(&self) -> u32 {
            u32::try_from(self.0.len()).unwrap_or(u32::MAX)
        }

        fn mod_get_name(&self, index: u32) -> Option<&str> {
            self.0.get(usize::try_from(index).ok()?).copied()
        }
    }

    #[test]
    fn basic() {
        let converter = XkbModifierConverter::new(vec![
            XKB_MOD_NAME_SHIFT.to_owned(),
            XKB_MOD_NAME_CAPS.to_owned(),
        ]);

        // Conversion from ui::EventFlags to xkb_mod_mask_t.
        assert_eq!(converter.mask_from_ui_flags(EF_SHIFT_DOWN), 1);
        assert_eq!(converter.mask_from_ui_flags(EF_CAPS_LOCK_ON), 2);
        // Bit-or mask is returned for bit-or ui::EventFlags.
        assert_eq!(
            converter.mask_from_ui_flags(EF_SHIFT_DOWN | EF_CAPS_LOCK_ON),
            3
        );
        // Unknown ui::EventFlags are ignored.
        assert_eq!(
            converter.mask_from_ui_flags(ui_events_s1::event_constants::EF_LEFT_MOUSE_BUTTON),
            0
        );
        assert_eq!(
            converter.mask_from_ui_flags(
                EF_SHIFT_DOWN | ui_events_s1::event_constants::EF_LEFT_MOUSE_BUTTON
            ),
            1
        );

        // Conversion from xkb_mod_mask_t to ui::EventFlags.
        assert_eq!(converter.ui_flags_from_mask(1), EF_SHIFT_DOWN);
        assert_eq!(converter.ui_flags_from_mask(2), EF_CAPS_LOCK_ON);
        // Bit-or ui::EventFlags is returned for bit-or mask.
        assert_eq!(
            converter.ui_flags_from_mask(3),
            EF_SHIFT_DOWN | EF_CAPS_LOCK_ON
        );
        // Unknown mask is ignored.
        assert_eq!(converter.ui_flags_from_mask(8), 0);
        assert_eq!(converter.ui_flags_from_mask(9), EF_SHIFT_DOWN);

        // Look up by names.
        assert_eq!(converter.mask_from_names(&[]), 0);
        assert_eq!(converter.mask_from_names(&[XKB_MOD_NAME_SHIFT]), 1);
        assert_eq!(converter.mask_from_names(&[XKB_MOD_NAME_CAPS]), 2);
        assert_eq!(
            converter.mask_from_names(&[XKB_MOD_NAME_SHIFT, XKB_MOD_NAME_CAPS]),
            3
        );
        // Unknown is ignored.
        assert_eq!(converter.mask_from_names(&[XKB_MOD_NAME_NUM]), 0);
    }

    #[test]
    fn from_keymap() {
        let keymap = FakeKeymap(vec![
            "Shift", "Lock", "Control", "Mod1", "Mod2", "Mod3", "Mod4", "Mod5",
        ]);
        let converter = XkbModifierConverter::create_from_keymap(&keymap);

        // Making sure the data is consistent with X.h.
        assert_eq!(converter.mask_from_ui_flags(EF_SHIFT_DOWN), 1 << 0);
        assert_eq!(converter.mask_from_ui_flags(EF_CAPS_LOCK_ON), 1 << 1);
        assert_eq!(converter.mask_from_ui_flags(EF_CONTROL_DOWN), 1 << 2);
        assert_eq!(converter.mask_from_ui_flags(EF_ALT_DOWN), 1 << 3);
        assert_eq!(converter.mask_from_ui_flags(EF_NUM_LOCK_ON), 1 << 4);
        assert_eq!(converter.mask_from_ui_flags(EF_MOD3_DOWN), 1 << 5);
        assert_eq!(converter.mask_from_ui_flags(EF_COMMAND_DOWN), 1 << 6);
        assert_eq!(converter.mask_from_ui_flags(EF_ALTGR_DOWN), 1 << 7);
    }

    #[test]
    #[should_panic(expected = "no name")]
    fn keymap_without_a_name_panics() {
        struct Short;
        impl XkbKeymap for Short {
            fn num_mods(&self) -> u32 {
                2
            }
            fn mod_get_name(&self, _index: u32) -> Option<&str> {
                None
            }
        }
        XkbModifierConverter::create_from_keymap(&Short);
    }
}
