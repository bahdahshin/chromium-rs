// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/system/cpu_temperature_reader.h` and `.cc`.
//!
//! Reads CPU temperatures from sysfs hwmon. The directory is read with
//! `std::fs`. The labels are bytes, as in the C++ `std::string`.

use chromium_base::strings::{match_pattern, string_to_int};
use std::cmp::Ordering;
use std::ffi::OsString;
use std::fs;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

/// The location we read our CPU temperature and channel label from.
const DEFAULT_HWMON_DIR: &str = "/sys/class/hwmon/";
const DEVICE_DIR: &str = "device";
const HWMON_DIRECTORY_PATTERN: &str = "hwmon*";
const CPU_TEMP_FILE_PATTERN: &str = "temp*_input";

/// The six ASCII characters that `base::TrimWhitespaceASCII` removes.
fn is_ascii_whitespace_byte(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

/// Contains info from a CPU temperature sensor.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CpuTemperatureInfo {
    /// The temperature read by a CPU temperature sensor in degrees Celsius.
    pub temp_celsius: f64,
    /// The name of the CPU temperature zone monitored by this sensor. Used to
    /// identify the source of each temperature reading. Taken from sysfs
    /// "name" or "label" field, if it exists.
    pub label: Vec<u8>,
}

impl CpuTemperatureInfo {
    /// `operator<`: compares the label, then the temperature, like
    /// `std::make_pair(label, temp_celsius)`.
    pub fn less_than(&self, other: &Self) -> bool {
        match self.label.cmp(&other.label) {
            Ordering::Less => true,
            Ordering::Greater => false,
            Ordering::Equal => self.temp_celsius < other.temp_celsius,
        }
    }
}

impl PartialOrd for CpuTemperatureInfo {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        if self.label != other.label {
            return Some(self.label.cmp(&other.label));
        }
        self.temp_celsius.partial_cmp(&other.temp_celsius)
    }
}

/// Used to read CPU temperature info from sysfs hwmon.
#[derive(Debug)]
pub struct CpuTemperatureReader {
    /// Sysfs hwmon directory path.
    hwmon_dir: PathBuf,
}

impl Default for CpuTemperatureReader {
    fn default() -> Self {
        Self::new()
    }
}

impl CpuTemperatureReader {
    pub fn new() -> Self {
        Self {
            hwmon_dir: PathBuf::from(DEFAULT_HWMON_DIR),
        }
    }

    pub fn set_hwmon_dir_for_test(&mut self, dir: &Path) {
        self.hwmon_dir = dir.to_path_buf();
    }

    /// Reads temperature from each thermal sensor of the CPU. Returns a vector
    /// containing a reading from each sensor. This is a blocking function that
    /// should be run on a thread that allows blocking operations.
    pub fn get_cpu_temperatures(&self) -> Vec<CpuTemperatureInfo> {
        let mut result = Vec::new();
        // Get directories /sys/class/hwmon/hwmon*.
        for hwmon_path in enumerate(&self.hwmon_dir, true, HWMON_DIRECTORY_PATTERN) {
            // Get temp*_input files in hwmon*/ and hwmon*/device/. A survey of
            // DUTs suggests that temp values are contained in hwmon*/device on
            // kernel 3.14 and earlier and directly in hwmon*/ in kernel 3.18
            // and later. When no device subdirectory is present, the temp
            // values are always contained directly within the hwmon directory.
            read_temperatures_from_directory(&hwmon_path, &mut result);
            let device_path = hwmon_path.join(DEVICE_DIR);
            if device_path.exists() {
                read_temperatures_from_directory(&device_path, &mut result);
            }
        }
        result
    }
}

/// Lists the entries of `dir` whose name matches `pattern` and that are
/// directories (`want_dirs`) or files. Like `base::FileEnumerator` without
/// recursion. The order is the order of the directory, as in C++.
fn enumerate(dir: &Path, want_dirs: bool, pattern: &str) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter(|entry| match_pattern(entry.file_name().as_bytes(), pattern))
        .map(|entry| entry.path())
        .filter(|path| path.metadata().is_ok_and(|meta| meta.is_dir() == want_dirs))
        .collect()
}

/// Reads the file at `path` and removes the whitespace at its end. Returns
/// `None` when the file cannot be read.
fn read_file_contents_and_trim_whitespace(path: &Path) -> Option<Vec<u8>> {
    let mut contents = fs::read(path).ok()?;
    while contents
        .last()
        .is_some_and(|&byte| is_ascii_whitespace_byte(byte))
    {
        contents.pop();
    }
    Some(contents)
}

