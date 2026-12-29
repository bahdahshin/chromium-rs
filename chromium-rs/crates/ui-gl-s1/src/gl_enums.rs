// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/gl_enums.h` and `ui/gl/gl_enums.cc`: names of GL enums, booleans and
//! errors, for logs and tests.

use crate::gl_enums_implementation_autogen::{ENUM_NAMES, ENUM_VALUES};

/// `GL_NONE`.
const GL_NONE: u32 = 0;

/// Names of GL values. The C++ class `GLEnums` has only static methods, so
/// they are free functions here, with the same names.
pub struct GlEnums;

impl GlEnums {
    /// Returns the name of the first GL enum with `value`, or the hex value
    /// with four digits, or eight when `value` needs more.
    pub fn get_string_enum(value: u32) -> String {
        for (&enum_value, &name) in ENUM_VALUES.iter().zip(ENUM_NAMES.iter()) {
            if value == enum_value {
                return name.to_owned();
            }
        }
        if value < 0x10000 {
            format!("0x{value:04x}")
        } else {
            format!("0x{value:08x}")
        }
    }

    /// Returns `GL_NONE` for zero, and otherwise the same as
    /// [`GlEnums::get_string_enum`].
    pub fn get_string_error(value: u32) -> String {
        if value == GL_NONE {
            return "GL_NONE".to_owned();
        }
        Self::get_string_enum(value)
    }

    /// Returns `GL_TRUE` for a non-zero value, and `GL_FALSE` otherwise.
    pub fn get_string_bool(value: u32) -> String {
        if value != 0 {
            "GL_TRUE".to_owned()
        } else {
            "GL_FALSE".to_owned()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The GL constants that the test uses, from the GL headers.
    const GL_TEXTURE_2D: u32 = 0x0DE1;
    const GL_RGBA: u32 = 0x1908;
    const GL_INVALID_ENUM: u32 = 0x0500;
    const GL_FALSE: u32 = 0;
    const GL_TRUE: u32 = 1;

    #[test]
    fn get_string() {
        // First, middle, and last entries in kEnumValues.
        assert_eq!(GlEnums::get_string_enum(0x00), "GL_CLOSE_PATH_NV");
        assert_eq!(GlEnums::get_string_enum(GL_TEXTURE_2D), "GL_TEXTURE_2D");
        assert_eq!(GlEnums::get_string_enum(GL_RGBA), "GL_RGBA");
        assert_eq!(
            GlEnums::get_string_enum(0xFFFF_FFFF),
            "GL_ALL_SHADER_BITS_EXT"
        );

        // Unknown values fall back to 4-digit or 8-digit hex.
        assert_eq!(GlEnums::get_string_enum(0xDEAD), "0xdead");
        assert_eq!(GlEnums::get_string_enum(0xDEAD_BEEF), "0xdeadbeef");

        assert_eq!(GlEnums::get_string_error(GL_NONE), "GL_NONE");
        assert_eq!(
            GlEnums::get_string_error(GL_INVALID_ENUM),
            "GL_INVALID_ENUM"
        );
        assert_eq!(GlEnums::get_string_bool(GL_FALSE), "GL_FALSE");
        assert_eq!(GlEnums::get_string_bool(GL_TRUE), "GL_TRUE");
    }
}
