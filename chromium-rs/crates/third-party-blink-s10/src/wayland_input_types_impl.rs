// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/wayland/wayland_input_types_impl.h`.
//!
//! The header maps `ui::TextInputFlags` to the flags of the
//! `zcr_extended_text_input_v1` protocol. Those values are generated from the
//! protocol XML at build time and are not in the source tree, so the mapping
//! is the trait [`ZcrExtendedTextInputFlags`], which the caller supplies.
//!
//! The header also has the macro lists `MAP_TYPES` and `MAP_MODES`. No
//! function of this header uses them, so they are not ported here.

/// `ui::TextInputFlags` on Linux and ChromeOS. The two `HAVE_*_FOCUSABLE_ELEMENT`
/// flags exist only on iOS and are left out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextInputFlags {
    None,
    AutocompleteOn,
    AutocompleteOff,
    AutocorrectOn,
    AutocorrectOff,
    SpellcheckOn,
    SpellcheckOff,
    AutocapitalizeNone,
    AutocapitalizeCharacters,
    AutocapitalizeWords,
    AutocapitalizeSentences,
    HasBeenPassword,
    Vertical,
    HasBeenCustomPassword,
}

/// `kAllTextInputFlags`: every flag of the `MAP_FLAGS` list, in its order.
pub const ALL_TEXT_INPUT_FLAGS: [TextInputFlags; 14] = [
    TextInputFlags::None,
    TextInputFlags::AutocompleteOn,
    TextInputFlags::AutocompleteOff,
    TextInputFlags::AutocorrectOn,
    TextInputFlags::AutocorrectOff,
    TextInputFlags::SpellcheckOn,
    TextInputFlags::SpellcheckOff,
    TextInputFlags::AutocapitalizeNone,
    TextInputFlags::AutocapitalizeCharacters,
    TextInputFlags::AutocapitalizeWords,
    TextInputFlags::AutocapitalizeSentences,
    TextInputFlags::HasBeenPassword,
    TextInputFlags::Vertical,
    TextInputFlags::HasBeenCustomPassword,
];

/// The `ZCR_EXTENDED_TEXT_INPUT_V1_INPUT_FLAGS_*` values of the protocol. Each
/// implementation gives the value of one flag; the values are not written here.
pub trait ZcrExtendedTextInputFlags {
    /// The protocol value of `flag`, the `ZCR_EXTENDED_TEXT_INPUT_V1_INPUT_FLAGS_`
    /// constant with the same name.
    fn protocol_value(&self, flag: TextInputFlags) -> u32;
}

/// `ConvertFromTextInputFlag`: the protocol value of `flag`.
pub fn convert_from_text_input_flag(
    protocol: &impl ZcrExtendedTextInputFlags,
    flag: TextInputFlags,
) -> u32 {
    protocol.protocol_value(flag)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Gives each flag its position in `ALL_TEXT_INPUT_FLAGS` and records the
    /// flags it is asked for.
    #[derive(Default)]
    struct Positions {
        asked: RefCell<Vec<TextInputFlags>>,
    }

    impl ZcrExtendedTextInputFlags for Positions {
        fn protocol_value(&self, flag: TextInputFlags) -> u32 {
            self.asked.borrow_mut().push(flag);
            ALL_TEXT_INPUT_FLAGS
                .iter()
                .position(|&f| f == flag)
                .map_or(u32::MAX, |p| p as u32)
        }
    }

    #[test]
    fn all_flags_are_listed_in_the_order_of_the_header() {
        assert_eq!(14, ALL_TEXT_INPUT_FLAGS.len());
        assert_eq!(TextInputFlags::None, ALL_TEXT_INPUT_FLAGS[0]);
        assert_eq!(TextInputFlags::AutocompleteOn, ALL_TEXT_INPUT_FLAGS[1]);
        assert_eq!(TextInputFlags::Vertical, ALL_TEXT_INPUT_FLAGS[12]);
        assert_eq!(
            TextInputFlags::HasBeenCustomPassword,
            ALL_TEXT_INPUT_FLAGS[13]
        );
    }

    #[test]
    fn each_flag_converts_through_the_protocol_values() {
        let protocol = Positions::default();
        for (i, flag) in ALL_TEXT_INPUT_FLAGS.iter().enumerate() {
            assert_eq!(i as u32, convert_from_text_input_flag(&protocol, *flag));
        }
        assert_eq!(ALL_TEXT_INPUT_FLAGS.to_vec(), *protocol.asked.borrow());
    }
}
