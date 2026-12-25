// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/bitrate.h` and `.cc`.

/// Indicates whether constant bitrate (CBR), variable bitrate (VBR), or
/// external rate control should be used for encoding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Constant,
    Variable,
    External,
}

/// `Bitrate`: the bitrate of an encoder. The C++ class has the fields
/// `mode_`, `target_bps_` and `peak_bps_`, and it is compared field by field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bitrate {
    mode: Mode,
    target_bps: u32,
    peak_bps: u32,
}

impl Default for Bitrate {
    /// The C++ default constructor, which creates an invalid constant bitrate
    /// with the target and the peak both 0. Prefer `Bitrate::constant_bitrate`.
    fn default() -> Self {
        Self {
            mode: Mode::Constant,
            target_bps: 0,
            peak_bps: 0,
        }
    }
}

impl Bitrate {
    /// A constant bitrate of `target_bps` bits per second.
    ///
    /// The C++ overloads for `int` and 64-bit values are deleted. Here the
    /// argument is always `u32`, so the caller converts it first.
    pub const fn constant_bitrate(target_bps: u32) -> Self {
        Self {
            mode: Mode::Constant,
            target_bps,
            peak_bps: 0,
        }
    }

    /// A variable bitrate with the target and the peak in bits per second.
    /// The peak must be at least the target, which is checked in debug builds
    /// only (C++ `DCHECK_GE`).
    pub fn variable_bitrate(target_bps: u32, peak_bps: u32) -> Self {
        debug_assert!(peak_bps >= target_bps);
        Self {
            mode: Mode::Variable,
            target_bps,
            peak_bps,
        }
    }

    /// External rate control. The rates are 0.
    pub const fn external_rate_control() -> Self {
        Self {
            mode: Mode::External,
            target_bps: 0,
            peak_bps: 0,
        }
    }

    /// The bitrate mode.
    pub const fn mode(&self) -> Mode {
        self.mode
    }

    /// The target bitrate in bits per second.
    pub const fn target_bps(&self) -> u32 {
        self.target_bps
    }

    /// The peak bitrate in bits per second. Returns 0 if the mode is
    /// `Mode::Constant`. In debug builds, checks that this holds exactly for
    /// the constant mode (C++ `DCHECK_EQ`).
    pub fn peak_bps(&self) -> u32 {
        debug_assert_eq!(self.mode == Mode::Constant, self.peak_bps == 0);
        self.peak_bps
    }

    /// The text form, as the C++ `ToString` writes it.
    ///
    /// The C++ code prints the unsigned values with `%d`, so a value of 2^31
    /// or more prints as a negative number. This port does the same.
    pub fn to_string_form(&self) -> String {
        match self.mode {
            Mode::Constant => format!("CBR: {} bps", self.target_bps as i32),
            Mode::Variable => format!(
                "VBR: target {} bps, peak {} bps",
                self.target_bps as i32, self.peak_bps as i32
            ),
            Mode::External => String::from("External"),
        }
    }
}

// The tests are in `bitrate_tests.rs`.
#[cfg(test)]
#[path = "bitrate_tests.rs"]
mod tests;
