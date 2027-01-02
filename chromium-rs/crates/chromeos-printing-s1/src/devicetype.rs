// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/constants/devicetype.h` and `devicetype.cc`.
//!
//! The C++ reads the command line of the current process and the system
//! information. Here the caller passes a [`CommandLine`] and a [`SysInfo`].

use chromium_base::command_line::CommandLine;
use chromium_base::strings::trim_ascii_whitespace;

/// The form factor of the device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceType {
    Chromebook,
    Chromebase,
    Chromebit,
    Chromebox,
    /// Unknown fallback device.
    Unknown,
}

/// Form factor names.
pub mod form_factor {
    pub const CLAMSHELL: &str = "CLAMSHELL";
}

/// The switch that sets the form factor, `--form-factor=...`.
const FORM_FACTOR_SWITCH: &str = "form-factor";
/// The key in the lsb-release file that holds the form factor.
const DEVICE_TYPE_KEY: &str = "DEVICETYPE";

/// The parts of `base::SysInfo` that the device type needs: the values of the
/// lsb-release file. The caller supplies them.
pub trait SysInfo {
    /// Returns the value of `key` in the lsb-release file, if it is there.
    fn lsb_release_value(&self, key: &str) -> Option<String>;
    /// Returns the board name from the lsb-release file, or an empty string.
    fn lsb_release_board(&self) -> String;
}

/// Returns the value of the form factor, e.g. CONVERTIBLE or CLAMSHELL.
pub fn get_form_factor(command_line: &CommandLine, sys: &dyn SysInfo) -> String {
    if command_line.has_switch(FORM_FACTOR_SWITCH) {
        return command_line.switch_value(FORM_FACTOR_SWITCH).to_owned();
    }
    sys.lsb_release_value(DEVICE_TYPE_KEY).unwrap_or_default()
}

/// Returns the current device type, e.g. Chromebook or Chromebox.
pub fn get_device_type(command_line: &CommandLine, sys: &dyn SysInfo) -> DeviceType {
    let value = get_form_factor(command_line, sys);
    // Most devices are Chromebooks, so we will also consider reference boards
    // as Chromebooks.
    match value.as_str() {
        "CHROMEBOOK" | "REFERENCE" | "CHROMESLATE" | "CLAMSHELL" | "CONVERTIBLE" | "DETACHABLE" => {
            DeviceType::Chromebook
        }
        "CHROMEBASE" => DeviceType::Chromebase,
        "CHROMEBIT" => DeviceType::Chromebit,
        "CHROMEBOX" => DeviceType::Chromebox,
        // The C++ logs an error for every other value, except "OTHER" (VMs).
        _ => DeviceType::Unknown,
    }
}

/// Returns true if the device supports subpixel font rendering.
pub fn device_supports_subpixel_font_rendering(sys: &dyn SysInfo) -> bool {
    let board = sys.lsb_release_board();
    // base::SplitString with TRIM_WHITESPACE and SPLIT_WANT_NONEMPTY.
    let first = board
        .split('-')
        .map(trim_ascii_whitespace)
        .find(|piece| !piece.is_empty());
    match first {
        None => true,
        Some(board_name) => {
            !(board_name.eq_ignore_ascii_case("trogdor")
                || board_name.eq_ignore_ascii_case("strongbad"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// A fake of the system information, read from "KEY=VALUE" lines like
    /// the lsb-release file.
    #[derive(Default)]
    struct FakeSysInfo {
        values: HashMap<String, String>,
    }

    impl FakeSysInfo {
        fn with_lsb_release(text: &str) -> Self {
            let values = text
                .lines()
                .filter_map(|line| line.split_once('='))
                .map(|(key, value)| (key.to_owned(), value.to_owned()))
                .collect();
            Self { values }
        }
    }

    impl SysInfo for FakeSysInfo {
        fn lsb_release_value(&self, key: &str) -> Option<String> {
            self.values.get(key).cloned()
        }

        fn lsb_release_board(&self) -> String {
            self.values
                .get("CHROMEOS_RELEASE_BOARD")
                .cloned()
                .unwrap_or_default()
        }
    }

    fn device_type_for(form_factor: &str) -> DeviceType {
        let line = CommandLine::from_argv(["", &format!("--form-factor={form_factor}")]);
        get_device_type(&line, &FakeSysInfo::default())
    }

    #[test]
    fn get_device_type_ash() {
        for form_factor in [
            "CHROMEBOOK",
            "CHROMESLATE",
            "CLAMSHELL",
            "CONVERTIBLE",
            "DETACHABLE",
        ] {
            assert_eq!(device_type_for(form_factor), DeviceType::Chromebook);
        }
        assert_eq!(device_type_for("CHROMEBASE"), DeviceType::Chromebase);
        assert_eq!(device_type_for("CHROMEBIT"), DeviceType::Chromebit);
        assert_eq!(device_type_for("CHROMEBOX"), DeviceType::Chromebox);
        assert_eq!(device_type_for("OTHER"), DeviceType::Unknown);
        let empty = CommandLine::from_argv(["", ""]);
        assert_eq!(
            get_device_type(&empty, &FakeSysInfo::default()),
            DeviceType::Unknown
        );
    }

    #[test]
    fn form_factor_falls_back_to_lsb_release() {
        let sys = FakeSysInfo::with_lsb_release("DEVICETYPE=CHROMEBOX\n");
        let empty = CommandLine::from_argv(["", ""]);
        assert_eq!(get_form_factor(&empty, &sys), "CHROMEBOX");
        assert_eq!(get_device_type(&empty, &sys), DeviceType::Chromebox);
        let switch = CommandLine::from_argv(["", "--form-factor=CLAMSHELL"]);
        assert_eq!(get_form_factor(&switch, &sys), "CLAMSHELL");
    }

    #[test]
    fn subpixel_font_rendering_by_board() {
        let check = |text: &str| {
            device_supports_subpixel_font_rendering(&FakeSysInfo::with_lsb_release(text))
        };
        assert!(!check("CHROMEOS_RELEASE_BOARD=trogdor\n"));
        assert!(!check("CHROMEOS_RELEASE_BOARD=trogdor-signed-mp-v2keys\n"));
        assert!(!check("CHROMEOS_RELEASE_BOARD=strongbad\n"));
        assert!(!check("CHROMEOS_RELEASE_BOARD=TROGDOR\n"));
        assert!(check("CHROMEOS_RELEASE_BOARD=eve\n"));
        assert!(check("CHROMEOS_RELEASE_BOARD=unknown\n"));
        assert!(check(""));
    }
}
