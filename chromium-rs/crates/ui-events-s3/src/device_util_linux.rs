// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/events/devices/device_util_linux.h` and `.cc`: finds the sysfs path and
//! the bus type of an input device.

use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use ui_events_s1::input_device::InputDeviceType;

/// `base::FilePath::BaseName()` on the bytes of a path.
fn base_name(path: &[u8]) -> Vec<u8> {
    let trimmed = strip_trailing_separators(path);
    match trimmed.iter().rposition(|&c| c == b'/') {
        // A lone separator is kept, as the C++ keeps it: the separator must not
        // be the last byte.
        Some(index) if index + 1 < trimmed.len() => trimmed[index + 1..].to_vec(),
        _ => trimmed.to_vec(),
    }
}

/// `base::FilePath::DirName()` on the bytes of a path.
fn dir_name(path: &[u8]) -> Vec<u8> {
    let trimmed = strip_trailing_separators(path);
    match trimmed.iter().rposition(|&c| c == b'/') {
        None => b".".to_vec(),
        Some(0) => b"/".to_vec(),
        Some(index) => strip_trailing_separators(&trimmed[..index]).to_vec(),
    }
}

/// Removes trailing slashes, but keeps a root path.
fn strip_trailing_separators(path: &[u8]) -> &[u8] {
    let mut end = path.len();
    while end > 1 && path[end - 1] == b'/' {
        end -= 1;
    }
    &path[..end]
}

/// `base::FilePath::Append()` of one component.
fn append(path: &[u8], component: &[u8]) -> Vec<u8> {
    let mut joined = path.to_vec();
    if !joined.is_empty() && !joined.ends_with(b"/") {
        joined.push(b'/');
    }
    joined.extend_from_slice(component);
    joined
}

/// `base::MakeAbsoluteFilePath()`: the resolved path, or an empty path if it
/// does not exist.
fn make_absolute_file_path(path: &[u8]) -> Vec<u8> {
    match std::fs::canonicalize(Path::new(std::ffi::OsStr::from_bytes(path))) {
        Ok(resolved) => resolved.into_os_string().into_vec(),
        Err(_) => Vec::new(),
    }
}

/// `ui::GetInputPathInSys()`: the sysfs path of the device node `path`.
pub fn get_input_path_in_sys(path: &Path) -> PathBuf {
    let sys = append(b"/sys/class/input", &base_name(path.as_os_str().as_bytes()));
    PathBuf::from(std::ffi::OsString::from_vec(make_absolute_file_path(&sys)))
}

/// `ui::GetInputDeviceTypeFromPath()`: the bus that the device is attached to.
/// Walks up the sysfs ancestors of the device.
pub fn get_input_device_type_from_path(path: &Path) -> InputDeviceType {
    let event_node = base_name(path.as_os_str().as_bytes());
    if event_node.is_empty() || !event_node.starts_with(b"event") {
        return InputDeviceType::INPUT_DEVICE_UNKNOWN;
    }

    let sysfs_path = get_input_path_in_sys(path);
    // Device does not exist.
    if sysfs_path.as_os_str().is_empty() {
        return InputDeviceType::INPUT_DEVICE_UNKNOWN;
    }

    // Check ancestor devices for a known bus attachment.
    let mut ancestor_path = sysfs_path.as_os_str().as_bytes().to_vec();
    while ancestor_path != b"/" {
        // Bluetooth LE devices are virtual "uhid" devices.
        if ancestor_path == b"/sys/devices/virtual/misc/uhid" {
            return InputDeviceType::INPUT_DEVICE_BLUETOOTH;
        }

        let subsystem_path = make_absolute_file_path(&append(&ancestor_path, b"subsystem"));
        if !subsystem_path.is_empty() {
            match subsystem_path.as_slice() {
                // Internal bus attachments.
                b"/sys/bus/pci" | b"/sys/bus/i2c" | b"/sys/bus/acpi" | b"/sys/bus/serio"
                | b"/sys/bus/platform" => return InputDeviceType::INPUT_DEVICE_INTERNAL,
                // External bus attachments.
                b"/sys/bus/usb" => return InputDeviceType::INPUT_DEVICE_USB,
                b"/sys/class/bluetooth" => return InputDeviceType::INPUT_DEVICE_BLUETOOTH,
                _ => {}
            }
        }

        ancestor_path = dir_name(&ancestor_path);
    }

    InputDeviceType::INPUT_DEVICE_UNKNOWN
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_and_dir_names() {
        assert_eq!(base_name(b"/dev/input/event3"), b"event3".to_vec());
        assert_eq!(base_name(b"/dev/input/event3/"), b"event3".to_vec());
        // `FilePath::BaseName()` keeps a lone separator.
        assert_eq!(base_name(b"/"), b"/".to_vec());
        assert_eq!(base_name(b"//"), b"/".to_vec());
        assert_eq!(base_name(b"sys"), b"sys".to_vec());
        assert_eq!(dir_name(b"/sys/bus/usb"), b"/sys/bus".to_vec());
        assert_eq!(dir_name(b"/sys"), b"/".to_vec());
        assert_eq!(dir_name(b"/"), b"/".to_vec());
        assert_eq!(dir_name(b"sys"), b".".to_vec());
    }

    #[test]
    fn path_without_event_prefix_is_unknown() {
        let path = Path::new("/dev/input/mouse0");
        assert_eq!(
            get_input_device_type_from_path(path),
            InputDeviceType::INPUT_DEVICE_UNKNOWN
        );
    }

    #[test]
    fn missing_device_is_unknown() {
        let path = Path::new("/dev/input/event99999");
        assert_eq!(
            get_input_device_type_from_path(path),
            InputDeviceType::INPUT_DEVICE_UNKNOWN
        );
    }
}