/// Reads the temperature as degrees Celsius from the file at `path`, which
/// holds the temperature in millidegrees Celsius. Returns `None` when the file
/// cannot be read, or its contents are not an unsigned 32-bit integer.
fn read_temperature_from_path(path: &Path) -> Option<f64> {
    let contents = read_file_contents_and_trim_whitespace(path)?;
    let text = std::str::from_utf8(&contents).ok()?;
    let temperature: u32 = string_to_int(text)?;
    Some(f64::from(temperature) / 1000.0)
}

/// Gets the label describing this temperature. Uses the file "temp*_label" if
/// it is present, or falls back on the file "name" or `label_path`.
fn get_label_from_path(label_path: &Path) -> Vec<u8> {
    if label_path.exists() {
        if let Some(label) = read_file_contents_and_trim_whitespace(label_path) {
            if !label.is_empty() {
                return label;
            }
        }
    }
    let name_path = label_path.parent().unwrap_or(Path::new("")).join("name");
    if name_path.exists() {
        if let Some(label) = read_file_contents_and_trim_whitespace(&name_path) {
            if !label.is_empty() {
                return label;
            }
        }
    }
    label_path.as_os_str().as_bytes().to_vec()
}

/// Replaces every "input" in `bytes` with "label", from the start, like
/// `base::ReplaceSubstringsAfterOffset(&s, 0, "input", "label")`.
fn replace_input_with_label(bytes: &[u8]) -> Vec<u8> {
    const FROM: &[u8] = b"input";
    const TO: &[u8] = b"label";
    let mut out = Vec::with_capacity(bytes.len());
    let mut rest = bytes;
    while let Some(position) = rest.windows(FROM.len()).position(|window| window == FROM) {
        out.extend_from_slice(&rest[..position]);
        out.extend_from_slice(TO);
        rest = &rest[position + FROM.len()..];
    }
    out.extend_from_slice(rest);
    out
}

fn read_temperatures_from_directory(hwmon_path: &Path, result: &mut Vec<CpuTemperatureInfo>) {
    for temperature_path in enumerate(hwmon_path, false, CPU_TEMP_FILE_PATTERN) {
        let Some(temp_celsius) = read_temperature_from_path(&temperature_path) else {
            // The C++ logs a warning here (DLOG).
            continue;
        };
        // Get appropriate temp*_label file.
        let label_path = PathBuf::from(OsString::from_vec(replace_input_with_label(
            temperature_path.as_os_str().as_bytes(),
        )));
        result.push(CpuTemperatureInfo {
            temp_celsius,
            label: get_label_from_path(&label_path),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};

    /// A temporary directory, removed when dropped. Like `base::ScopedTempDir`.
    struct ScopedTempDir {
        path: PathBuf,
    }

    impl ScopedTempDir {
        fn new() -> Self {
            static COUNTER: AtomicUsize = AtomicUsize::new(0);
            let path = std::env::temp_dir().join(format!(
                "cpu-temperature-reader-{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, AtomicOrdering::SeqCst)
            ));
            fs::create_dir_all(&path).unwrap();
            Self { path }
        }
    }

    impl Drop for ScopedTempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    struct Fixture {
        dir: ScopedTempDir,
        reader: CpuTemperatureReader,
    }

    impl Fixture {
        fn new() -> Self {
            let dir = ScopedTempDir::new();
            let mut reader = CpuTemperatureReader::new();
            reader.set_hwmon_dir_for_test(&dir.path);
            Self { dir, reader }
        }

        fn create_hwmon_subdir(&self, name: &str) -> PathBuf {
            let path = self.dir.path.join(name);
            fs::create_dir_all(&path).unwrap();
            path
        }
    }

    fn create_file_with_contents(path: &Path, contents: &str) {
        fs::write(path, contents).unwrap();
    }

    fn label_bytes(path: &Path) -> Vec<u8> {
        path.as_os_str().as_bytes().to_vec()
    }

    #[test]
    fn empty_dir() {
        let fixture = Fixture::new();
        fixture.create_hwmon_subdir("hwmon0");
        let subdir_not_temp = fixture.create_hwmon_subdir("hwmon1");
        create_file_with_contents(&subdir_not_temp.join("not_cpu_temp"), "garbage");

        assert_eq!(fixture.reader.get_cpu_temperatures().len(), 0);
    }

    #[test]
    fn single_dir() {
        let fixture = Fixture::new();
        let subdir = fixture.create_hwmon_subdir("hwmon0");
        create_file_with_contents(&subdir.join("temp1_input"), "10000\n");

        let readings = fixture.reader.get_cpu_temperatures();

        assert_eq!(readings.len(), 1);
        assert_eq!(readings[0].temp_celsius, 10.0);
        assert_eq!(readings[0].label, label_bytes(&subdir.join("temp1_label")));
    }

    #[test]
    fn single_dir_with_label() {
        let fixture = Fixture::new();
        let subdir = fixture.create_hwmon_subdir("hwmon0");
        create_file_with_contents(&subdir.join("temp2_input"), "20000\n");
        create_file_with_contents(&subdir.join("temp2_label"), "t2\n");

        let readings = fixture.reader.get_cpu_temperatures();

        assert_eq!(readings.len(), 1);
        assert_eq!(readings[0].temp_celsius, 20.0);
        assert_eq!(readings[0].label, b"t2");
    }

    #[test]
    fn single_dir_with_name() {
        let fixture = Fixture::new();
        let subdir = fixture.create_hwmon_subdir("hwmon0");
        create_file_with_contents(&subdir.join("temp3_input"), "30000\n");
        create_file_with_contents(&subdir.join("temp3_label"), "\n");
        create_file_with_contents(&subdir.join("name"), "t3\n");

        let readings = fixture.reader.get_cpu_temperatures();

        assert_eq!(readings.len(), 1);
        assert_eq!(readings[0].temp_celsius, 30.0);
        assert_eq!(readings[0].label, b"t3");
    }

    #[test]
    fn single_dir_with_device_subdir() {
        let fixture = Fixture::new();
        let subdir = fixture.create_hwmon_subdir("hwmon0");
        create_file_with_contents(&subdir.join("temp1_input"), "10000\n");
        let device_subdir = subdir.join("device");
        fs::create_dir_all(&device_subdir).unwrap();
        create_file_with_contents(&device_subdir.join("temp1_input"), "20000\n");

        // The hwmon directory is read before its device subdirectory.
        let readings = fixture.reader.get_cpu_temperatures();

        assert_eq!(readings.len(), 2);
        assert_eq!(readings[0].temp_celsius, 10.0);
        assert_eq!(readings[0].label, label_bytes(&subdir.join("temp1_label")));
        assert_eq!(readings[1].temp_celsius, 20.0);
        assert_eq!(
            readings[1].label,
            label_bytes(&device_subdir.join("temp1_label"))
        );
    }

    #[test]
    fn multiple_dirs() {
        let fixture = Fixture::new();
        let subdir0 = fixture.create_hwmon_subdir("hwmon0");
        create_file_with_contents(&subdir0.join("temp1_input"), "10000\n");

        let subdir1 = fixture.create_hwmon_subdir("hwmon1");
        create_file_with_contents(&subdir1.join("temp2_input"), "20000\n");
        create_file_with_contents(&subdir1.join("temp2_label"), "t2\n");

        // This should not result in a CPU temperature reading.
        let subdir2 = fixture.create_hwmon_subdir("hwmon2");
        create_file_with_contents(&subdir2.join("not_cpu_temp"), "garbage");

        let subdir3 = fixture.create_hwmon_subdir("hwmon3");
        create_file_with_contents(&subdir3.join("temp3_input"), "30000\n");
        create_file_with_contents(&subdir3.join("temp3_label"), "t3\n");

        let mut readings = fixture.reader.get_cpu_temperatures();
        readings.sort_by(|a, b| a.partial_cmp(b).unwrap());

        assert_eq!(readings.len(), 3);
        assert_eq!(readings[0].temp_celsius, 10.0);
        assert_eq!(readings[0].label, label_bytes(&subdir0.join("temp1_label")));
        assert_eq!(readings[1].temp_celsius, 20.0);
        assert_eq!(readings[1].label, b"t2");
        assert_eq!(readings[2].temp_celsius, 30.0);
        assert_eq!(readings[2].label, b"t3");
    }

    #[test]
    fn less_than_compares_label_then_temperature() {
        let a = CpuTemperatureInfo {
            temp_celsius: 5.0,
            label: b"a".to_vec(),
        };
        let b = CpuTemperatureInfo {
            temp_celsius: 1.0,
            label: b"b".to_vec(),
        };
        let a_hot = CpuTemperatureInfo {
            temp_celsius: 9.0,
            label: b"a".to_vec(),
        };
        assert!(a.less_than(&b));
        assert!(!b.less_than(&a));
        assert!(a.less_than(&a_hot));
        assert!(!a_hot.less_than(&a));
        assert!(!a.less_than(&a));
    }

    #[test]
    fn replace_input_with_label_replaces_every_occurrence() {
        assert_eq!(
            replace_input_with_label(b"/a/temp1_input"),
            b"/a/temp1_label"
        );
        assert_eq!(replace_input_with_label(b"input/input"), b"label/label");
        assert_eq!(replace_input_with_label(b"inpu"), b"inpu");
    }

    #[test]
    fn trailing_whitespace_is_removed_and_leading_is_kept() {
        let dir = ScopedTempDir::new();
        let path = dir.path.join("file");
        create_file_with_contents(&path, " 12\t\r\n\x0b\x0c");
        assert_eq!(
            read_file_contents_and_trim_whitespace(&path),
            Some(b" 12".to_vec())
        );
        // A leading space makes the integer parse fail, as in C++.
        assert_eq!(read_temperature_from_path(&path), None);
    }
}
